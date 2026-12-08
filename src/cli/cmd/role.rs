//! `jired roles` and `jired role` — the instance's project roles.
//!
//! A role is instance-wide: *Administrators*, *Developers*. Who holds it is per
//! project, and that is a file — `admin/roles.toml` — pulled and pushed with
//! the project. These commands are about the roles themselves, and like
//! `jired filter` they go straight to the server: `-n/--dry-run` prints the
//! calls, and every write reads the roles back afterwards.
//!
//! ROLE is a role's name, matched whole and ignoring case, or its numeric id.

use crate::api::filter::Call;
use crate::api::roles as plan;
use crate::api::{JiraApi, ProjectRole};
use crate::cli::cmd::prompt::confirm;
use crate::cli::cmd::session::{connect, connect_instance, say_calls};
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{ArgGroup, Args, Subcommand};
use serde_json::{json, Value};

#[derive(Args, Debug, Clone, Default)]
pub struct RolesArgs {}

#[derive(Subcommand, Debug, Clone)]
pub enum RoleCmd {
    /// Make a project role
    Create(CreateArgs),
    /// Rename a role, or change its description
    Edit(EditArgs),
    /// Delete a role, optionally handing its place to another
    Delete(DeleteArgs),
}

#[derive(Args, Debug, Clone)]
pub struct CreateArgs {
    /// What the role is called
    #[arg(value_name = "NAME")]
    pub name: String,

    /// What the role is for
    #[arg(long, value_name = "TEXT")]
    pub description: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("change").required(true).multiple(true).args(["name", "description"])))]
pub struct EditArgs {
    /// The role: a name, or its id
    #[arg(value_name = "ROLE")]
    pub role: String,

    /// Rename it
    #[arg(long, value_name = "TEXT")]
    pub name: Option<String>,

    /// What the role is for
    #[arg(long, value_name = "TEXT")]
    pub description: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct DeleteArgs {
    /// The role: a name, or its id
    #[arg(value_name = "ROLE")]
    pub role: String,

    /// The role that takes this one's place in permission schemes and
    /// elsewhere
    #[arg(long, value_name = "ROLE")]
    pub swap: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

pub fn run(g: &GlobalArgs, cmd: &RoleCmd, out: Out) -> Result<ExitCode> {
    match cmd {
        RoleCmd::Create(args) => create(g, args, out),
        RoleCmd::Edit(args) => edit(g, args, out),
        RoleCmd::Delete(args) => delete(g, args, out),
    }
}

fn role_doc(r: &ProjectRole) -> Value {
    json!({ "id": r.id, "name": r.name, "description": r.description })
}

/// The role a ROLE argument names: by id when it is one, else by name.
fn resolve(roles: &[ProjectRole], arg: &str) -> Result<ProjectRole> {
    let arg = arg.trim();
    roles
        .iter()
        .find(|r| r.id == arg)
        .or_else(|| roles.iter().find(|r| r.name.eq_ignore_ascii_case(arg)))
        .cloned()
        .ok_or_else(|| {
            JiredError::usage(format!("no role `{arg}`"))
                .with_detail("role", arg.to_string())
                .with_hint("jired roles lists them")
        })
}

fn all(client: &dyn JiraApi) -> Result<Vec<ProjectRole>> {
    crate::api::block_on(client.roles())
}

/// A write the server answered and did not keep.
fn not_kept(what: String) -> JiredError {
    JiredError::unsupported_server(what)
        .with_hint("the server accepted the request and kept something else; check it in Jira")
}

// ---- roles -----------------------------------------------------------------

pub fn run_list(g: &GlobalArgs, _args: &RolesArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let roles = all(s.client.as_ref())?;
    let width = roles.iter().map(|r| r.id.len()).max().unwrap_or(0);
    for r in &roles {
        let mut line = format!("{:>width$}  {}", r.id, r.name);
        if let Some(d) = &r.description {
            line.push_str("  ");
            line.push_str(&style::out(DIM, d));
        }
        out.say(line);
    }
    out.emit(
        "roles",
        &json!({ "roles": roles.iter().map(role_doc).collect::<Vec<_>>() }),
    );
    Ok(ExitCode::Success)
}

// ---- create ----------------------------------------------------------------

fn create(g: &GlobalArgs, args: &CreateArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let roles = all(client)?;
    if let Some(r) = roles
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case(&args.name))
    {
        return Err(
            JiredError::usage(format!("role `{}` already exists (id {})", r.name, r.id))
                .with_detail("role", r.id.clone()),
        );
    }
    let description = args.description.as_deref();
    let call = plan::create_role(client.deployment(), &args.name, description);
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "role-create",
            &json!({ "dry_run": true, "done": false, "role": Value::Null, "requests": [call] }),
        );
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.create_role(&args.name, description))?;
    let made = all(client)?
        .into_iter()
        .find(|r| r.name == args.name)
        .ok_or_else(|| {
            not_kept(format!(
                "the server accepted role `{}` but it is not there",
                args.name
            ))
        })?;
    out.say(format!("created role {} (id {})", made.name, made.id));
    out.emit(
        "role-create",
        &json!({ "dry_run": false, "done": true, "role": role_doc(&made), "requests": [call] }),
    );
    Ok(ExitCode::Success)
}

