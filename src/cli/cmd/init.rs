//! `jired init` [M1.13] — a guided setup: authenticate, verify, choose a
//! project, and leave behind a workspace no later command has to ask about.
//!
//! The wizard only asks what it cannot work out. The URL tells it whether this
//! is Cloud or Data Center, the deployment tells it how to authenticate, the
//! server itself corrects both if the guess was wrong, and everything with a
//! sensible default is written into `.jired/config.toml` — documented — rather
//! than turned into a question. What is left is three answers: where Jira is,
//! who you are, and which project you want.

use crate::api::{AuthKind, Deployment, TlsOptions};
use crate::auth::CredentialStore;
use crate::cli::cmd::prompt::{question_line, Ui};
use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::store::session::{NewAccount, SessionStore};
use clap::Args;
use secrecy::SecretString;
use std::path::PathBuf;

/// What `init` works out for itself, said where somebody looks before
/// passing six flags to be safe: every one of these used to be learned by
/// trying it.
pub const AFTER_HELP: &str = "\
--dir is created if it does not exist, and removed again if init fails.

Worked out when left out:
  --url         from the workspaces next to --dir, when they all use one server;
                with several, the error lists them
  --deployment  from those workspaces, or else the URL; the server corrects a wrong guess
  --auth        from those workspaces, or else the deployment: an API token on Cloud,
                a personal access token on Data Center
  --email       from those workspaces, when they all sign in as one account
  --token       the credential this machine already stores for that server and account

Without prompts, beside existing workspaces:
  jired init --dir ~/jira/DELTA --project DELTA --no-input
For the first workspace on a machine:
  jired init --dir ~/jira/DELTA --project DELTA --url https://jira.example.com --no-input";

#[derive(Args, Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a flag of the command"
)]
pub struct InitArgs {
    /// Skip the initial pull
    #[arg(long)]
    pub no_pull: bool,

    /// Re-authenticate an already initialized workspace
    #[arg(long)]
    pub force: bool,

    /// Do not write the agent instructions and permission files
    #[arg(long)]
    pub no_agents: bool,

    /// Keep attachment metadata only: no pull downloads content or writes a
    /// stub (sets attachments.mode = attachless)
    #[arg(long)]
    pub attachless: bool,

    #[command(flatten)]
    pub conn: crate::cli::ConnectionArgs,
}

#[derive(serde::Serialize)]
pub struct InitReport {
    pub account: AccountReport,
    pub workspace: WorkspaceReport,
    pub pulled: Option<crate::sync::pull::PullReport>,
    /// What is left to push or resolve, as `status` would report it.
    pub state: Option<crate::sync::status::WorkspaceState>,
}

#[derive(serde::Serialize)]
pub struct AccountReport {
    pub base_url: String,
    pub deployment: String,
    pub auth_kind: String,
    pub identity: Option<String>,
    pub display_name: Option<String>,
    pub account_id: Option<String>,
    pub secret_storage: String,
    /// Where the credential lives: keychain, `local_db`, or `user_config`.
    pub secret_location: String,
    pub tls: TlsReport,
}

#[derive(serde::Serialize)]
pub struct TlsReport {
    /// Extra CA bundle in use, whether supplied or pinned during this run.
    pub ca_path: Option<String>,
    pub insecure: bool,
    /// Set when this run pinned a certificate the user chose to trust.
    pub trusted_fingerprint: Option<String>,
}

#[derive(serde::Serialize)]
pub struct WorkspaceReport {
    pub root: String,
    pub config: String,
    pub project: Option<String>,
    pub gitignore_updated: bool,
    /// What `jired init-agents` wrote: instructions, then permission files.
    pub agent_files: Vec<String>,
    /// The root `CLAUDE.md`/`AGENTS.md` beside the workspace, rewritten
    /// because they carry jired's block and list the workspaces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub root_agent_files: Vec<String>,
}

pub fn run(g: &GlobalArgs, args: &InitArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open_uninitialized_with(g, &args.conn, out)?;
    // Taken before any write, so undo removes only what this run made (ADR-0057).
    let made = Created::before(&ctx.workspace);
    let result = set_up(g, args, out, &mut ctx);
    if result.is_err() {
        // Windows cannot delete the lock file while it is open (SPEC-0016).
        drop(ctx);
        made.undo();
    }
    result
}

/// What a run of `init` is about to create, so that a failure can remove it.
struct Created {
    /// The outermost directory of `--dir` that did not exist yet.
    root: Option<PathBuf>,
    /// `.jired/`, when the directory existed but had none.
    state: Option<PathBuf>,
}

impl Created {
    fn before(workspace: &crate::workspace::Workspace) -> Self {
        let root =
            std::path::absolute(workspace.root()).unwrap_or_else(|_| workspace.root().into());
        let mut outermost = None;
        let mut dir = root.as_path();
        while !dir.exists() {
            outermost = Some(dir.to_path_buf());
            match dir.parent() {
                Some(parent) => dir = parent,
                None => break,
            }
        }
        let state = workspace.state_dir();
        Self {
            state: (outermost.is_none() && !state.exists()).then_some(state),
            root: outermost,
        }
    }

