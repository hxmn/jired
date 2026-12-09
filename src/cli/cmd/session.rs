//! What every command that talks to the server there and then starts from.
//!
//! `jired filter`, `jired user`, `jired group` and their neighbours have no file
//! to stage a change in: each write goes to the server at once, and `-n` prints
//! the calls instead. They share the opening — a workspace, a client, and who
//! "you" are — and the way a dry run prints a call, so that every one of them
//! shows a plan the same way. (Not to be confused with `store::session`, which
//! keeps the credential this opens a client with.)
//!
//! The commands that only read the instance can also run where no workspace
//! is, from the directory that holds them: see [`connect_instance`].

use crate::api::filter::Call;
use crate::api::JiraApi;
use crate::auth::CredStore;
use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{JiredError, Result};
use crate::json::Out;
use crate::store::session::{Account, SessionStore};
use crate::workspace::Workspace;
use std::path::{Path, PathBuf};

/// The workspace, a client, and the signed-in account's id as the session
/// recorded it.
pub(crate) struct Session {
    pub(crate) ctx: Context,
    pub(crate) client: Box<dyn JiraApi>,
    pub(crate) me: Option<String>,
}

pub(crate) fn connect(g: &GlobalArgs, out: Out) -> Result<Session> {
    let mut ctx = Context::open(g, out)?;
    let session = crate::store::session::SessionStore::open(&ctx.workspace)?;
    let account = session.require_account()?;
    let client = ctx.client_for(&account)?;
    Ok(Session {
        ctx,
        client,
        me: account.account_id.clone(),
    })
}

/// [`connect`] for a command that reads the instance and nothing of a
/// workspace: `roles`, `groups`, `issue-types` and their neighbours.
///
/// Inside a workspace it is `connect`. Outside one, in the directory that
/// holds a workspace per project — the layout `init` already reads its
/// neighbours from — it borrows the account of the workspaces there, so that
/// asking about the instance no longer means `cd`-ing into an arbitrary
/// project first. Writes keep [`connect`]: a change sent to whichever server
/// the directories happen to name is too implicit.
pub(crate) fn connect_instance(g: &GlobalArgs, out: Out) -> Result<Session> {
    let root = root(g)?;
    if in_workspace(g, &root) {
        return connect(g, out);
    }
    let account = lender(&root, g.dir.is_some())?;
    let mut ctx = Context::open_outside(g, out, root)?;
    let client = ctx.client_for(&account)?;
    Ok(Session {
        ctx,
        client,
        me: account.account_id.clone(),
    })
}

/// The commands [`connect_instance`] lets run from the holding directory, as
/// argv after `jired`. The root agent docs list them from here, and a test
/// holds each to the read-only grants.
pub(crate) const INSTANCE_READS: &[&[&str]] = &[
    &["projects"],
    &["fields"],
    &["issue-types"],
    &["statuses"],
    &["priorities"],
    &["resolutions"],
    &["link-types"],
    &["roles"],
    &["groups"],
    &["group", "show"],
    &["user", "show"],
    &["user", "find"],
    &["filters"],
    &["filter", "show"],
    &["filter", "run"],
    &["permission-schemes"],
    &["permission-scheme", "show"],
];

/// Where the command was asked to run: `--dir`, or here.
pub(crate) fn root(g: &GlobalArgs) -> Result<PathBuf> {
    match &g.dir {
        Some(dir) => Ok(dir.clone()),
        None => Ok(std::env::current_dir()?),
    }
}

/// Whether [`Context::open`] would find a workspace: `--dir` names one
/// itself, and without it one encloses the current directory.
pub(crate) fn in_workspace(g: &GlobalArgs, root: &Path) -> bool {
    match &g.dir {
        Some(dir) => Workspace::at(dir).is_initialized(),
        None => Workspace::discover(root).is_ok(),
    }
}

/// The account of the workspaces directly under `root`, when they all name
/// one server.
///
/// The credential has to be one another directory may use: the keychain or
/// the user's credential file, both kept per account rather than per
/// workspace. One in a workspace's own `session.db` (`creds.storage =
/// local_db`) was put there to stay with that workspace, and is not lent.
/// Where several workspaces could lend one, the first by name does; they
/// are accounts on the same server.
fn lender(root: &Path, named: bool) -> Result<Account> {
    let mut found: Vec<(String, Account)> = Vec::new();
    for member in crate::cli::cmd::holding::workspaces_under(root) {
        let ws = Workspace::at(&member.dir);
        if !ws.session_db_path().is_file() {
            continue;
        }
        match SessionStore::open(&ws).and_then(|s| s.account()) {
            Ok(Some(account)) => found.push((member.name, account)),
            Ok(None) => {}
            // One unreadable workspace is no reason to refuse the others.
            Err(e) => tracing::warn!("{}: {}", member.dir.display(), e.message),
        }
    }

    if found.is_empty() {
        let message = match named {
            true => format!(
                "no jired workspace in {}, nor in the directories it holds",
                root.display()
            ),
            false => format!(
                "no jired workspace found in {} or any parent directory, nor in the \
                 directories it holds",
                root.display()
            ),
        };
        return Err(JiredError::usage(message)
            .with_detail("dir", root.display().to_string())
            .with_hint(
                "run it from a workspace, or from the directory that holds them; \
                 `jired init` creates one",
            ));
    }

    let mut servers: Vec<(String, Vec<String>)> = Vec::new();
    for (name, account) in &found {
        let url = account.base_url.trim_end_matches('/').to_string();
        match servers.iter_mut().find(|(u, _)| *u == url) {
            Some((_, names)) => names.push(name.clone()),
            None => servers.push((url, vec![name.clone()])),
        }
    }
    if servers.len() > 1 {
        let listed: Vec<serde_json::Value> = servers
            .iter()
            .map(|(url, names)| serde_json::json!({ "url": url, "workspaces": names }))
            .collect();
        return Err(JiredError::missing_value(format!(
            "the workspaces here use {} servers: {}",
            servers.len(),
            servers
                .iter()
                .map(|(url, names)| format!("{url} ({})", names.join(", ")))
                .collect::<Vec<_>>()
                .join("; ")
        ))
        .with_detail("servers", listed)
        .with_hint("run it from inside a workspace of the server you mean"));
    }

    let (kept, lendable): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|(_, a)| a.secret_location() == CredStore::LocalDb);
    match lendable.into_iter().next() {
        Some((name, account)) => {
            tracing::info!("using the account of {name} for {}", account.base_url);
            Ok(account)
        }
        None => {
            let names: Vec<String> = kept.into_iter().map(|(n, _)| n).collect();
            Err(JiredError::auth(format!(
                "the workspaces here keep their credential in their own .jired/session.db, \
                 which no other directory may use: {}",
                names.join(", ")
            ))
            .with_detail("workspaces", names)
            .with_hint(
                "run it from inside one, or move one's credential to the shared store: \
                 `jired config set creds.storage user_config` there, then `jired doctor`",
            ))
        }
    }
}

/// A dry run's plan: each call's method and path, then its body.
pub(crate) fn say_calls(calls: &[Call], out: Out) -> Result<()> {
    for call in calls {
        out.say(format!("{} {}", call.method, call.path));
        if !call.body.is_null() {
            out.say(serde_json::to_string_pretty(&call.body)?);
        }
    }
    Ok(())
}
