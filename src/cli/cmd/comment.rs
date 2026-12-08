//! `jired comment` [M3.2] — append a comment without hand-editing the file.
//!
//! With no issue named it asks which one, on the same screen `edit` and `open`
//! ask on. Only issues with a file are offered: the comment is staged into that
//! file and pushed from there, so an issue without one would be a key with
//! nothing to write the comment into.

use crate::cli::cmd::edit::{edit_issue, message_or_stdin, push_one, report_push};
use crate::cli::cmd::pick::{self, Listing};
use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::doc::{CommentBlock, CommentId};
use crate::error::{ExitCode, Result};
use crate::json::Out;
use clap::Args;

#[derive(Args, Debug, Clone, Default)]
pub struct CommentArgs {
    /// Issue to comment on: a key, or the path to its file; omit to search for one
    pub issue: Option<String>,
    /// Comment body (opens $EDITOR, or reads stdin, when omitted)
    #[arg(short = 'm', long = "message")]
    pub message: Option<String>,
    /// Send the comment immediately instead of leaving it staged
    #[arg(long)]
    pub push: bool,
    #[command(flatten)]
    pub notify: crate::cli::cmd::edit::NotifyArg,
    /// Show the API calls a push would make, send nothing, and leave the
    /// files as they were
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(g: &GlobalArgs, args: &CommentArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    ctx.lock()?;

    // Which issue, then what to say about it — that order, because the editor
    // the body may open wants the terminal that the picker is still holding,
    // and because "comment on what?" is the question that comes first anyway.
    let key = match &args.issue {
        Some(issue) => crate::project::naming::key_from_input(issue)?,
        None => pick::choose(&mut ctx, "Comment on which issue?", Listing::WithFiles)?,
    };
    let body = message_or_stdin(&args.message, "comment body")?;

    // A dry run stages to have something to plan from, and puts the file
    // back afterwards: left in place, the next plain `push` sent it.
    let before = match args.dry_run {
        true => Some(crate::cli::cmd::edit::Snapshot::take(
            &mut ctx,
            std::slice::from_ref(&key),
        )?),
        false => None,
    };
    let file = edit_issue(&mut ctx, &key, |doc| {
        doc.comments.push(CommentBlock {
            id: CommentId::New,
            author: String::new(),
            timestamp: String::new(),
            note: String::new(),
            body: body.clone(),
        });
        Ok(())
    })?;

    let pushed = if args.push || args.dry_run {
        let report = push_one(&mut ctx, &key, args.dry_run, args.notify.no_notify);
        if let Some(before) = before {
            before.restore(&mut ctx)?;
        }
        let report = report?;
        report_push(&report, out);
        Some(report)
    } else {
        None
    };

    match &pushed {
        Some(report) if report.dry_run => {}
        Some(report) if report.results.iter().all(|r| r.ok) => {
            out.say(format!("commented on {key}"))
        }
        Some(_) => out.say(format!(
            "the comment is staged in {file}, but the push failed — \
             fix the cause and run `jired push`"
        )),
        None => out.say(format!(
            "staged a comment on {key} in {file} — run `jired push` to send it"
        )),
    }

    out.emit(
        "comment",
        &serde_json::json!({
            "key": key,
            "file": file,
            "pushed": pushed.is_some(),
            "push": pushed,
        }),
    );
    Ok(match pushed {
        Some(report) => report.exit_code(),
        None => ExitCode::Success,
    })
}