    /// Best-effort: the error being reported is the one that matters, and a
    /// leftover that cannot be removed is no reason to replace it.
    fn undo(self) {
        if let Some(dir) = self.root.or(self.state) {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                tracing::debug!("cannot remove {}: {e}", dir.display());
            }
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one sequence of steps, each needing what the ones before it found"
)]
fn set_up(g: &GlobalArgs, args: &InitArgs, out: Out, ctx: &mut Context) -> Result<ExitCode> {
    let ui = Ui::new(ctx.resolver.interactive(), !out.json && !out.quiet).assume_yes(g.yes);

    if ctx.workspace.is_initialized() && !args.force {
        let has_account = SessionStore::open(&ctx.workspace)
            .ok()
            .and_then(|s| s.account().ok().flatten())
            .is_some();
        if has_account {
            return Err(
                JiredError::usage("this directory is already a jired workspace")
                    .with_detail("root", ctx.workspace.root().display().to_string())
                    .with_hint("pass --force to re-authenticate"),
            );
        }
    }

    ui.title("jired init");
    ui.detail(ctx.workspace.root().display().to_string());

    let wanted_store = match ctx.resolver.resolve_quiet("creds.storage")? {
        Some(v) => Some(CredentialStore::parse(&v)?),
        None => None,
    };

    // Connect before the workspace exists, so a failure leaves no trace (ADR-0057).
    default_server(ctx, &ui)?;
    let conn = connect(ctx, &ui, wanted_store, !args.force)?;

    ctx.workspace.create()?;
    ctx.lock()?;

    let session = SessionStore::open(&ctx.workspace)?;
    let account = session.upsert_account(&NewAccount {
        base_url: conn.base_url.clone(),
        deployment: conn.probe.deployment,
        auth_kind: conn.auth_kind,
        identity: conn.identity.clone(),
        display_name: conn.probe.me.display_name.clone(),
        account_id: Some(conn.probe.me.account_id.clone()),
        tls_ca_path: conn.tls.ca_path.as_ref().map(|p| p.display().to_string()),
        tls_insecure: conn.tls.insecure,
        token: conn.token.clone(),
        allow_plaintext: args.conn.insecure_store,
        store: wanted_store,
    })?;

    ui.good(format!(
        "signed in as {}",
        who(
            conn.probe.me.display_name.as_deref(),
            conn.identity.as_deref(),
            &conn.probe.me.account_id
        )
    ));
    if let Some(title) = &conn.probe.server_title {
        ui.detail(match &conn.probe.server_version {
            Some(v) => format!("{title} {v}"),
            None => title.clone(),
        });
    }
    let location = account.secret_location();
    match account.secret_storage() {
        "plaintext" => ui.caution(format!(
            "token stored UNENCRYPTED in {}",
            location.describe()
        )),
        "keyring" => ui.detail(format!("token stored in {}", location.describe())),
        _ => ui.detail(format!("token stored encrypted in {}", location.describe())),
    }

    let project = choose_project(ctx, &ui, &account)?;

    let mut cfg = ctx.local_config()?;
    cfg.set_documented("server.url", &conn.base_url)?;
    cfg.set_documented("server.deployment", conn.probe.deployment.as_str())?;
    cfg.set_documented("auth.kind", conn.auth_kind.as_str())?;
    if let Some(email) = &conn.identity {
        cfg.set_documented("auth.email", email)?;
    }
    if let Some(p) = &project {
        cfg.set_documented("workspace.project", p)?;
    }
    if let Some(ca) = &conn.tls.ca_path {
        cfg.set_documented("tls.ca_cert", &ca.display().to_string())?;
    }
    // Where the secret went, not where it was asked to go; doctor compares it (ADR-0057).
    cfg.set_documented("creds.storage", account.secret_location().as_str())?;
    if args.attachless {
        cfg.set_documented("attachments.mode", "attachless")?;
    }
    for (key, value) in crate::config::DEFAULTS {
        if cfg.get(key).is_none() {
            cfg.set_documented(key, value)?;
        }
    }
    cfg.save_to(&ctx.workspace.config_path())?;

    // The resolver loaded before this file existed; the first pull needs these (ADR-0057).
    ctx.resolver.set_resolved("server.url", &conn.base_url);
    ctx.resolver
        .set_resolved("server.deployment", conn.probe.deployment.as_str());
    ctx.resolver
        .set_resolved("auth.kind", conn.auth_kind.as_str());
    if let Some(email) = &conn.identity {
        ctx.resolver.set_resolved("auth.email", email);
    }
    if let Some(p) = &project {
        ctx.resolver.set_resolved("workspace.project", p);
    }
    if args.attachless {
        ctx.resolver.set_resolved("attachments.mode", "attachless");
    }

    let gitignore_updated = ctx.workspace.ensure_gitignore()?;
    let mut agent_files = Vec::new();
    if !args.no_agents {
        use crate::cli::cmd::init_agents as agents;
        let docs = agents::render();
        for name in agents::DOCS {
            agents::write_managed_block(&ctx.workspace.root().join(name), &docs)?;
            agent_files.push((*name).to_string());
        }
        agents::write_permissions(ctx.workspace.root())?;
        agent_files.push(agents::CLAUDE_SETTINGS.to_string());
        agent_files.push(agents::CODEX_RULES.to_string());
    }

    crate::store::state::StateStore::open(&ctx.workspace)?;

    // After all that can fail, or the root docs name an undone workspace (ADR-0057).
    let root_agent_files = if args.no_agents {
        Vec::new()
    } else {
        refresh_root_docs(ctx.workspace.root()).unwrap_or_else(|e| {
            out.warn(format!("the root agent docs were not updated: {e:#}"));
            Vec::new()
        })
    };

    out.say("");
    out.say(format!(
        "workspace ready: {}",
        ctx.workspace.root().display()
    ));
    out.say(format!(
        "  account    {}",
        who(
            conn.probe.me.display_name.as_deref(),
            conn.identity.as_deref(),
            &conn.probe.me.account_id
        )
    ));
    out.say(format!(
        "  server     {} ({})",
        conn.base_url,
        deployment_label(conn.probe.deployment)
    ));
    out.say(format!(
        "  project    {}",
        project.as_deref().unwrap_or("every visible project")
    ));
    out.say(format!(
        "  credential {} ({})",
        account.secret_location().describe(),
        account.secret_storage()
    ));
    out.say(format!(
        "  config     {}",
        ctx.workspace.config_path().display()
    ));
    if !agent_files.is_empty() {
        out.say(format!("  agents     {}", agent_files.join(", ")));
    }
    if !root_agent_files.is_empty() {
        out.say(format!("  root docs  {}", root_agent_files.join(", ")));
    }

    let pulled = if args.no_pull || project.is_none() {
        if project.is_none() && !args.no_pull {
            out.say("");
            out.say("no project selected — `jired fetch --jql <query>` chooses what to pull");
        }
        None
    } else {
        out.say("");
        let pull_args = crate::sync::pull::PullOptions::default();
        // Not propagated: `run` would undo a workspace that is ready (ADR-0057).
        match crate::sync::pull::run(ctx, &pull_args) {
            Ok(report) => {
                report.render(out);
                Some(report)
            }
            Err(e) => {
                out.warn(format!(
                    "the workspace is set up, but the first pull failed: {e:#}"
                ));
                if let Some(hint) = &e.hint {
                    out.warn(hint);
                }
                None
            }
        }
    };

    let state = match &pulled {
        Some(report) => crate::cli::cmd::pull::closing_state(ctx, report),
        None => crate::sync::status::WorkspaceState::now(ctx)
            .map_err(|e| tracing::debug!("cannot read the workspace state: {:#}", e))
            .ok(),
    };
    if let Some(state) = &state {
        state.render(out);
    }
    if pulled.is_none() {
        out.hint("use \"jired pull\" to write issue files into this directory");
    }

    let report = InitReport {
        account: AccountReport {
            base_url: conn.base_url,
            deployment: conn.probe.deployment.as_str().to_string(),
            auth_kind: conn.auth_kind.as_str().to_string(),
            identity: conn.identity,
            display_name: conn.probe.me.display_name,
            account_id: Some(conn.probe.me.account_id),
            secret_storage: account.secret_storage().to_string(),
            secret_location: account.secret_location().as_str().to_string(),
            tls: TlsReport {
                ca_path: conn.tls.ca_path.map(|p| p.display().to_string()),
                insecure: conn.tls.insecure,
                trusted_fingerprint: conn.trusted_fingerprint,
            },
        },
        workspace: WorkspaceReport {
            root: ctx.workspace.root().display().to_string(),
            config: ctx.workspace.config_path().display().to_string(),
            project,
            gitignore_updated,
            agent_files,
            root_agent_files,
        },
        pulled,
        state,
    };
    out.emit("init", &report);
    Ok(ExitCode::Success)
}

