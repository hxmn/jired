//! `jired groups` and `jired group` — groups in the server's directory.
//!
//! A GROUP is named by its name, matched whole and ignoring case. Cloud also
//! gives a group an id, and the calls there name it by that, since names can
//! repeat on Cloud; the id is looked up from the name.

use crate::api::directory as plan;
use crate::api::filter::Call;
use crate::api::{DirectoryUser, GroupRef, JiraApi};
use crate::cli::cmd::prompt::confirm;
use crate::cli::cmd::session::{connect, connect_instance, say_calls};
use crate::cli::cmd::user::{refuse_yourself, user_doc, user_id, user_line};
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
    /// Make a group
    Create(CreateArgs),
    /// Delete a group, optionally handing its place to another
    Delete(DeleteArgs),
    /// Add users to a group
    Add(MembersArgs),
    /// Take users out of a group
    Remove(MembersArgs),
}

#[derive(Args, Debug, Clone)]
pub struct CreateArgs {
    /// What the group is called
    #[arg(value_name = "NAME")]
    pub name: String,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct DeleteArgs {
    /// The group's name
    #[arg(value_name = "GROUP")]
    pub group: String,

    /// The group that takes this one's place in permission schemes, comment
    /// visibility and the like; its members are moved into it
    #[arg(long, value_name = "GROUP")]
    pub swap: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct MembersArgs {
    /// The group's name
    #[arg(value_name = "GROUP")]
    pub group: String,

    /// Users: usernames (account ids on Cloud), or `@[Name](id)`
    #[arg(value_name = "USERS", required = true)]
    pub users: Vec<String>,

    /// Show the API calls without sending them
    #[arg(long, short = 'n')]
    pub dry_run: bool,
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
        GroupCmd::Create(args) => create(g, args, out),
        GroupCmd::Delete(args) => delete(g, args, out),
        GroupCmd::Add(args) => members(g, args, true, out),
        GroupCmd::Remove(args) => members(g, args, false, out),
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
    let s = connect_instance(g, out)?;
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
    let s = connect_instance(g, out)?;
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

// ---- the writers -----------------------------------------------------------

/// A write the server answered and did not keep.
fn not_kept(what: String) -> JiredError {
    JiredError::unsupported_server(what)
        .with_hint("the server accepted the request and kept something else; check it in Jira")
}

/// Every member of a group, all pages: a group of a few hundred is common, and
/// a member missed on page two would be added twice or never taken out.
fn all_members(client: &dyn JiraApi, grp: &GroupRef) -> Result<Vec<DirectoryUser>> {
    const PAGE: usize = 50;
    let mut members = Vec::new();
    loop {
        let page = crate::api::block_on(client.group_members(grp, members.len(), PAGE))?;
        let got = page.members.len();
        members.extend(page.members);
        if got == 0 || members.len() >= page.total {
            return Ok(members);
        }
    }
}

// ---- create ----------------------------------------------------------------

fn create(g: &GlobalArgs, args: &CreateArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    if let Some(existing) = crate::api::block_on(client.find_group(&args.name))? {
        return Err(
            JiredError::usage(format!("group `{}` already exists", existing.name))
                .with_detail("group", existing.name.clone())
                .with_hint(format!("jired group show {}", existing.name)),
        );
    }
    let call = plan::create_group(client.deployment(), &args.name);
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "group-create",
            &json!({ "dry_run": true, "done": false, "group": Value::Null, "requests": [call] }),
        );
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.create_group(&args.name))?;
    let made = crate::api::block_on(client.find_group(&args.name))?.ok_or_else(|| {
        not_kept(format!(
            "the server accepted group `{}` but it is not there",
            args.name
        ))
    })?;
    out.say(format!("created group {}", made.name));
    out.emit(
        "group-create",
        &json!({ "dry_run": false, "done": true, "group": group_doc(&made), "requests": [call] }),
    );
    Ok(ExitCode::Success)
}

// ---- delete ----------------------------------------------------------------

fn delete(g: &GlobalArgs, args: &DeleteArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let grp = find(client, &args.group)?;
    let swap = args.swap.as_deref().map(|n| find(client, n)).transpose()?;
    if swap
        .as_ref()
        .is_some_and(|w| w.name.eq_ignore_ascii_case(&grp.name))
    {
        return Err(JiredError::usage(
            "--swap names the group being deleted: name another",
        ));
    }
    // Deleting a group you are in can take away the access that lets you put
    // it right. With a swap your membership moves to the other group.
    if swap.is_none() {
        let me = crate::api::block_on(client.myself())?.account_id;
        let mine = crate::api::block_on(client.user(&me))?
            .is_some_and(|u| u.groups.iter().any(|n| n.eq_ignore_ascii_case(&grp.name)));
        if mine {
            return Err(JiredError::usage(format!(
                "you are a member of `{}`: deleting it may take away your own access",
                grp.name
            ))
            .with_detail("group", grp.name.clone())
            .with_hint("--swap GROUP moves its members first"));
        }
    }
    let count = crate::api::block_on(client.group_members(&grp, 0, 1))?.total;
    let call = plan::remove_group(client.deployment(), &grp, swap.as_ref());
    let doc = |done: bool, requests: &[Call]| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "group": group_doc(&grp),
            "members": count,
            "swap": swap.as_ref().map(group_doc),
            "requests": requests,
        })
    };
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit("group-delete", &doc(false, std::slice::from_ref(&call)));
        return Ok(ExitCode::Success);
    }
    let question = format!(
        "delete group {} ({count} member{}){}?",
        grp.name,
        if count == 1 { "" } else { "s" },
        swap.as_ref()
            .map(|w| format!(", handing its place to {}", w.name))
            .unwrap_or_default()
    );
    if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
        out.say("cancelled — nothing was changed");
        out.emit("group-delete", &doc(false, &[]));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.remove_group(&grp, swap.as_ref()))?;
    if crate::api::block_on(client.find_group(&grp.name))?.is_some() {
        return Err(not_kept(format!(
            "the server accepted the deletion of `{}` but the group is still there",
            grp.name
        )));
    }
    out.say(format!("deleted group {}", grp.name));
    out.emit("group-delete", &doc(true, std::slice::from_ref(&call)));
    Ok(ExitCode::Success)
}

