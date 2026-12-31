//! `jired-record` — capture a fixture set from a live Jira instance [M1.12].
//!
//! Fixtures let the whole CLI be exercised offline, but hand-written ones only
//! prove jired agrees with itself. This records what a real server actually
//! returns, scrubs it, and writes the layout `api::fixture::FixtureClient`
//! reads.
//!
//! ```sh
//! JIRED_URL=https://acme.atlassian.net \
//! JIRED_EMAIL=you@acme.com JIRED_TOKEN=$JIRA_TOKEN \
//!   jired-record --project PROJ --out tests/fixtures/cloud
//! ```
//!
//! The output is meant to be reviewed before committing: scrubbing is
//! conservative but it cannot know about a custom field holding a customer
//! name.

use crate::api::client::{FieldSet, SearchQuery};
use crate::api::scrub::Scrubber;
use crate::api::{block_on, AuthKind, Connection, Deployment, TlsOptions};
use crate::cli::about::AboutArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use clap::{CommandFactory, Parser};
use secrecy::SecretString;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Records fixtures from a live Jira, for the tests to run against.
#[derive(Parser, Debug)]
#[command(
    name = "jired-record",
    version = crate::cli::VERSION,
    long_version = crate::cli::LONG_VERSION,
    after_help = "The server and the account come from JIRED_URL, JIRED_TOKEN and, for Cloud, \
                  JIRED_EMAIL. JIRED_DEPLOYMENT settles which kind of server it is when the \
                  URL does not."
)]
struct RecordArgs {
    #[command(flatten)]
    about: AboutArgs,

    /// Emit machine-readable JSON on stdout
    #[arg(long)]
    json: bool,

    /// Increase log verbosity (-v debug, -vv trace)
    #[arg(long, short = 'v', action = clap::ArgAction::Count)]
    verbose: u8,

    /// Project to record; not needed with --jql
    #[arg(
        long,
        value_name = "KEY",
        env = "JIRED_PROJECT",
        hide_env_values = true
    )]
    project: Option<String>,

    /// Directory to write the fixtures to
    #[arg(long, value_name = "DIR", default_value = "tests/fixtures/recorded")]
    out: PathBuf,

    /// How many issues to record at most
    #[arg(long, value_name = "N", default_value_t = 10)]
    limit: usize,

    /// Which issues to record, instead of the project's latest
    #[arg(long, value_name = "JQL")]
    jql: Option<String>,
}

/// Records fixtures from the server the environment names, as `jired-record` does.
pub fn main() -> std::process::ExitCode {
    let args = match RecordArgs::try_parse() {
        Ok(args) => args,
        Err(e) => return crate::cli::refuse(&e, "`jired-record --help` lists the flags"),
    };
    let out = Out::new(args.json, false);
    crate::json::set_verbose(args.verbose > 0);
    crate::json::set_json_mode(args.json);
    crate::cli::init_tracing(args.verbose, false, args.json);
    let result = if args.about.is_asked() {
        args.about.print(render_spec, out)
    } else {
        record(&args, out)
    };
    match result {
        Ok(code) => code.into(),
        Err(e) => {
            out.report_error(&e);
            e.exit_code().into()
        }
    }
}

