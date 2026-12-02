//! `jired user` — people in the server's directory, as an administrator sees
//! them.
//!
//! `jired users` lists the people a workspace's issues mention, offline; this
//! asks the server, and its writers change accounts there and then, as
//! `jired filter` changes a filter: there is no file to stage in, so every
//! write has `-n/--dry-run`, and every write reads the account back afterwards
//! rather than trusting a 2xx.
//!
//! A USER is what the deployment names a person by — a username on Data
//! Center, an account id on Cloud — or the mention form `jired users` prints.
//! Never an e-mail address or a display name: `jired user find` gets from
//! those to the id.

use crate::api::{Deployment, DirectoryUser};
use crate::cli::cmd::session::connect;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

#[derive(Subcommand, Debug, Clone)]
pub enum UserCmd {
    /// One user: name, e-mail, status, groups and product access
    Show(ShowArgs),
    /// Search the server's users by name, username or e-mail
    Find(FindArgs),
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    /// The user: a username (an account id on Cloud), or `@[Name](id)`
    #[arg(value_name = "USER")]
    pub user: String,
}

#[derive(Args, Debug, Clone)]
pub struct FindArgs {
    /// Part of a name, a username or an e-mail address
    #[arg(value_name = "TEXT")]
    pub text: String,

    /// At most this many
    #[arg(long, value_name = "N", default_value_t = 20)]
    pub limit: usize,
}

impl UserCmd {
    /// Whether stdout is the answer rather than an account of a change.
    pub fn prints_its_answer(&self) -> bool {
        matches!(self, UserCmd::Show(_) | UserCmd::Find(_))
    }
}

pub fn run(g: &GlobalArgs, cmd: &UserCmd, out: Out) -> Result<ExitCode> {
    match cmd {
        UserCmd::Show(args) => show(g, args, out),
        UserCmd::Find(args) => find(g, args, out),
    }
}

/// A user, as every document of these commands spells one.
pub(crate) fn user_doc(u: &DirectoryUser) -> Value {
    json!({
        "id": u.id,
        "key": u.key,
        "display_name": u.display_name,
        "email": u.email,
        "active": u.active,
        "mention": mention(u),
        "groups": u.groups,
        "application_roles": u.application_roles,
    })
}

/// `@[Name](id)`, the spelling an issue file and `jired users` use.
pub(crate) fn mention(u: &DirectoryUser) -> String {
    format!("@[{}]({})", u.display_name, u.id)
}

/// The id a USER argument names: a mention is read for its id.
pub(crate) fn user_id(arg: &str) -> Result<String> {
    crate::value::parse_user(arg)
        .ok_or_else(|| JiredError::usage("a user is needed: a username, or `@[Name](id)`"))
}

/// The refusal for a user the server does not have.
pub(crate) fn no_such_user(id: &str) -> JiredError {
    JiredError::usage(format!("no user `{id}`"))
        .with_detail("user", id.to_string())
        .with_hint(format!("jired user find {id}"))
}

/// One line of a listing: id, name, e-mail, and `inactive` when so.
pub(crate) fn user_line(u: &DirectoryUser) -> String {
    let mut line = format!("{}  {}", u.id, u.display_name);
    if let Some(email) = &u.email {
        line.push_str("  ");
        line.push_str(&style::out(DIM, email));
    }
    if !u.active {
        line.push_str("  ");
        line.push_str(&style::out(DIM, "inactive"));
    }
    line
}

// ---- show ------------------------------------------------------------------

fn show(g: &GlobalArgs, args: &ShowArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let id = user_id(&args.user)?;
    let u = crate::api::block_on(client.user(&id))?.ok_or_else(|| no_such_user(&id))?;

    out.say(user_line(&u));
    let row = |label: &str, value: &str| format!("  {:<9} {value}", label);
    if client.deployment() == Deployment::DataCenter {
        if let Some(key) = &u.key {
            out.say(row("key", key));
        }
    }
    out.say(row("status", if u.active { "active" } else { "inactive" }));
    out.say(row("mention", &mention(&u)));
    if !u.groups.is_empty() {
        out.say(row("groups", &u.groups.join(", ")));
    }
    if !u.application_roles.is_empty() {
        out.say(row("access", &u.application_roles.join(", ")));
    }
    out.emit("user", &json!({ "user": user_doc(&u) }));
    Ok(ExitCode::Success)
}

// ---- find ------------------------------------------------------------------

fn find(g: &GlobalArgs, args: &FindArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let users = crate::api::block_on(s.client.find_users(&args.text, args.limit))?;
    if users.is_empty() {
        out.say(format!("no user matches `{}`", args.text));
    }
    for u in &users {
        out.say(user_line(u));
    }
    out.emit(
        "user-search",
        &json!({
            "query": args.text,
            "users": users.iter().map(user_doc).collect::<Vec<_>>(),
        }),
    );
    Ok(ExitCode::Success)
}