/// Rewrite the root agent docs in the directory holding `workspace`, where
/// they carry jired's block, returning the paths rewritten.
fn refresh_root_docs(workspace: &std::path::Path) -> Result<Vec<String>> {
    let workspace = std::path::absolute(workspace)?;
    let Some(parent) = workspace.parent() else {
        return Ok(Vec::new());
    };
    let members = crate::cli::cmd::holding::workspaces_under(parent);
    Ok(
        crate::cli::cmd::init_agents::refresh_root_docs(parent, &members)?
            .into_iter()
            .map(|name| parent.join(name).display().to_string())
            .collect(),
    )
}

/// A Jira server the workspaces next to this one already use.
#[derive(Debug, Clone, PartialEq)]
struct Neighbour {
    url: String,
    /// The deployment, sign-in method and identity those workspaces record,
    /// where they all record the same one; `None` where they differ.
    deployment: Option<String>,
    auth_kind: Option<String>,
    email: Option<String>,
    /// Directory names, for a message that says where the answer came from.
    workspaces: Vec<String>,
}

/// The servers configured in the directories beside `root`, one entry each.
///
/// The machine has no list of the Jiras it knows — a keychain cannot be
/// enumerated — but the workspaces next to a new one are where somebody
/// adding a project keeps the others, and their `config.toml` holds exactly
/// what `init` would otherwise have to be told. Reading them is what the
/// person (or agent) did by hand before this existed: `ls ..`, then `cat` each
/// config to copy its URL.
fn neighbours(root: &std::path::Path) -> Vec<Neighbour> {
    let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let Some(parent) = root.parent() else {
        return Vec::new();
    };
    let mut found: Vec<Neighbour> = Vec::new();
    for member in crate::cli::cmd::holding::workspaces_under(parent) {
        if member.dir == root {
            continue;
        }
        let Some(url) = member.url.as_deref().map(normalize_url) else {
            continue;
        };
        match found.iter_mut().find(|n| n.url == url) {
            Some(n) => {
                agree(&mut n.deployment, member.deployment.as_deref());
                agree(&mut n.auth_kind, member.auth_kind.as_deref());
                agree(&mut n.email, member.email.as_deref());
                n.workspaces.push(member.name);
            }
            None => found.push(Neighbour {
                url,
                deployment: member.deployment,
                auth_kind: member.auth_kind,
                email: member.email,
                workspaces: vec![member.name],
            }),
        }
    }
    found
}

/// Keep a value only while every workspace gives the same one.
fn agree(kept: &mut Option<String>, next: Option<&str>) {
    if kept.as_deref() != next {
        *kept = None;
    }
}

