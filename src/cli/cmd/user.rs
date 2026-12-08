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

use crate::api::directory as plan;
use crate::api::filter::Call;
use crate::api::{Deployment, DirectoryUser, JiraApi, NewUser, UserUpdate};
use crate::cli::cmd::prompt::confirm;
use crate::cli::cmd::session::{connect, connect_instance, say_calls};
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{ArgGroup, Args, Subcommand};
use serde_json::{json, Value};

#[derive(Subcommand, Debug, Clone)]
pub enum UserCmd {
    /// One user: name, e-mail, status, groups and product access
    Show(ShowArgs),
    /// Search the server's users by name, username or e-mail
    Find(FindArgs),
    /// Make an account; on Cloud, invite someone to the site
    Create(CreateArgs),
    /// Change a user's display name, e-mail address or username (Data Center)
    Edit(EditArgs),
    /// Stop a user from signing in, keeping their history (Data Center)
    Deactivate(OneUserArgs),
    /// Let a deactivated user sign in again (Data Center)
    Activate(OneUserArgs),
    /// Delete a user; on Cloud, take them off the site
    Remove(OneUserArgs),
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

#[derive(Args, Debug, Clone)]
pub struct CreateArgs {
    /// Their e-mail address
    #[arg(long, value_name = "ADDRESS")]
    pub email: String,

    /// Their display name (Data Center; on Cloud the person names themselves)
    #[arg(long, value_name = "TEXT")]
    pub name: Option<String>,

    /// The username they sign in with (Data Center only)
    #[arg(long, value_name = "NAME")]
    pub username: Option<String>,

    /// Add them to this group; repeat for several
    #[arg(long, value_name = "GROUP")]
    pub group: Vec<String>,

    /// Have Jira mail them a link to set a password (Data Center)
    #[arg(long)]
    pub notify: bool,

    /// Show the API calls without sending them
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("change").required(true).multiple(true).args(["name", "email", "username"])))]
pub struct EditArgs {
    /// The user: a username, or `@[Name](id)`
    #[arg(value_name = "USER")]
    pub user: String,

    /// A new display name
    #[arg(long, value_name = "TEXT")]
    pub name: Option<String>,

    /// A new e-mail address
    #[arg(long, value_name = "ADDRESS")]
    pub email: Option<String>,

