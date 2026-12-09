//! `jired fetch` [M1.8] — refresh the remote snapshot; never touches files.

use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, Result};
use crate::json::Out;
use clap::Args;

#[derive(Args, Debug, Clone, Default)]
pub struct FetchArgs {
    /// Only these issues: keys or file paths
    ///
    /// The same positional form `push`, `diff` and `resolve` take, so
    /// `jired pull PROJ-1` works like `jired push PROJ-1`.
    #[arg(value_name = "ISSUES", value_delimiter = ',')]
    pub positional_issues: Vec<String>,

    /// Restrict the fetch to issues matching this JQL
    #[arg(long, value_name = "JQL")]
    pub jql: Option<String>,

    /// Fetch issues in this sprint (name or id)
    #[arg(long, value_name = "SPRINT")]
    pub sprint: Option<String>,

    /// Fetch issues on this board (name or id)
    #[arg(long, value_name = "BOARD")]
    pub board: Option<String>,

    /// Only these issues (same as the positional form)
    #[arg(long, value_name = "KEYS", value_delimiter = ',')]
    pub issues: Vec<String>,

    /// Fetch issues updated at or after this time: `2026-12-01T09:00:00Z`,
    /// `2026-12-01 10:00` (your own clock), `2026-12-01`, or a time ago
    /// such as `2h`, `30m`, `3d`, `1w`
    #[arg(long, value_name = "TIME")]
    pub updated_since: Option<String>,

    /// Ignore the incremental watermark and refetch everything in scope
    #[arg(long)]
    pub full: bool,

    /// Skip changelogs to keep the state database small
    #[arg(long)]
    pub slim: bool,

    /// Run in every workspace under this directory, one after another
    ///
    /// Only in the directory that holds a workspace per project, never inside
    /// one. With `--json`, one `workspaces-run` document holds each
    /// workspace's own.
    ///
    /// Not with issues, `--jql`, `--sprint` or `--board`: each names
    /// something in one project.
    #[arg(
        long,
        conflicts_with_all = ["positional_issues", "issues", "jql", "sprint", "board"]
    )]
    pub all_workspaces: bool,
}

impl FetchArgs {
    /// What the engine is asked to do: both spellings of the named issues as
    /// one list.
    pub fn options(&self) -> crate::sync::fetch::FetchOptions {
        crate::sync::fetch::FetchOptions {
            issues: self
                .positional_issues
                .iter()
                .chain(self.issues.iter())
                .cloned()
                .collect(),
            jql: self.jql.clone(),
            sprint: self.sprint.clone(),
            board: self.board.clone(),
            updated_since: self.updated_since.clone(),
            full: self.full,
            slim: self.slim,
        }
    }
}

pub fn run(g: &GlobalArgs, args: &FetchArgs, out: Out) -> Result<ExitCode> {
    if args.all_workspaces {
        let one = FetchArgs {
            all_workspaces: false,
            ..args.clone()
        };
        return crate::cli::cmd::holding::fan_out(g, out, "fetch", |g: &GlobalArgs, out: Out| {
            run(g, &one, out)
        });
    }
    let mut ctx = Context::open(g, out)?;
    ctx.lock()?;
    let report = crate::sync::fetch::run(&mut ctx, &args.options())?;
    report.render(out);
    out.emit("fetch", &report);
    Ok(ExitCode::Success)
}