/// Fill in the server from the workspaces next to this one when nobody named
/// it, or say which ones there are to choose from.
///
/// Called before anything is written, so the error for "which server?" comes
/// from a directory that is still as it was.
fn default_server(ctx: &mut Context, ui: &Ui) -> Result<()> {
    if ctx.resolver.resolve_quiet("server.url")?.is_some() {
        return Ok(());
    }
    let known = neighbours(ctx.workspace.root());
    let chosen = match known.as_slice() {
        [] => return Ok(()),
        [only] if !ui.interactive() => only.clone(),
        _ if !ui.interactive() => {
            let listed: Vec<serde_json::Value> = known
                .iter()
                .map(|n| serde_json::json!({ "url": n.url, "workspaces": n.workspaces }))
                .collect();
            return Err(JiredError::missing_value(format!(
                "missing required value `server.url`, and the workspaces next to this one \
                 use {} servers: {}",
                known.len(),
                known
                    .iter()
                    .map(|n| format!("{} ({})", n.url, n.workspaces.join(", ")))
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
            .with_detail("key", "server.url")
            .with_detail("flag", "--url")
            .with_detail("servers", listed)
            .with_hint("pass --url with one of them"));
        }
        _ => {
            let mut options: Vec<String> = known
                .iter()
                .map(|n| format!("{}  ({})", n.url, n.workspaces.join(", ")))
                .collect();
            options.push("Another Jira".to_string());
            let picked = ui.choose("Which Jira is this workspace for?", &options, 0)?;
            match known.get(picked) {
                Some(n) => n.clone(),
                None => return Ok(()),
            }
        }
    };

    ui.good(format!(
        "using {}, the server of {}",
        chosen.url,
        chosen.workspaces.join(", ")
    ));
    ctx.resolver.set_resolved("server.url", &chosen.url);
    for (key, value) in [
        ("server.deployment", &chosen.deployment),
        ("auth.kind", &chosen.auth_kind),
        ("auth.email", &chosen.email),
    ] {
        if let Some(v) = value {
            if ctx.resolver.resolve_quiet(key)?.is_none() {
                ctx.resolver.set_resolved(key, v);
            }
        }
    }
    Ok(())
}

/// A server that answered, and the credentials it accepted.
struct Connected {
    base_url: String,
    auth_kind: AuthKind,
    identity: Option<String>,
    token: SecretString,
    tls: TlsOptions,
    trusted_fingerprint: Option<String>,
    probe: crate::api::Probe,
}

/// Gather connection details and keep trying until the server accepts them.
///
/// Non-interactively this is a straight line that fails on the first problem;
/// interactively every failure comes back as a question, because the answer to
/// "wrong token" is another token, not a stack trace and a lost setup.
#[expect(
    clippy::too_many_lines,
    reason = "one sequence of steps, each needing what the ones before it found"
)]
fn connect(
    ctx: &mut Context,
    ui: &Ui,
    store: Option<CredentialStore>,
    reuse_stored: bool,
) -> Result<Connected> {
    let mut tls = crate::cli::context::tls_options(&mut ctx.resolver)?;
    if tls.ca_path.is_none() && ctx.workspace.trusted_ca_path().is_file() {
        tls.ca_path = Some(ctx.workspace.trusted_ca_path());
        ui.detail(format!(
            "using the certificate trusted earlier ({})",
            ctx.workspace.trusted_ca_path().display()
        ));
    }
    if tls.insecure {
        ui.caution("TLS certificate verification is disabled for this workspace");
    }

    let fixed_deployment = match ctx.resolver.resolve_quiet("server.deployment")? {
        Some(v) => Some(Deployment::parse(&v)?),
        None => None,
    };
    let fixed_auth = match ctx.resolver.resolve_quiet("auth.kind")? {
        Some(v) => Some(AuthKind::parse(&v)?),
        None => None,
    };

    let mut base_url = match ctx.resolver.resolve_quiet("server.url")? {
        Some(v) => normalize_url(&v),
        None if ui.interactive() => ask_url(ui)?,
        None => normalize_url(&ctx.resolver.require("server.url")?),
    };
    if sends_in_the_clear(&base_url) {
        ui.caution(format!(
            "{base_url} is plain http: your token goes over the network unencrypted \
             with every request"
        ));
    }
    let mut identity = ctx.resolver.resolve_quiet("auth.email")?;
    let mut deployment = fixed_deployment.unwrap_or_else(|| Deployment::guess_from_url(&base_url));
    let mut auth_kind = fixed_auth.unwrap_or_else(|| default_auth(deployment, identity.is_some()));
    let mut token = ctx
        .resolver
        .resolve_quiet("auth.token")?
        .map(SecretString::from);
    let mut reuse_stored = reuse_stored;
    let mut announced: Option<(Deployment, AuthKind)> = None;
    let mut trusted_fingerprint = None;
    let mut certificate_offered = false;

    loop {
        if announced != Some((deployment, auth_kind)) {
            ui.blank();
            ui.good(format!(
                "{} — {}",
                deployment_label(deployment),
                auth_label(auth_kind)
            ));
            announced = Some((deployment, auth_kind));
        }

        if needs_email(auth_kind) && identity.is_none() {
            identity = Some(if ui.interactive() {
                ask_email(ui)?
            } else {
                ctx.resolver.require("auth.email")?
            });
        }
        if token.is_none() && reuse_stored {
            let entry = crate::auth::keyring_user(&base_url, identity.as_deref());
            if let Some(found) = crate::auth::existing(&entry, store) {
                ui.good(format!("using the credential already stored for {entry}"));
                token = Some(found);
            }
        }
        let candidate = if let Some(held) = &token {
            held.clone()
        } else {
            let asked = SecretString::from(ask_token(ctx, ui, &base_url, deployment, auth_kind)?);
            token.insert(asked).clone()
        };

        let attempt = ui.working(&format!("verifying with {base_url}"), || {
            crate::api::probe(
                &base_url,
                deployment,
                auth_kind,
                identity.as_deref(),
                &candidate,
                &tls,
            )
        });

        let err = match attempt {
            Ok(probe) => {
                if probe.deployment != deployment {
                    ui.detail(format!(
                        "the server reports {}; using that",
                        deployment_label(probe.deployment)
                    ));
                }
                if let Some(path) = &tls.ca_path {
                    ctx.resolver
                        .set_resolved("tls.ca_cert", path.display().to_string());
                }
                return Ok(Connected {
                    base_url,
                    auth_kind,
                    identity,
                    token: candidate,
                    tls,
                    trusted_fingerprint,
                    probe,
                });
            }
            Err(e) => e,
        };

        if !ui.interactive() {
            return Err(err);
        }

        if !certificate_offered
            && !tls.insecure
            && tls.ca_path.is_none()
            && crate::api::tls::looks_like_certificate_problem(&err)
        {
            certificate_offered = true;
            if let Some((path, fingerprint)) = offer_certificate(ctx, ui, &base_url)? {
                tls.ca_path = Some(path);
                trusted_fingerprint = Some(fingerprint);
                continue;
            }
        }

        ui.blank();
        ui.failure(err.chain());
        if let Some(hint) = err.hint.clone() {
            ui.detail(hint);
        }

        reuse_stored = false;
        match recovery(ui, &err, deployment)? {
            Recovery::Credentials => token = None,
            Recovery::Switch => {
                deployment = other_deployment(deployment);
                auth_kind = fixed_auth.unwrap_or_else(|| deployment.default_auth_kind());
                token = None;
            }
            Recovery::Url => {
                base_url = ask_url(ui)?;
                deployment =
                    fixed_deployment.unwrap_or_else(|| Deployment::guess_from_url(&base_url));
                auth_kind =
                    fixed_auth.unwrap_or_else(|| default_auth(deployment, identity.is_some()));
                token = None;
                certificate_offered = false;
            }
            Recovery::Quit => return Err(err),
        }
    }
}