// ---- edit ------------------------------------------------------------------

fn edit(g: &GlobalArgs, args: &EditArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let roles = all(client)?;
    let r = resolve(&roles, &args.role)?;

    let name = args.name.as_deref().filter(|n| *n != r.name);
    let description = args
        .description
        .as_deref()
        .filter(|d| Some(*d) != r.description.as_deref());
    if let Some(n) = name {
        if let Some(other) = roles
            .iter()
            .find(|o| o.id != r.id && o.name.eq_ignore_ascii_case(n))
        {
            return Err(JiredError::usage(format!(
                "role `{}` already exists (id {})",
                other.name, other.id
            )));
        }
    }
    let mut changes = Vec::new();
    if let Some(n) = name {
        changes.push(json!({ "field": "name", "from": r.name, "to": n }));
    }
    if let Some(d) = description {
        changes.push(json!({ "field": "description", "from": r.description, "to": d }));
    }
    let doc = |role: &ProjectRole, dry_run: bool, done: bool, requests: &[Call]| {
        json!({
            "dry_run": dry_run,
            "done": done,
            "role": role_doc(role),
            "changes": changes,
            "requests": requests,
        })
    };
    if changes.is_empty() {
        out.say(format!(
            "nothing to change: role {} already has those values",
            r.name
        ));
        out.emit("role-update", &doc(&r, args.dry_run, false, &[]));
        return Ok(ExitCode::Success);
    }
    let call = plan::update_role(client.deployment(), &r.id, name, description);
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "role-update",
            &doc(&r, true, false, std::slice::from_ref(&call)),
        );
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.update_role(&r.id, name, description))?;
    let after = all(client)?
        .into_iter()
        .find(|x| x.id == r.id)
        .ok_or_else(|| not_kept(format!("role {} is not there after the change", r.id)))?;
    if name.is_some_and(|n| after.name != n)
        || description.is_some_and(|d| after.description.as_deref() != Some(d))
    {
        return Err(not_kept(format!(
            "the server accepted the change to role {} but holds `{}` ({:?})",
            r.id, after.name, after.description
        )));
    }
    for c in &changes {
        out.say(format!(
            "role {}: {} {} → {}",
            r.id,
            c["field"].as_str().unwrap_or_default(),
            c["from"].as_str().unwrap_or("(none)"),
            c["to"].as_str().unwrap_or_default()
        ));
    }
    out.emit(
        "role-update",
        &doc(&after, false, true, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}

// ---- delete ----------------------------------------------------------------

fn delete(g: &GlobalArgs, args: &DeleteArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let roles = all(client)?;
    let r = resolve(&roles, &args.role)?;
    let swap = args
        .swap
        .as_deref()
        .map(|a| resolve(&roles, a))
        .transpose()?;
    if swap.as_ref().is_some_and(|w| w.id == r.id) {
        return Err(JiredError::usage(
            "--swap names the role being deleted: name another",
        ));
    }
    let call = plan::delete_role(
        client.deployment(),
        &r.id,
        swap.as_ref().map(|w| w.id.as_str()),
    );
    let doc = |dry_run: bool, done: bool, requests: &[Call]| json!({ "dry_run": dry_run, "done": done, "role": role_doc(&r), "requests": requests });
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "role-delete",
            &doc(true, false, std::slice::from_ref(&call)),
        );
        return Ok(ExitCode::Success);
    }
    let question = format!(
        "delete role {} (id {}){}?",
        r.name,
        r.id,
        swap.as_ref()
            .map(|w| format!(", handing its place to {}", w.name))
            .unwrap_or_default()
    );
    if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
        out.say("cancelled — nothing was changed");
        out.emit("role-delete", &doc(false, false, &[]));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.delete_role(&r.id, swap.as_ref().map(|w| w.id.as_str())))?;
    if all(client)?.iter().any(|x| x.id == r.id) {
        return Err(not_kept(format!(
            "the server accepted the deletion of role {} but it is still there",
            r.id
        )));
    }
    out.say(format!("deleted role {} (id {})", r.name, r.id));
    out.emit(
        "role-delete",
        &doc(false, true, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}