// ---- add, remove -----------------------------------------------------------

fn members(g: &GlobalArgs, args: &MembersArgs, add: bool, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let d = client.deployment();
    let grp = find(client, &args.group)?;

    // Every user is found before anything is sent: a typo in the third name
    // must not leave the first two changed and the rest not.
    let mut users = Vec::new();
    for arg in &args.users {
        let id = user_id(arg)?;
        let u = crate::api::block_on(client.user(&id))?
            .ok_or_else(|| crate::cli::cmd::user::no_such_user(&id))?;
        if !add {
            refuse_yourself(client, &u.id)?;
        }
        if !users.iter().any(|x: &DirectoryUser| x.id == u.id) {
            users.push(u);
        }
    }

    let current = all_members(client, &grp)?;
    let is_member = |u: &DirectoryUser| current.iter().any(|m| m.id == u.id);
    let mut planned = Vec::new();
    let mut skipped = Vec::new();
    for u in users {
        match (add, is_member(&u)) {
            (true, true) => skipped.push((u, "already a member")),
            (false, false) => skipped.push((u, "not a member")),
            _ => planned.push(u),
        }
    }
    let calls: Vec<Call> = planned
        .iter()
        .map(|u| match add {
            true => plan::add_member(d, &grp, &u.id),
            false => plan::remove_member(d, &grp, &u.id),
        })
        .collect();
    let action = if add { "add" } else { "remove" };
    let doc = |done: bool, requests: &[Call]| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "action": action,
            "group": group_doc(&grp),
            "users": planned.iter().map(user_doc).collect::<Vec<_>>(),
            "skipped": skipped
                .iter()
                .map(|(u, why)| json!({ "user": user_doc(u), "reason": why }))
                .collect::<Vec<_>>(),
            "requests": requests,
        })
    };
    for (u, why) in &skipped {
        out.say(style::out(DIM, format!("{}: {why}", u.id)));
    }
    if calls.is_empty() {
        out.say(format!("nothing to change in {}", grp.name));
        out.emit("group-update", &doc(false, &[]));
        return Ok(ExitCode::Success);
    }
    if args.dry_run {
        say_calls(&calls, out)?;
        out.emit("group-update", &doc(false, &calls));
        return Ok(ExitCode::Success);
    }

    for (i, u) in planned.iter().enumerate() {
        let sent = match add {
            true => crate::api::block_on(client.add_group_member(&grp, &u.id)),
            false => crate::api::block_on(client.remove_group_member(&grp, &u.id)),
        };
        sent.map_err(|e| {
            e.with_detail("sent", i).with_hint(format!(
                "{i} of {} {} sent before this one failed; `jired group show {}` says where \
                 it stands",
                planned.len(),
                if planned.len() == 1 { "was" } else { "were" },
                grp.name
            ))
        })?;
    }

    let after = all_members(client, &grp)?;
    for u in &planned {
        let there = after.iter().any(|m| m.id == u.id);
        if there != add {
            return Err(not_kept(format!(
                "the server accepted {} `{}` {} `{}`, but {} is {}a member",
                if add { "adding" } else { "removing" },
                u.id,
                if add { "to" } else { "from" },
                grp.name,
                u.id,
                if there { "still " } else { "not " }
            )));
        }
    }
    let names: Vec<&str> = planned.iter().map(|u| u.id.as_str()).collect();
    out.say(match add {
        true => format!("added to {}: {}", grp.name, names.join(", ")),
        false => format!("taken out of {}: {}", grp.name, names.join(", ")),
    });
    out.emit("group-update", &doc(true, &calls));
    Ok(ExitCode::Success)
}