enum Recovery {
    Credentials,
    Switch,
    Url,
    Quit,
}

/// Offer the ways out of a failed sign-in, in the order that most likely fixes
/// this particular failure.
fn recovery(ui: &Ui, err: &JiredError, deployment: Deployment) -> Result<Recovery> {
    let switch = other_deployment(deployment);
    let options = vec![
        "Enter the token again".to_string(),
        format!(
            "Sign in as {} instead ({})",
            deployment_label(switch),
            auth_label(switch.default_auth_kind())
        ),
        "Use a different Jira URL".to_string(),
        "Stop here".to_string(),
    ];
    let default = if err.kind == crate::error::ErrorKind::Auth {
        0
    } else {
        2
    };
    Ok(match ui.choose("What next?", &options, default)? {
        0 => Recovery::Credentials,
        1 => Recovery::Switch,
        2 => Recovery::Url,
        _ => Recovery::Quit,
    })
}

fn ask_url(ui: &Ui) -> Result<String> {
    loop {
        let answer = ui.ask(
            "Where is your Jira?",
            Some(
                "https://your-team.atlassian.net for Jira Cloud\n\
                 https://jira.company.com or https://jira.company.com/jira for self-hosted",
            ),
            None,
        )?;
        match validate_url(&answer) {
            Ok(url) => return Ok(url),
            Err(why) => ui.detail(why),
        }
    }
}

fn ask_email(ui: &Ui) -> Result<String> {
    loop {
        let answer = ui.ask(
            "Your Atlassian account email",
            Some("the address you sign in to Jira with"),
            None,
        )?;
        if answer.contains('@') && !answer.contains(char::is_whitespace) {
            return Ok(answer);
        }
        ui.detail("that does not look like an email address");
    }
}

fn ask_token(
    ctx: &mut Context,
    ui: &Ui,
    base_url: &str,
    deployment: Deployment,
    auth_kind: AuthKind,
) -> Result<String> {
    if !ui.interactive() {
        return ctx.resolver.require("auth.token");
    }
    let label = match auth_kind {
        AuthKind::ApiToken => "API token",
        AuthKind::Pat => "Personal access token",
        AuthKind::Basic => "Password",
        _ => "Credential",
    };
    if let Some(page) = token_page(base_url, deployment, auth_kind) {
        ui.blank();
        ui.note(format!("Create one at {page}"));
        if browser_available() && ui.confirm("Open that page in your browser?", true)? {
            if let Err(e) = open::that_detached(&page) {
                ui.detail(format!("could not open a browser: {e}"));
            }
        }
    }
    ui.ask_secret(label, Some("paste it here — the input stays hidden"))
}

/// Where this deployment lets a user mint the credential jired needs.
fn token_page(base_url: &str, deployment: Deployment, auth_kind: AuthKind) -> Option<String> {
    match (deployment, auth_kind) {
        (Deployment::Cloud, AuthKind::ApiToken) => {
            Some("https://id.atlassian.com/manage-profile/security/api-tokens".to_string())
        }
        (Deployment::DataCenter, AuthKind::Pat) => Some(format!(
            "{base_url}/secure/ViewProfile.jspa (the Personal Access Tokens tab)"
        )),
        _ => None,
    }
}

