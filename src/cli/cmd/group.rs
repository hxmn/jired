//! `jired groups` and `jired group` — groups in the server's directory.
//!
//! A GROUP is named by its name, matched whole and ignoring case. Cloud also
//! gives a group an id, and the calls there name it by that, since names can
//! repeat on Cloud; the id is looked up from the name.

use crate::api::{GroupRef, JiraApi};
use crate::cli::cmd::session::connect;
use crate::cli::cmd::user::{user_doc, user_line};
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

#[derive(Args, Debug, Clone, Default)]
pub struct GroupsArgs {
    /// Only the groups whose name contains this
    #[arg(value_name = "TEXT")]
    pub text: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum GroupCmd {
    /// A group and its members
    Show(ShowArgs),
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    /// The group's name
    #[arg(value_name = "GROUP")]
    pub group: String,

    /// List at most this many members
    #[arg(long, value_name = "N", default_value_t = 50)]
    pub limit: usize,
}

impl GroupCmd {
    /// Whether stdout is the answer rather than an account of a change.
    pub fn prints_its_answer(&self) -> bool {
        matches!(self, GroupCmd::Show(_))
    }
}

pub fn run(g: &GlobalArgs, cmd: &GroupCmd, out: Out) -> Result<ExitCode> {
    match cmd {
        GroupCmd::Show(args) => show(g, args, out),
    }
}

/// The group a GROUP argument names, or the refusal for one the server does
/// not have.
pub(crate) fn find(client: &dyn JiraApi, name: &str) -> Result<GroupRef> {
    crate::api::block_on(client.find_group(name))?.ok_or_else(|| no_such_group(name))
}

pub(crate) fn no_such_group(name: &str) -> JiredError {
    JiredError::usage(format!("no group named `{name}`"))
        .with_detail("group", name.to_string())
        .with_hint(format!("jired groups {name}"))
}

/// A group, as every document of these commands spells one.
pub(crate) fn group_doc(g: &GroupRef) -> Value {
    json!({ "name": g.name, "id": g.id })
}

// ---- groups ----------------------------------------------------------------

pub fn run_list(g: &GlobalArgs, args: &GroupsArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let text = args.text.as_deref().unwrap_or_default();
    let mut groups = crate::api::block_on(s.client.groups(text))?;
    groups.sort_by_key(|g| g.name.to_lowercase());
    for grp in &groups {
        out.say(&grp.name);
    }
    if groups.is_empty() {
        out.say(match &args.text {
            Some(t) => format!("no group's name contains `{t}`"),
            None => "no groups".to_string(),
        });
    }
    out.emit(
        "groups",
        &json!({
            "query": args.text,
            "groups": groups.iter().map(group_doc).collect::<Vec<_>>(),
        }),
    );
    Ok(ExitCode::Success)
}

// ---- show ------------------------------------------------------------------

fn show(g: &GlobalArgs, args: &ShowArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let grp = find(client, &args.group)?;
    let page = crate::api::block_on(client.group_members(&grp, 0, args.limit))?;

    out.say(&grp.name);
    out.say(style::out(
        DIM,
        format!(
            "{} member{}",
            page.total,
            if page.total == 1 { "" } else { "s" }
        ),
    ));
    for u in &page.members {
        out.say(format!("  {}", user_line(u)));
    }
    if page.total > page.members.len() {
        out.say(style::out(
            DIM,
            format!("  … and {} more (--limit)", page.total - page.members.len()),
        ));
    }
    out.emit(
        "group",
        &json!({
            "group": group_doc(&grp),
            "members": page.members.iter().map(user_doc).collect::<Vec<_>>(),
            "total": page.total,
        }),
    );
    Ok(ExitCode::Success)
}
