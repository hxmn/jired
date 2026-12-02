//! What every command that talks to the server there and then starts from.
//!
//! `jired filter`, `jired user`, `jired group` and their neighbours have no file
//! to stage a change in: each write goes to the server at once, and `-n` prints
//! the calls instead. They share the opening — a workspace, a client, and who
//! "you" are — and the way a dry run prints a call, so that every one of them
//! shows a plan the same way. (Not to be confused with `store::session`, which
//! keeps the credential this opens a client with.)

use crate::api::filter::Call;
use crate::api::JiraApi;
use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::Result;
use crate::json::Out;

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