/// Whether launching a browser stands a chance of being useful.
///
/// Over ssh into a headless box it would either fail or, worse, open something
/// on a machine nobody is looking at.
fn browser_available() -> bool {
    if cfg!(target_os = "linux") {
        return std::env::var_os("DISPLAY").is_some()
            || std::env::var_os("WAYLAND_DISPLAY").is_some();
    }
    std::env::var_os("SSH_CONNECTION").is_none()
}

/// Show the certificate the server presented and, if the user recognizes it,
/// pin it for this workspace.
///
/// Returns the pinned bundle and its fingerprint, or `None` when the user said
/// no or the certificate could not be read.
fn offer_certificate(ctx: &Context, ui: &Ui, base_url: &str) -> Result<Option<(PathBuf, String)>> {
    let Some((host, port)) = host_and_port(base_url) else {
        return Ok(None);
    };

    ui.blank();
    ui.caution(format!(
        "{host} presented a TLS certificate this machine does not trust"
    ));
    let cert = match ui.working("fetching the certificate", || {
        crate::api::tls::inspect(&host, port)
    }) {
        Ok(cert) => cert,
        Err(e) => {
            ui.detail(format!("could not read the certificate: {e:#}"));
            return Ok(None);
        }
    };

    ui.blank();
    ui.field("issued to", &cert.subject);
    ui.field("issued by", &cert.issuer);
    ui.field(
        "valid",
        format!("{} to {}", cert.not_before, cert.not_after),
    );
    ui.field("covers", cert.names.join(", "));
    ui.field("sha-256", &cert.fingerprint);
    ui.blank();
    ui.detail(cert.summary());

    if cert.expired || !cert.covers_host {
        ui.caution(if cert.expired {
            "trusting it would not help: the certificate is outside its validity period"
        } else {
            "trusting it would not help: the certificate is not valid for this hostname"
        });
        ui.detail(
            "ask whoever runs this Jira for a current certificate, or re-run with --insecure",
        );
        return Ok(None);
    }

    ui.detail("check the fingerprint against what your Jira administrator publishes");
    // Never honours --yes: a person must have looked at the fingerprint (ADR-0057).
    if !ui.confirm_deliberate("Trust this certificate for this workspace?", false)? {
        return Ok(None);
    }

    ctx.workspace.create()?;
    let path = ctx.workspace.trusted_ca_path();
    std::fs::write(&path, cert.pem()).map_err(|e| {
        JiredError::generic(format!("cannot write {}", path.display())).with_source(e)
    })?;
    ui.good(format!("certificate trusted; stored in {}", path.display()));
    Ok(Some((path, cert.fingerprint)))
}

/// Ask which project this workspace tracks.
fn choose_project(
    ctx: &mut Context,
    ui: &Ui,
    account: &crate::store::session::Account,
) -> Result<Option<String>> {
    if let Some(p) = ctx.resolver.resolve_quiet("workspace.project")? {
        return Ok(Some(p.trim().to_uppercase()));
    }
    if !ui.interactive() {
        return Ok(None);
    }

    let client = ctx.client_for(account)?;
    let projects = match ui.working("loading projects", || {
        crate::api::block_on(client.projects())
    }) {
        Ok(projects) => projects,
        Err(e) => {
            ui.caution(format!("cannot list projects: {e:#}"));
            return Ok(None);
        }
    };

    if projects.is_empty() {
        ui.caution("this account cannot see any projects yet");
        return Ok(None);
    }
    if let [only] = projects.as_slice() {
        ui.good(format!("tracking {} — {}", only.key, only.name));
        return Ok(Some(only.key.clone()));
    }
    pick_project(ui, &projects)
}

/// How many projects to list before asking for a filter instead.
const PROJECT_PAGE: usize = 12;

fn pick_project(ui: &Ui, projects: &[crate::api::Project]) -> Result<Option<String>> {
    let mut filter = String::new();
    loop {
        let matches: Vec<&crate::api::Project> = projects
            .iter()
            .filter(|p| matches_filter(p, &filter))
            .collect();
        if matches.is_empty() {
            question_line(format!(
                "nothing matches `{filter}`; showing everything again"
            ));
            filter.clear();
            continue;
        }

        ui.blank();
        for (i, p) in matches.iter().take(PROJECT_PAGE).enumerate() {
            question_line(format!("{:>3}. {:<10} {}", i + 1, p.key, p.name));
        }
        if matches.len() > PROJECT_PAGE {
            question_line(format!(
                "     … and {} more — type part of a name to narrow the list",
                matches.len() - PROJECT_PAGE
            ));
        }

        // Enter must not mean every project: a plain pull would then fail (ADR-0057).
        let answer = ui.ask(
            "Which project should this workspace track?",
            Some(
                "a number, a project key, or part of a name to narrow the list\n\
                 `all` tracks every project you can see (`jired fetch --jql` picks the scope)",
            ),
            matches.first().map(|p| p.key.as_str()),
        )?;
        if answer.eq_ignore_ascii_case("all") {
            ui.good("tracking every project this account can see");
            return Ok(None);
        }

        if let Ok(n) = answer.parse::<usize>() {
            if let Some(p) = matches.iter().take(PROJECT_PAGE).nth(n.wrapping_sub(1)) {
                return Ok(Some(p.key.clone()));
            }
            question_line("that number is not on the list");
            continue;
        }
        if let Some(p) = projects
            .iter()
            .find(|p| p.key.eq_ignore_ascii_case(answer.trim()))
        {
            return Ok(Some(p.key.clone()));
        }
        filter = answer.to_lowercase();
    }
}

