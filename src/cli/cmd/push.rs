//! `jired push` [M2.8, M2.9] — apply the working-copy delta to Jira.

use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, Result};
use crate::json::Out;
use clap::Args;

#[derive(Args, Debug, Clone, Default)]
pub struct PushArgs {
    /// Push only these issues: keys or file paths (default: every dirty issue,
    /// and permission-scheme.toml; name that file to push it alone)
    #[arg(value_delimiter = ',')]
    pub issues: Vec<String>,

    /// Show the exact API calls and diffs without sending anything
    #[arg(long, short = 'n', visible_alias = "preview")]
    pub dry_run: bool,

    /// Print each planned description, comment and worklog note as it will be
    /// sent: wiki markup on Data Center, ADF on Cloud
    ///
    /// The `--json` request body holds the same text escaped into a string;
    /// this is the readable form, the one that shows what Jira will make of
    /// the file's Markdown.
    #[arg(long)]
    pub show_body: bool,

    /// Push even when the server changed since the last sync
    #[arg(long)]
    pub force: bool,

    /// Allow pushing regions whose original rich-text markup cannot be preserved
    #[arg(long)]
    pub allow_lossy: bool,

    /// Allow deleting comments removed from the file
    #[arg(long)]
    pub allow_comment_delete: bool,

    /// Allow deleting worklogs removed from the file
    #[arg(long)]
    pub allow_worklog_delete: bool,

    /// Replay operations left pending by an interrupted push
    #[arg(long)]
    pub resume: bool,

    /// Re-fetch issues refused as stale and retry the ones that still merge
    ///
    /// A worklog somebody added has nothing to do with the labels you are
    /// sending; dropping the issue over it is stricter than it needs to be.
    /// An issue whose incoming change touches a field you also changed is a
    /// real conflict and is still refused.
    #[arg(long, conflicts_with = "force")]
    pub refresh_stale: bool,

    /// Re-read every pushed issue and report any field that does not match
    /// the file (exit 10)
    ///
    /// A 2xx is not proof: Jira accepts writes it does not apply. This compares
    /// what each file asked for — the editable fields, the links (web ones
    /// too), the description and the checklist — with what the server holds
    /// afterwards, and names every difference.
    #[arg(long)]
    pub verify: bool,
}

impl PushArgs {
    /// What the engine is asked to do; `--show-body` is the report's business.
    pub fn options(&self) -> crate::sync::push::PushOptions {
        use crate::sync::push::SchemePush;
        let (files, issues): (Vec<String>, Vec<String>) = self
            .issues
            .iter()
            .cloned()
            .partition(|a| crate::doc::permissions::names_file(a));
        // A bare push sends everything there is, the scheme too; naming
        // something narrows it to what was named. `--resume` is about issues
        // an earlier push left unfinished, which the scheme never is.
        let scheme = match (files.is_empty(), issues.is_empty()) {
            (false, true) => SchemePush::Only,
            (false, false) => SchemePush::Include,
            (true, true) if !self.resume => SchemePush::Include,
            (true, _) => SchemePush::Skip,
        };
        crate::sync::push::PushOptions {
            issues,
            scheme,
            dry_run: self.dry_run,
            force: self.force,
            allow_lossy: self.allow_lossy,
            allow_comment_delete: self.allow_comment_delete,
            allow_worklog_delete: self.allow_worklog_delete,
            resume: self.resume,
            refresh_stale: self.refresh_stale,
            verify: self.verify,
        }
    }
}

pub fn run(g: &GlobalArgs, args: &PushArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    ctx.lock()?;

    // Push is the one command that changes somebody else's data, and it used to
    // send everything dirty with no preview and no question. Planning first
    // costs nothing — a dry run makes no calls — and turns the confirmation into
    // an accurate list rather than a count.
    if !args.dry_run && ctx.resolver.interactive() && !ctx.yes {
        let plan_args = crate::sync::push::PushOptions {
            dry_run: true,
            ..args.options()
        };
        let plan = crate::sync::push::run(&mut ctx, &plan_args)?;
        if plan.results.is_empty() && plan.permission_scheme.is_none() {
            plan.render(out);
            out.emit("push", &plan);
            return Ok(ExitCode::Success);
        }
        for line in plan.plan_lines(false) {
            out.say(line);
        }
        if args.show_body {
            for line in plan.body_lines() {
                out.say(line);
            }
        }
        let across = match (plan.results.len(), plan.permission_scheme.is_some()) {
            (n, false) => format!("{n} issue(s)"),
            (0, true) => "the permission scheme".to_string(),
            (n, true) => format!("{n} issue(s) and the permission scheme"),
        };
        let question = format!("send {} operation(s) across {across}?", plan.op_count());
        if !crate::cli::cmd::prompt::confirm(&question, false, true)? {
            out.say("cancelled — nothing was sent");
            // The plan's own document, said to be cancelled: one with only
            // `cancelled` and `planned` lacked what `jired/push/1` requires.
            let mut doc = serde_json::to_value(&plan)?;
            doc["cancelled"] = serde_json::Value::Bool(true);
            out.emit("push", &doc);
            return Ok(ExitCode::Success);
        }
    }

    let report = crate::sync::push::run(&mut ctx, &args.options())?;
    report.render_with(out, args.show_body && report.dry_run);
    out.emit("push", &report);
    Ok(report.exit_code())
}