/// What `jired-record --agents-help` prints.
fn render_spec() -> String {
    format!(
        "# jired-record {}: specification for agents\n\n\
         jired-record reads a live Jira, replaces the names, addresses and tokens it knows of, \
         and writes the answers as the fixtures `JIRED_FIXTURES` replays. It changes nothing on \
         the server. Review the files before committing them: it cannot know about a custom \
         field holding a customer name. `jired schema record` prints the JSON Schema of its \
         `--json` document, and `jired schema error` that of its errors.\n\n{}",
        env!("CARGO_PKG_VERSION"),
        crate::cli::about::render_reference(RecordArgs::command())
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one sequence of steps, each needing what the ones before it found"
)]
fn record(args: &RecordArgs, out: Out) -> Result<ExitCode> {
    let project = args.project.clone().unwrap_or_default();
    if project.is_empty() && args.jql.is_none() {
        return Err(JiredError::usage("a --project or --jql is required")
            .with_hint("jired-record --project PROJ --out tests/fixtures/cloud"));
    }
    let url = env_required("JIRED_URL")?;
    let token = SecretString::from(env_required("JIRED_TOKEN")?);
    let email = std::env::var("JIRED_EMAIL").ok().filter(|s| !s.is_empty());

    let deployment = match std::env::var("JIRED_DEPLOYMENT") {
        Ok(d) if !d.is_empty() => Deployment::parse(&d)?,
        _ => Deployment::guess_from_url(&url),
    };
    let auth_kind = match (&email, deployment) {
        (Some(_), _) => AuthKind::ApiToken,
        (None, _) => AuthKind::Pat,
    };

    let client = crate::api::open_client(&Connection {
        base_url: url.clone(),
        deployment,
        auth_kind,
        identity: email.clone(),
        token: token.clone(),
        tls: TlsOptions::default(),
    })?;

    let mut scrubber = Scrubber::new();
    scrubber.redact_literal(host_of(&url), "fixture.invalid");
    if let Some(email) = &email {
        scrubber.redact_literal(email.clone(), "recorded@example.invalid");
    }
    // A server may echo the token back in an error message (ADR-0070).
    scrubber.redact_literal(secrecy::ExposeSecret::expose_secret(&token), "REDACTED");

    std::fs::create_dir_all(&args.out)?;
    out.say(format!("recording from {url} into {}", args.out.display()));

    let mut files = Vec::new();
    let mut write = |name: &str, value: &Value| -> Result<()> {
        write_file(&args.out, name, value)?;
        out.say(format!("  wrote {}", args.out.join(name).display()));
        files.push(name.to_string());
        Ok(())
    };
    let (issues, total) = block_on(async {
        let info = client.server_info().await?;
        write(
            "serverInfo.json",
            &scrubber.scrub(&json!({
                "version": info.version,
                "deploymentType": match info.deployment.unwrap_or(deployment) {
                    Deployment::Cloud => "Cloud",
                    Deployment::DataCenter => "Server",
                },
                "serverTitle": info.title,
            })),
        )?;

        let me = client.myself().await?;
        write(
            "myself.json",
            &scrubber.scrub(&json!({
                "accountId": me.account_id,
                "displayName": me.display_name,
                "emailAddress": me.email,
                "timeZone": me.time_zone,
            })),
        )?;

        let projects = client.projects().await?;
        write(
            "projects.json",
            &scrubber.scrub(&serde_json::to_value(&projects)?),
        )?;

        let versions = client.versions(&project).await?;
        write(
            "versions.json",
            &scrubber.scrub(&Value::Array(
                versions
                    .iter()
                    .map(crate::api::fixture::version_to_json)
                    .collect(),
            )),
        )?;

        let fields = client.fields().await?;
        write(
            "fields.json",
            &scrubber.scrub(&serde_json::to_value(&fields)?),
        )?;

        let jql = args
            .jql
            .clone()
            .unwrap_or_else(|| format!("project = \"{project}\" ORDER BY updated DESC"));
        let page = client
            .search(&SearchQuery {
                jql: jql.clone(),
                start_at: 0,
                max_results: args.limit,
                fields: FieldSet::Full,
                expand_changelog: false,
                page_token: None,
            })
            .await?;
        out.say(format!(
            "  {} issue(s) of {} matched",
            page.issues.len(),
            page.total
        ));

        // Raw payloads, so that replaying them exercises normalization (ADR-0070).
        let issues: Vec<Value> = page.issues.iter().map(|i| scrubber.scrub(&i.raw)).collect();
        write("issues.json", &Value::Array(issues))?;

        if let Some(first) = page.issues.first() {
            let transitions = client.transitions(&first.key).await?;
            write(
                "transitions.json",
                &scrubber.scrub(&serde_json::to_value(&transitions)?),
            )?;
        }

        Ok::<_, JiredError>((page.issues.len(), page.total))
    })?;

    out.say(format!(
        "done — review {} before committing; scrubbing cannot know about a \
         custom field holding a customer name",
        args.out.display()
    ));
    out.emit(
        "record",
        &json!({
            "out": args.out.display().to_string(),
            "files": files,
            "issues": issues,
            "total": total,
        }),
    );
    Ok(ExitCode::Success)
}

fn write_file(dir: &Path, name: &str, value: &Value) -> Result<()> {
    let text = format!("{}\n", serde_json::to_string_pretty(value)?);
    std::fs::write(dir.join(name), text)?;
    Ok(())
}

fn host_of(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url)
        .to_string()
}

fn env_required(name: &str) -> Result<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            JiredError::missing_value(format!("{name} is not set"))
                .with_detail("env", name.to_string())
        })
}