fn matches_filter(p: &crate::api::Project, filter: &str) -> bool {
    filter.is_empty()
        || p.key.to_lowercase().contains(filter)
        || p.name.to_lowercase().contains(filter)
}

fn who(display_name: Option<&str>, identity: Option<&str>, account_id: &str) -> String {
    match (display_name, identity) {
        (Some(name), Some(email)) => format!("{name} <{email}>"),
        (Some(name), None) => name.to_string(),
        (None, Some(email)) => email.to_string(),
        (None, None) => account_id.to_string(),
    }
}

fn deployment_label(d: Deployment) -> &'static str {
    match d {
        Deployment::Cloud => "Jira Cloud",
        Deployment::DataCenter => "Jira Data Center",
    }
}

fn auth_label(kind: AuthKind) -> &'static str {
    match kind {
        AuthKind::ApiToken => "signing in with your email and an API token",
        AuthKind::Pat => "signing in with a personal access token",
        AuthKind::Basic => "signing in with your username and password",
        AuthKind::Cookie => "signing in with a session cookie",
        AuthKind::OAuth2 => "signing in with OAuth",
    }
}

fn other_deployment(d: Deployment) -> Deployment {
    match d {
        Deployment::Cloud => Deployment::DataCenter,
        Deployment::DataCenter => Deployment::Cloud,
    }
}

fn needs_email(kind: AuthKind) -> bool {
    matches!(kind, AuthKind::ApiToken | AuthKind::Basic)
}

/// Supplying an email only makes sense for API-token auth, so it is a stronger
/// signal than the URL-shape guess about the deployment.
fn default_auth(deployment: Deployment, has_email: bool) -> AuthKind {
    if has_email {
        AuthKind::ApiToken
    } else {
        deployment.default_auth_kind()
    }
}

fn host_and_port(url: &str) -> Option<(String, u16)> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            Some((host.to_string(), port.parse().ok()?))
        }
        _ => Some((authority.to_string(), 443)),
    }
}

/// The site a pasted URL belongs to, in one spelling.
///
/// What people paste is the page they were looking at — a board, an issue —
/// and the API lives beside it, not under it: `…/browse/PROJ-1` was sent
/// `/rest/api/…` appended and answered with a web page. A Cloud site has no
/// context path, so everything after its host goes; a Data Center one may
/// (`/jira`), so only the part from the first page of Jira's own goes. The
/// host is lower-cased because a host is case-blind and a stored URL is not:
/// `ACME.atlassian.net` was offered as a second Jira beside `acme…`.
fn normalize_url(url: &str) -> String {
    let url = url.trim();
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".to_string(), url),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.to_ascii_lowercase();
    let cloud = host.ends_with(".atlassian.net") || host.ends_with(".jira.com");
    // Cloud redirects http only after the token has crossed in the clear (SPEC-0015).
    let scheme = if cloud { "https".to_string() } else { scheme };
    let path = if cloud {
        ""
    } else {
        const PAGES: [&str; 9] = [
            "browse",
            "secure",
            "projects",
            "issues",
            "rest",
            "plugins",
            "servicedesk",
            "login.jsp",
            "dashboard.jspa",
        ];
        let segments: Vec<&str> = path
            .split('/')
            .take_while(|s| !PAGES.contains(&s.to_ascii_lowercase().as_str()))
            .collect();
        path.get(..segments.join("/").len()).unwrap_or(path)
    };
    let path = path.trim_end_matches('/');
    if path.is_empty() {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}/{path}")
    }
}

/// An `http://` server that is not this machine, where a credential travels
/// in the clear.
fn sends_in_the_clear(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = match rest.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => rest.split(['/', ':']).next().unwrap_or(""),
    };
    !(host == "localhost" || host == "::1" || host.starts_with("127."))
}