    /// A new username
    #[arg(long, value_name = "NAME")]
    pub username: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct OneUserArgs {
    /// The user: a username (an account id on Cloud), or `@[Name](id)`
    #[arg(value_name = "USER")]
    pub user: String,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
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
        UserCmd::Create(args) => create(g, args, out),
        UserCmd::Edit(args) => edit(g, args, out),
        UserCmd::Deactivate(args) => set_active(g, args, false, out),
        UserCmd::Activate(args) => set_active(g, args, true, out),
        UserCmd::Remove(args) => remove(g, args, out),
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
    let s = connect_instance(g, out)?;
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
    let s = connect_instance(g, out)?;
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

// ---- shared by the writers -------------------------------------------------

/// What Cloud cannot do through Jira's own API: an account there belongs to
/// the Atlassian organization, which has an API of its own that jired does not
/// use. Decided before any request, so that `-n` shows it too.
fn cloud_refuses(client: &dyn JiraApi, what: &str) -> Result<()> {
    if client.deployment() == Deployment::Cloud {
        return Err(JiredError::unsupported_server(format!(
            "Jira Cloud accounts are changed through Atlassian's organization API, \
             which jired does not use: it cannot {what} a user"
        ))
        .with_hint("change the account at admin.atlassian.com"));
    }
    Ok(())
}

/// The user a USER argument names, as the server holds them now.
fn resolve(client: &dyn JiraApi, arg: &str) -> Result<DirectoryUser> {
    let id = user_id(arg)?;
    crate::api::block_on(client.user(&id))?.ok_or_else(|| no_such_user(&id))
}

/// Refused for the account jired is signed in as: deactivating or removing it
/// ends the session that would have to put it right.
pub(crate) fn refuse_yourself(client: &dyn JiraApi, id: &str) -> Result<()> {
    let me = crate::api::block_on(client.myself())?;
    if me.account_id.eq_ignore_ascii_case(id) {
        return Err(
            JiredError::usage("that is the account jired is signed in as")
                .with_detail("user", id.to_string())
                .with_hint("do it in Jira, as another administrator"),
        );
    }
    Ok(())
}

/// A failed change to a user, with the hint a read-only directory needs: Jira
/// answers 400 or 403 in its own words, which do not say that LDAP or Crowd is
/// why.
fn directory_hint(err: JiredError) -> JiredError {
    match err.details.get("status").and_then(Value::as_u64) {
        Some(400 | 403) => err.with_hint(
            "this account may live in an external directory (LDAP, Crowd), which Jira \
             cannot change",
        ),
        _ => err,
    }
}

/// A write the server answered and did not keep.
fn not_kept(what: String) -> JiredError {
    JiredError::unsupported_server(what)
        .with_hint("the server accepted the request and kept something else; check it in Jira")
}

fn label(u: &DirectoryUser) -> String {
    format!("{} ({})", u.id, u.display_name)
}

// ---- create ----------------------------------------------------------------

fn create(g: &GlobalArgs, args: &CreateArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let d = client.deployment();

    let new = match d {
        Deployment::DataCenter => {
            let (Some(username), Some(name)) = (&args.username, &args.name) else {
                return Err(JiredError::usage(
                    "a Data Center user needs --username and --name",
                ));
            };
            if crate::api::block_on(client.user(username))?.is_some() {
                return Err(
                    JiredError::usage(format!("user `{username}` already exists"))
                        .with_detail("user", username.clone())
                        .with_hint(format!("jired user show {username}")),
                );
            }
            NewUser {
                username: Some(username.clone()),
                display_name: name.clone(),
                email: args.email.clone(),
                notify: args.notify,
            }
        }
        // An invitation carries an e-mail address and nothing else: the person
        // picks their own name when they accept it.
        Deployment::Cloud => {
            if args.username.is_some() || args.name.is_some() {
                return Err(JiredError::usage(
                    "Jira Cloud accounts name themselves: --username and --name are not used",
                ));
            }
            NewUser {
                username: None,
                display_name: String::new(),
                email: args.email.clone(),
                notify: args.notify,
            }
        }
    };

    let mut groups = Vec::new();
    for name in &args.group {
        groups.push(crate::cli::cmd::group::find(client, name)?);
    }

    let planned_id = match d {
        Deployment::DataCenter => new.username.clone().unwrap_or_default(),
        Deployment::Cloud => plan::NEW_ACCOUNT.to_string(),
    };
    let mut calls = vec![plan::create_user(d, &new)];
    calls.extend(
        groups
            .iter()
            .map(|grp| plan::add_member(d, grp, &planned_id)),
    );

    if args.dry_run {
        say_calls(&calls, out)?;
        out.emit(
            "user-create",
            &json!({ "dry_run": true, "done": false, "user": Value::Null, "requests": calls }),
        );
        return Ok(ExitCode::Success);
    }

    crate::api::block_on(client.create_user(&new))?;
    let id = match d {
        Deployment::DataCenter => planned_id,
        // The invited account's id is the server's to give, and the only way
        // to learn it is to look the address up.
        Deployment::Cloud => crate::api::block_on(client.find_users(&new.email, 5))?
            .into_iter()
            .find(|u| u.email.as_deref() == Some(new.email.as_str()))
            .map(|u| u.id)
            .ok_or_else(|| {
                not_kept(format!(
                    "the invitation for {} was accepted, but no account with that \
                     address can be found",
                    new.email
                ))
            })?,
    };
    let mut sent = vec![calls[0].clone()];
    for grp in &groups {
        crate::api::block_on(client.add_group_member(grp, &id)).map_err(|e| {
            e.with_detail("sent", sent.len())
                .with_hint("the user exists; add the rest with `jired group add`")
        })?;
        sent.push(plan::add_member(d, grp, &id));
    }

    let u = crate::api::block_on(client.user(&id))?
        .ok_or_else(|| not_kept(format!("user `{id}` was created but is not there")))?;
    if d == Deployment::DataCenter && u.display_name != new.display_name {
        return Err(not_kept(format!(
            "user `{id}` was created with the display name `{}`, not `{}`",
            u.display_name, new.display_name
        )));
    }
    if u.email.as_deref() != Some(new.email.as_str()) {
        return Err(not_kept(format!(
            "user `{id}` was created with the e-mail address {:?}, not `{}`",
            u.email, new.email
        )));
    }
    for grp in &groups {
        if !u.groups.iter().any(|g| g.eq_ignore_ascii_case(&grp.name)) {
            return Err(not_kept(format!(
                "user `{id}` was added to `{}` but is not a member",
                grp.name
            )));
        }
    }

    out.say(match d {
        Deployment::DataCenter => format!("created user {}", label(&u)),
        Deployment::Cloud => format!("invited {} as {}", new.email, u.id),
    });
    out.emit(
        "user-create",
        &json!({ "dry_run": false, "done": true, "user": user_doc(&u), "requests": sent }),
    );
    Ok(ExitCode::Success)
}

// ---- edit, activate, deactivate --------------------------------------------

/// One field of an edit, for the document and the line that reports it.
fn change(field: &str, from: impl Into<Value>, to: impl Into<Value>) -> Value {
    json!({ "field": field, "from": from.into(), "to": to.into() })
}

fn edit(g: &GlobalArgs, args: &EditArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    cloud_refuses(client, "edit")?;
    let u = resolve(client, &args.user)?;

    // A value equal to the one held is dropped: sending it would be a write
    // that changes nothing, and a read-back that proves nothing.
    let mut update = UserUpdate::default();
    let mut changes = Vec::new();
    if let Some(name) = args.name.as_ref().filter(|n| **n != u.display_name) {
        update.display_name = Some(name.clone());
        changes.push(change("display_name", u.display_name.clone(), name.clone()));
    }
    if let Some(email) = args.email.as_ref().filter(|e| Some(*e) != u.email.as_ref()) {
        update.email = Some(email.clone());
        changes.push(change("email", u.email.clone(), email.clone()));
    }
    if let Some(name) = args.username.as_ref().filter(|n| **n != u.id) {
        update.username = Some(name.clone());
        changes.push(change("username", u.id.clone(), name.clone()));
    }
    apply_update(&s, client, &u, update, changes, "edit", args.dry_run, out)
}

fn set_active(g: &GlobalArgs, args: &OneUserArgs, active: bool, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    cloud_refuses(client, if active { "activate" } else { "deactivate" })?;
    let u = resolve(client, &args.user)?;
    if !active {
        refuse_yourself(client, &u.id)?;
    }
    let (update, changes) = if u.active == active {
        (UserUpdate::default(), Vec::new())
    } else {
        (
            UserUpdate {
                active: Some(active),
                ..Default::default()
            },
            vec![change("active", u.active, active)],
        )
    };
    let action = if active { "activate" } else { "deactivate" };
    apply_update(&s, client, &u, update, changes, action, args.dry_run, out)
}

#[allow(clippy::too_many_arguments)]
fn apply_update(
    s: &crate::cli::cmd::session::Session,
    client: &dyn JiraApi,
    u: &DirectoryUser,
    update: UserUpdate,
    changes: Vec<Value>,
    action: &str,
    dry_run: bool,
    out: Out,
) -> Result<ExitCode> {
    let doc = |user: &DirectoryUser, done: bool, requests: &[Call]| {
        json!({
            "dry_run": dry_run,
            "done": done,
            "action": action,
            "user": user_doc(user),
            "changes": changes,
            "requests": requests,
        })
    };
    if update.is_empty() {
        out.say(match action {
            "activate" => format!("nothing to change: {} is already active", label(u)),
            "deactivate" => format!("nothing to change: {} is already inactive", label(u)),
            _ => format!("nothing to change: {} already has those values", label(u)),
        });
        out.emit("user-update", &doc(u, false, &[]));
        return Ok(ExitCode::Success);
    }
    let call = plan::update_user(client.deployment(), &u.id, &update);
    if dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit("user-update", &doc(u, false, std::slice::from_ref(&call)));
        return Ok(ExitCode::Success);
    }
    if action == "deactivate" {
        let question = format!("deactivate user {}?", label(u));
        if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
            out.say("cancelled — nothing was changed");
            out.emit("user-update", &doc(u, false, &[]));
            return Ok(ExitCode::Success);
        }
    }
    crate::api::block_on(client.update_user(&u.id, &update)).map_err(directory_hint)?;