/// Normalize what the user typed, or explain what is wrong with it.
fn validate_url(raw: &str) -> std::result::Result<String, String> {
    let url = normalize_url(raw);
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() {
        return Err("that has no hostname in it".into());
    }
    if host.contains(char::is_whitespace) || rest.contains(' ') {
        return Err("a URL cannot contain spaces".into());
    }
    if !host.contains('.') && host != "localhost" && !host.starts_with("localhost:") {
        return Err(format!("`{host}` does not look like a hostname"));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_normalization() {
        assert_eq!(
            normalize_url("https://x.atlassian.net/"),
            "https://x.atlassian.net"
        );
        assert_eq!(normalize_url("x.atlassian.net"), "https://x.atlassian.net");
        assert_eq!(
            normalize_url("http://jira.corp/jira/"),
            "http://jira.corp/jira"
        );
    }

    /// What people paste is the page they were on (live run F-003).
    #[test]
    fn a_pasted_page_is_cut_to_the_site_and_the_host_lower_cased() {
        for pasted in [
            "https://acme.atlassian.net/jira/software/projects/PROJ/boards/1",
            "https://acme.atlassian.net/browse/PROJ-1",
            "acme.atlassian.net/browse/PROJ-1?focusedCommentId=1#c1",
            "https://ACME.Atlassian.NET/",
        ] {
            assert_eq!(
                normalize_url(pasted),
                "https://acme.atlassian.net",
                "{pasted}"
            );
        }
        assert_eq!(
            normalize_url("https://Jira.Corp.example/jira/browse/DC-77"),
            "https://jira.corp.example/jira"
        );
        assert_eq!(
            normalize_url("https://jira.corp.example/secure/RapidBoard.jspa?rapidView=3"),
            "https://jira.corp.example"
        );
        assert_eq!(
            normalize_url("https://jira.corp.example:8443/tools/jira/projects/DC"),
            "https://jira.corp.example:8443/tools/jira"
        );
    }

    /// Cloud is https only; an `http://` site sent the credential in the
    /// clear and then blamed it for the 401 the redirect left (F-004).
    #[test]
    fn a_cloud_site_is_always_https() {
        assert_eq!(
            normalize_url("http://acme.atlassian.net"),
            "https://acme.atlassian.net"
        );
        assert!(!sends_in_the_clear(&normalize_url(
            "http://acme.atlassian.net"
        )));
        assert_eq!(
            normalize_url("http://jira.corp/jira"),
            "http://jira.corp/jira"
        );
    }

    #[test]
    fn typed_urls_are_checked_before_a_round_trip_is_attempted() {
        assert_eq!(
            validate_url(" acme.atlassian.net "),
            Ok("https://acme.atlassian.net".to_string())
        );
        assert_eq!(
            validate_url("http://localhost:8080/jira"),
            Ok("http://localhost:8080/jira".to_string())
        );
        assert!(sends_in_the_clear("http://jira.corp/jira"));
        assert!(!sends_in_the_clear("http://localhost:8080/jira"));
        assert!(!sends_in_the_clear("http://127.0.0.1:2990"));
        assert!(!sends_in_the_clear("https://jira.corp"));
        assert!(!sends_in_the_clear("http://[::1]:8080"));
        assert!(sends_in_the_clear("http://[2001:db8::1]/jira"));
        assert!(validate_url("").is_err());
        assert!(validate_url("jira corp").is_err());
        assert!(validate_url("jira").is_err());
    }

    #[test]
    fn the_url_tells_us_which_product_and_therefore_which_credential() {
        let cloud = Deployment::guess_from_url("https://acme.atlassian.net");
        assert_eq!(cloud, Deployment::Cloud);
        assert_eq!(default_auth(cloud, false), AuthKind::ApiToken);
        assert!(needs_email(default_auth(cloud, false)));

        let dc = Deployment::guess_from_url("https://jira.corp.example/jira");
        assert_eq!(dc, Deployment::DataCenter);
        assert_eq!(default_auth(dc, false), AuthKind::Pat);
        assert!(!needs_email(default_auth(dc, false)));
        assert_eq!(default_auth(dc, true), AuthKind::ApiToken);
    }

    #[test]
    fn certificate_inspection_targets_the_right_host_and_port() {
        assert_eq!(
            host_and_port("https://jira.corp.example/jira"),
            Some(("jira.corp.example".into(), 443))
        );
        assert_eq!(
            host_and_port("https://jira.corp.example:8443"),
            Some(("jira.corp.example".into(), 8443))
        );
        assert_eq!(host_and_port("http://jira.corp.example"), None);
    }

    #[test]
    fn every_deployment_and_credential_has_a_readable_label() {
        for d in [Deployment::Cloud, Deployment::DataCenter] {
            assert_ne!(deployment_label(d), "");
            assert_ne!(auth_label(d.default_auth_kind()), "");
            assert_ne!(other_deployment(d), d);
        }
    }

    #[test]
    fn neighbours_are_grouped_by_server_and_keep_only_what_they_agree_on() {
        let parent = tempfile::tempdir().unwrap();
        let config = |dir: &str, body: &str| {
            let state = parent.path().join(dir).join(".jired");
            std::fs::create_dir_all(&state).unwrap();
            std::fs::write(state.join("config.toml"), body).unwrap();
        };
        config(
            "ALPHA",
            "[server]\nurl = \"https://jira.corp/\"\ndeployment = \"datacenter\"\n\
             [auth]\nkind = \"basic\"\nemail = \"ilya\"\n",
        );
        config(
            "BETA",
            "[server]\nurl = \"https://jira.corp\"\ndeployment = \"datacenter\"\n\
             [auth]\nkind = \"basic\"\nemail = \"robot\"\n",
        );
        config("CLOUD", "[server]\nurl = \"acme.atlassian.net\"\n");
        std::fs::create_dir_all(parent.path().join("notes")).unwrap();
        config("DELTA", "[server]\nurl = \"https://elsewhere.example\"\n");

        let found = neighbours(&parent.path().join("DELTA"));
        assert_eq!(found.len(), 2, "{found:?}");
        let corp = &found[0];
        assert_eq!(corp.url, "https://jira.corp");
        assert_eq!(corp.workspaces, ["ALPHA", "BETA"]);
        assert_eq!(corp.deployment.as_deref(), Some("datacenter"));
        assert_eq!(corp.auth_kind.as_deref(), Some("basic"));
        assert_eq!(corp.email, None, "two accounts are no answer");
        assert_eq!(found[1].url, "https://acme.atlassian.net");
    }

    #[test]
    fn identity_falls_back_to_whatever_is_known() {
        assert_eq!(who(Some("Ilya A"), Some("a@b.c"), "5b1"), "Ilya A <a@b.c>");
        assert_eq!(who(None, Some("a@b.c"), "5b1"), "a@b.c");
        assert_eq!(who(None, None, "5b1"), "5b1");
    }

    #[test]
    fn project_filtering_matches_key_or_name_case_insensitively() {
        let p = crate::api::Project {
            id: "1".into(),
            key: "PROJ".into(),
            name: "Platform".into(),
            project_type: None,
        };
        assert!(matches_filter(&p, ""));
        assert!(matches_filter(&p, "proj"));
        assert!(matches_filter(&p, "platf"));
        assert!(!matches_filter(&p, "ops"));
    }
}