    let id = update.username.clone().unwrap_or_else(|| u.id.clone());
    let after = crate::api::block_on(client.user(&id))?
        .ok_or_else(|| not_kept(format!("user `{id}` is not there after the change")))?;
    let kept = |field: &str, want: &Option<String>, held: Option<&String>| -> Result<()> {
        match want {
            Some(w) if Some(w) != held => Err(not_kept(format!(
                "the server accepted the change to {field} of `{id}` but holds {:?}, not `{w}`",
                held
            ))),
            _ => Ok(()),
        }
    };
    kept(
        "the display name",
        &update.display_name,
        Some(&after.display_name),
    )?;
    kept("the e-mail address", &update.email, after.email.as_ref())?;
    if let Some(want) = update.active {
        if after.active != want {
            return Err(not_kept(format!(
                "the server accepted the {action} of `{id}` but the account is still {}",
                if after.active { "active" } else { "inactive" }
            )));
        }
    }

    match action {
        "activate" => out.say(format!("activated {}", label(&after))),
        "deactivate" => out.say(format!("deactivated {}", label(&after))),
        _ => {
            for c in &changes {
                let field = c["field"].as_str().unwrap_or_default().replace('_', " ");
                let show = |v: &Value| {
                    v.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.to_string())
                };
                out.say(format!(
                    "{}: {field} {} → {}",
                    u.id,
                    show(&c["from"]),
                    show(&c["to"])
                ));
            }
        }
    }
    out.emit(
        "user-update",
        &doc(&after, true, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}

// ---- remove ----------------------------------------------------------------

fn remove(g: &GlobalArgs, args: &OneUserArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let u = resolve(client, &args.user)?;
    refuse_yourself(client, &u.id)?;
    let call = plan::remove_user(client.deployment(), &u.id);
    let doc = |done: bool, requests: &[Call]| json!({ "dry_run": args.dry_run, "done": done, "user": user_doc(&u), "requests": requests });
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit("user-delete", &doc(false, std::slice::from_ref(&call)));
        return Ok(ExitCode::Success);
    }
    let question = format!("remove user {}?", label(&u));
    if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
        out.say("cancelled — nothing was changed");
        out.emit("user-delete", &doc(false, &[]));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.remove_user(&u.id)).map_err(directory_hint)?;
    if crate::api::block_on(client.user(&u.id))?.is_some() {
        return Err(not_kept(format!(
            "the server accepted the removal of `{}` but the user is still there",
            u.id
        )));
    }
    out.say(format!("removed user {}", label(&u)));
    out.emit("user-delete", &doc(true, std::slice::from_ref(&call)));
    Ok(ExitCode::Success)
}
