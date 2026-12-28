//! `jired permission-schemes` and `jired permission-scheme` — schemes as
//! objects.
//!
//! `permission-scheme.toml` edits the grants of the scheme a project already
//! has. These are about the schemes themselves: list them, show any one, make
//! one empty or as a copy, rename it, give it to a project, delete it. Like
//! `jired filter` they go straight to the server, `-n/--dry-run` prints the
//! calls, and every write reads the scheme back.
//!
//! The project is jired's global `--project`, resolved as every command
//! resolves it: `assign` declares no flag of its own, which would collide.

use crate::api::filter::Call;
use crate::api::permissions as plan;
use crate::api::{JiraApi, PermissionScheme, SchemeSummary};
use crate::cli::cmd::prompt::confirm;
use crate::cli::cmd::session::{connect, connect_instance, say_calls};
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{ArgGroup, Args, Subcommand};
use serde_json::{json, Value};

#[derive(Args, Debug, Clone, Default)]
pub struct PermissionSchemesArgs {}

#[derive(Subcommand, Debug, Clone)]
pub enum PermissionSchemeCmd {
    /// A scheme and its grants; the project's own without an argument
    Show(ShowArgs),
    /// Make a scheme, empty or as a copy of another
    Create(CreateArgs),
    /// Rename a scheme, or change its description; its grants are left alone
    Edit(EditArgs),
    /// Give the project (or --project) this scheme: who may do what changes at once
    Assign(OneSchemeArgs),
    /// Delete a scheme no project uses
    Delete(OneSchemeArgs),
}

#[derive(Args, Debug, Clone)]
pub struct OneSchemeArgs {
    /// The scheme: a name, or its id
    #[arg(value_name = "SCHEME")]
    pub scheme: String,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct CreateArgs {
    /// What the scheme is called
    #[arg(value_name = "NAME")]
    pub name: String,

    /// What the scheme is for
    #[arg(long, value_name = "TEXT")]
    pub description: Option<String>,

    /// Start from this scheme's grants: a name, or its id
    #[arg(long, value_name = "SCHEME")]
    pub copy_of: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("change").required(true).multiple(true).args(["name", "description"])))]
pub struct EditArgs {
    /// The scheme: a name, or its id
    #[arg(value_name = "SCHEME")]
    pub scheme: String,

    /// Rename it
    #[arg(long, value_name = "TEXT")]
    pub name: Option<String>,

    /// What the scheme is for; `--description ''` clears it
    #[arg(long, value_name = "TEXT")]
    pub description: Option<String>,

    /// Show the API call without sending it
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    /// The scheme: a name, or its id
    #[arg(value_name = "SCHEME")]
    pub scheme: Option<String>,
}

impl PermissionSchemeCmd {
    /// Whether stdout is the answer rather than an account of a change.
    pub fn prints_its_answer(&self) -> bool {
        matches!(self, PermissionSchemeCmd::Show(_))
    }
}

pub fn run(g: &GlobalArgs, cmd: &PermissionSchemeCmd, out: Out) -> Result<ExitCode> {
    match cmd {
        PermissionSchemeCmd::Show(args) => show(g, args, out),
        PermissionSchemeCmd::Create(args) => create(g, args, out),
        PermissionSchemeCmd::Edit(args) => edit(g, args, out),
        PermissionSchemeCmd::Assign(args) => assign(g, args, out),
        PermissionSchemeCmd::Delete(args) => delete(g, args, out),
    }
}

pub(crate) fn scheme_doc(s: &SchemeSummary) -> Value {
    json!({ "id": s.id, "name": s.name, "description": s.description })
}

fn summary_of(s: &PermissionScheme) -> SchemeSummary {
    SchemeSummary {
        id: s.id.clone(),
        name: s.name.clone(),
        description: s.description.clone(),
    }
}

/// The scheme a SCHEME argument names: digits are tried as an id first, then
/// as a name; a name is matched whole, ignoring case.
fn resolve(schemes: &[SchemeSummary], arg: &str) -> Result<SchemeSummary> {
    let arg = arg.trim();
    let by_id = arg
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| schemes.iter().find(|s| s.id == arg))
        .flatten();
    if let Some(s) = by_id.or_else(|| schemes.iter().find(|s| s.name.eq_ignore_ascii_case(arg))) {
        return Ok(s.clone());
    }
    let near: Vec<&str> = schemes
        .iter()
        .filter(|s| s.name.to_lowercase().contains(&arg.to_lowercase()))
        .map(|s| s.name.as_str())
        .take(5)
        .collect();
    let err = JiredError::usage(format!("no permission scheme `{arg}`"))
        .with_detail("scheme", arg.to_string());
    Err(if near.is_empty() {
        err.with_hint("jired permission-schemes lists them")
    } else {
        err.with_hint(format!("did you mean: {}", near.join(", ")))
    })
}

fn all(client: &dyn JiraApi) -> Result<Vec<SchemeSummary>> {
    crate::api::block_on(client.permission_schemes())
}

/// Every grant as the file spells it, sorted: `(permission, holder)`.
pub(crate) fn grant_pairs(s: &PermissionScheme) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = s
        .grants
        .iter()
        .map(|g| (g.permission.clone(), g.holder.spelling()))
        .collect();
    pairs.sort();
    pairs.dedup();
    pairs
}

// ---- permission-schemes ----------------------------------------------------

pub fn run_list(g: &GlobalArgs, _args: &PermissionSchemesArgs, out: Out) -> Result<ExitCode> {
    let mut s = connect_instance(g, out)?;
    let client = s.client.as_ref();
    let schemes = all(client)?;
    let project = s.ctx.resolver.resolve_quiet("workspace.project")?;
    // The mark is a courtesy: an account that may not read the project's
    // scheme still gets the list.
    let current = project
        .as_deref()
        .and_then(|p| crate::api::block_on(client.permission_scheme(p)).ok())
        .map(|sch| sch.id);
    let width = schemes.iter().map(|s| s.id.len()).max().unwrap_or(0);
    for sch in &schemes {
        let mark = if current.as_deref() == Some(sch.id.as_str()) {
            "*"
        } else {
            " "
        };
        let mut line = format!("{mark} {:>width$}  {}", sch.id, sch.name);
        if let Some(d) = &sch.description {
            line.push_str("  ");
            line.push_str(&style::out(DIM, d));
        }
        out.say(line);
    }
    if let (Some(p), Some(_)) = (&project, &current) {
        out.say(style::out(DIM, format!("* used by {p}")));
    }
    out.emit(
        "permission-schemes",
        &json!({
            "schemes": schemes.iter().map(scheme_doc).collect::<Vec<_>>(),
            "project": project,
            "current": current,
        }),
    );
    Ok(ExitCode::Success)
}

// ---- show ------------------------------------------------------------------

fn show(g: &GlobalArgs, args: &ShowArgs, out: Out) -> Result<ExitCode> {
    let mut s = connect_instance(g, out)?;
    let client = s.client.as_ref();
    let scheme = match &args.scheme {
        Some(arg) => {
            let found = resolve(&all(client)?, arg)?;
            crate::api::block_on(client.permission_scheme_by_id(&found.id))?
        }
        None => {
            let project = s.ctx.resolver.require("workspace.project")?;
            crate::api::block_on(client.permission_scheme(&project))?
        }
    };
    out.say(format!("{} (id {})", scheme.name, scheme.id));
    if let Some(d) = &scheme.description {
        out.say(style::out(DIM, d));
    }
    let pairs = grant_pairs(&scheme);
    let width = pairs.iter().map(|(p, _)| p.len()).max().unwrap_or(0);
    for (permission, holder) in &pairs {
        out.say(format!("  {permission:<width$}  {holder}"));
    }
    out.emit(
        "permission-scheme",
        &json!({
            "scheme": scheme_doc(&summary_of(&scheme)),
            "grants": pairs
                .iter()
                .map(|(p, h)| json!({ "permission": p, "holder": h }))
                .collect::<Vec<_>>(),
        }),
    );
    Ok(ExitCode::Success)
}

/// A write the server answered and did not keep.
fn not_kept(what: String) -> JiredError {
    JiredError::unsupported_server(what)
        .with_hint("the server accepted the request and kept something else; check it in Jira")
}

/// One grant as the file spells it.
type Pair = (String, String);

/// The `(permission, holder)` pairs `b` lacks that `a` has, and the reverse —
/// both empty when the two schemes grant the same. Grant ids do not count: a
/// copy has new ones.
fn grants_differ(a: &PermissionScheme, b: &PermissionScheme) -> (Vec<Pair>, Vec<Pair>) {
    let (a, b) = (grant_pairs(a), grant_pairs(b));
    (
        a.iter().filter(|p| !b.contains(p)).cloned().collect(),
        b.iter().filter(|p| !a.contains(p)).cloned().collect(),
    )
}

fn named(pairs: &[Pair]) -> String {
    pairs
        .iter()
        .map(|(p, h)| format!("{p} {h}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A name another scheme has: two schemes of one name are a trap for every
/// command that names one.
fn refuse_taken(schemes: &[SchemeSummary], name: &str, except: Option<&str>) -> Result<()> {
    match schemes
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name) && Some(s.id.as_str()) != except)
    {
        Some(s) => Err(JiredError::usage(format!(
            "permission scheme \"{}\" already exists (id {})",
            s.name, s.id
        ))
        .with_detail("scheme", s.id.clone())),
        None => Ok(()),
    }
}

// ---- create ----------------------------------------------------------------

fn create(g: &GlobalArgs, args: &CreateArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let schemes = all(client)?;
    refuse_taken(&schemes, &args.name, None)?;
    let source = match &args.copy_of {
        Some(arg) => {
            let found = resolve(&schemes, arg)?;
            Some(crate::api::block_on(
                client.permission_scheme_by_id(&found.id),
            )?)
        }
        None => None,
    };
    let grants: Vec<Value> = source
        .as_ref()
        .and_then(|s| s.raw.get("permissions"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let description = args.description.as_deref();
    let call = plan::create_scheme(client.deployment(), &args.name, description, &grants);
    let doc = |scheme: Value, done: bool| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "scheme": scheme,
            "copied_grants": grants.len(),
            "requests": [&call],
        })
    };
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit("permission-scheme-create", &doc(Value::Null, false));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.create_permission_scheme(&args.name, description, &grants))?;
    let made = all(client)?
        .into_iter()
        .find(|s| s.name == args.name)
        .ok_or_else(|| {
            not_kept(format!(
                "the server accepted permission scheme \"{}\" but it is not there",
                args.name
            ))
        })?;
    if let Some(source) = &source {
        let copy = crate::api::block_on(client.permission_scheme_by_id(&made.id))?;
        let (missing, extra) = grants_differ(source, &copy);
        if !missing.is_empty() || !extra.is_empty() {
            return Err(not_kept(format!(
                "permission scheme \"{}\" (id {}) was made, but not as a copy of \"{}\": \
                 missing {}; extra {}",
                made.name,
                made.id,
                source.name,
                if missing.is_empty() {
                    "nothing".into()
                } else {
                    named(&missing)
                },
                if extra.is_empty() {
                    "nothing".into()
                } else {
                    named(&extra)
                },
            )));
        }
    }
    out.say(match &source {
        Some(src) => format!(
            "created permission scheme \"{}\" (id {}), a copy of \"{}\" with {} grant(s)",
            made.name,
            made.id,
            src.name,
            grants.len()
        ),
        None => format!(
            "created permission scheme \"{}\" (id {})",
            made.name, made.id
        ),
    });
    out.emit("permission-scheme-create", &doc(scheme_doc(&made), true));
    Ok(ExitCode::Success)
}

// ---- edit ------------------------------------------------------------------

fn edit(g: &GlobalArgs, args: &EditArgs, out: Out) -> Result<ExitCode> {
    let s = connect(g, out)?;
    let client = s.client.as_ref();
    let schemes = all(client)?;
    let found = resolve(&schemes, &args.scheme)?;
    let before = crate::api::block_on(client.permission_scheme_by_id(&found.id))?;

    let name = args.name.as_deref().filter(|n| *n != before.name);
    // A description is cleared by sending it empty, and read back as none.
    let wanted = args
        .description
        .as_deref()
        .map(|d| Some(d).filter(|d| !d.is_empty()));
    let description = wanted.filter(|d| *d != before.description.as_deref());
    if let Some(n) = name {
        refuse_taken(&schemes, n, Some(&before.id))?;
    }
    let mut changes = Vec::new();
    if let Some(n) = name {
        changes.push(json!({ "field": "name", "from": before.name, "to": n }));
    }
    if let Some(d) = description {
        changes.push(json!({ "field": "description", "from": before.description, "to": d }));
    }
    let doc = |scheme: &SchemeSummary, done: bool, requests: &[Call]| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "scheme": scheme_doc(scheme),
            "changes": changes,
            "requests": requests,
        })
    };
    if changes.is_empty() {
        out.say(format!(
            "nothing to change: \"{}\" already has those values",
            before.name
        ));
        out.emit("permission-scheme-update", &doc(&found, false, &[]));
        return Ok(ExitCode::Success);
    }
    let new_name = name.unwrap_or(&before.name);
    let new_description = description.unwrap_or(before.description.as_deref());
    let call = plan::update_scheme(client.deployment(), &before.id, new_name, new_description);
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "permission-scheme-update",
            &doc(&found, false, std::slice::from_ref(&call)),
        );
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.update_permission_scheme(&before.id, new_name, new_description))?;
    let after = crate::api::block_on(client.permission_scheme_by_id(&before.id))?;
    if after.name != new_name || after.description.as_deref() != new_description {
        return Err(not_kept(format!(
            "the server accepted the change to permission scheme {} but holds \"{}\" ({:?})",
            before.id, after.name, after.description
        )));
    }
    // The reason the body never carries grants: were one sent, every grant
    // the scheme had would be replaced. Checked, not assumed.
    let (lost, gained) = grants_differ(&before, &after);
    if !lost.is_empty() || !gained.is_empty() {
        return Err(JiredError::unsupported_server(format!(
            "permission scheme {} changed its grants when only its name was sent: lost {}; \
             gained {}",
            before.id,
            if lost.is_empty() {
                "nothing".into()
            } else {
                named(&lost)
            },
            if gained.is_empty() {
                "nothing".into()
            } else {
                named(&gained)
            },
        ))
        .with_hint("check the scheme in Jira at once: projects that use it are affected"));
    }
    for c in &changes {
        out.say(format!(
            "permission scheme {}: {} {} → {}",
            before.id,
            c["field"].as_str().unwrap_or_default(),
            c["from"].as_str().unwrap_or("(none)"),
            c["to"].as_str().unwrap_or("(none)"),
        ));
    }
    out.emit(
        "permission-scheme-update",
        &doc(&summary_of(&after), true, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}

// ---- assign ----------------------------------------------------------------

/// What became of `permission-scheme.toml` after an assignment.
const FILE_WRITTEN: &str = "written";
const FILE_LEFT: &str = "left";
const FILE_NONE: &str = "none";

fn assign(g: &GlobalArgs, args: &OneSchemeArgs, out: Out) -> Result<ExitCode> {
    let mut s = connect(g, out)?;
    let client = s.client.as_ref();
    let project = s.ctx.resolver.require("workspace.project")?;
    // The workspace's own project is what its config file says, whatever
    // `--project` or the environment point this one command at.
    let own = s
        .ctx
        .local_config()?
        .get("workspace.project")
        .is_some_and(|p| p.eq_ignore_ascii_case(&project));
    let target = resolve(&all(client)?, &args.scheme)?;
    let from = crate::api::block_on(client.permission_scheme(&project))
        .ok()
        .map(|sch| summary_of(&sch));
    let doc = |done: bool, file: &str, requests: &[Call]| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "project": project,
            "from": from.as_ref().map(scheme_doc),
            "to": scheme_doc(&target),
            "file": file,
            "requests": requests,
        })
    };
    if from.as_ref().is_some_and(|f| f.id == target.id) {
        out.say(format!("{project} already uses \"{}\"", target.name));
        out.emit("permission-scheme-assign", &doc(false, FILE_NONE, &[]));
        return Ok(ExitCode::Success);
    }
    let engine = crate::sync::Engine::open(&mut s.ctx)?;
    let sync = own && crate::sync::permissions::enabled(&mut s.ctx)?;
    // The file is rewritten for the new scheme below; an edit in it for the
    // old one would be lost, so it has to go out, or be let go, first.
    if sync && crate::sync::permissions::local(&mut s.ctx, &engine)?.is_some() {
        return Err(JiredError::conflict(format!(
            "{} has edits for the scheme being replaced: push them, or discard them with \
             `jired pull --strategy theirs`, first",
            crate::doc::permissions::FILE_NAME
        )));
    }
    let call = plan::assign_scheme(client.deployment(), &project, &target.id);
    let left_or_none = if own { FILE_LEFT } else { FILE_NONE };
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "permission-scheme-assign",
            &doc(false, left_or_none, std::slice::from_ref(&call)),
        );
        return Ok(ExitCode::Success);
    }
    let question = format!(
        "use permission scheme \"{}\" (id {}) for {project}{}? Who may do what in {project} \
         changes at once.",
        target.name,
        target.id,
        from.as_ref()
            .map(|f| format!(" instead of \"{}\"", f.name))
            .unwrap_or_default()
    );
    if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
        out.say("cancelled — nothing was changed");
        out.emit("permission-scheme-assign", &doc(false, left_or_none, &[]));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.assign_permission_scheme(&project, &target.id))?;
    let after = crate::api::block_on(client.permission_scheme(&project))?;
    if after.id != target.id {
        return Err(not_kept(format!(
            "the server accepted giving {project} the scheme {} but it uses {} (\"{}\")",
            target.id, after.id, after.name
        )));
    }
    out.say(format!(
        "{project} now uses permission scheme \"{}\" (id {})",
        target.name, target.id
    ));

    // The scheme just read back is the new remote and the new base: the file
    // is written from it as a pull would write a new one, with no request more
    // than the catalog that names its permissions.
    let mut file = left_or_none;
    if sync {
        match crate::api::block_on(client.permission_catalog()) {
            Ok(catalog) => {
                for side in [
                    crate::store::state::SchemeSide::Remote,
                    crate::store::state::SchemeSide::Base,
                ] {
                    engine
                        .state
                        .set_permission_scheme(&project, side, Some(&after.raw))?;
                }
                let (doc, notes) = crate::sync::permissions::to_doc(&after, &catalog, &project);
                let path = engine
                    .projector
                    .root()
                    .join(crate::doc::permissions::FILE_NAME);
                crate::workspace::write_atomic(&path, doc.render(&notes))
                    .map_err(|e| crate::error::io_error("write", &path, e))?;
                file = FILE_WRITTEN;
            }
            Err(e) => out.warn(format!(
                "cannot list the permissions ({}): run `jired pull` to write the new scheme's file",
                e.message
            )),
        }
    }
    out.emit(
        "permission-scheme-assign",
        &doc(true, file, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}

// ---- delete ----------------------------------------------------------------

fn delete(g: &GlobalArgs, args: &OneSchemeArgs, out: Out) -> Result<ExitCode> {
    let mut s = connect(g, out)?;
    let client = s.client.as_ref();
    let target = resolve(&all(client)?, &args.scheme)?;
    // Other projects' use of a scheme cannot be told from here — no route
    // lists it — and the server refuses that delete in its own words. This
    // workspace's own project can be told, and is.
    if let Some(project) = s.ctx.resolver.resolve_quiet("workspace.project")? {
        if crate::api::block_on(client.permission_scheme(&project))
            .is_ok_and(|sch| sch.id == target.id)
        {
            return Err(JiredError::usage(format!(
                "{project} uses this scheme: assign another first"
            ))
            .with_detail("scheme", target.id.clone())
            .with_hint("jired permission-scheme assign SCHEME"));
        }
    }
    let call = plan::delete_scheme(client.deployment(), &target.id);
    let doc = |done: bool, requests: &[Call]| {
        json!({
            "dry_run": args.dry_run,
            "done": done,
            "scheme": scheme_doc(&target),
            "requests": requests,
        })
    };
    if args.dry_run {
        say_calls(std::slice::from_ref(&call), out)?;
        out.emit(
            "permission-scheme-delete",
            &doc(false, std::slice::from_ref(&call)),
        );
        return Ok(ExitCode::Success);
    }
    let question = format!(
        "delete permission scheme \"{}\" (id {})?",
        target.name, target.id
    );
    if !confirm(&question, s.ctx.yes, s.ctx.resolver.interactive())? {
        out.say("cancelled — nothing was changed");
        out.emit("permission-scheme-delete", &doc(false, &[]));
        return Ok(ExitCode::Success);
    }
    crate::api::block_on(client.delete_permission_scheme(&target.id))?;
    if all(client)?.iter().any(|x| x.id == target.id) {
        return Err(not_kept(format!(
            "the server accepted the deletion of permission scheme {} but it is still there",
            target.id
        )));
    }
    out.say(format!(
        "deleted permission scheme \"{}\" (id {})",
        target.name, target.id
    ));
    out.emit(
        "permission-scheme-delete",
        &doc(true, std::slice::from_ref(&call)),
    );
    Ok(ExitCode::Success)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<SchemeSummary> {
        [
            ("0", "Default Permission Scheme"),
            ("10000", "Default software scheme"),
            ("10400", "Support"),
            ("10500", "2024"),
        ]
        .iter()
        .map(|(id, name)| SchemeSummary {
            id: id.to_string(),
            name: name.to_string(),
            description: None,
        })
        .collect()
    }

    #[test]
    fn a_scheme_is_named_by_name_in_any_case_or_by_id() {
        assert_eq!(resolve(&list(), "support").unwrap().id, "10400");
        assert_eq!(
            resolve(&list(), "10000").unwrap().name,
            "Default software scheme"
        );
        assert_eq!(resolve(&list(), "0").unwrap().id, "0");
    }

    #[test]
    fn digits_that_are_no_id_are_tried_as_a_name() {
        assert_eq!(resolve(&list(), "2024").unwrap().id, "10500");
    }

    #[test]
    fn no_match_hints_at_names_that_contain_the_text_or_at_the_list() {
        let err = resolve(&list(), "supp").unwrap_err();
        assert_eq!(err.exit_code(), ExitCode::Usage);
        assert!(err.hint.as_deref().unwrap().contains("Support"), "{err:?}");
        let err = resolve(&list(), "nothing").unwrap_err();
        assert!(
            err.hint
                .as_deref()
                .unwrap()
                .contains("jired permission-schemes"),
            "{err:?}"
        );
    }

    fn scheme(grants: &[(&str, &str, &str)]) -> PermissionScheme {
        let v = json!({
            "id": 1, "name": "S",
            "permissions": grants.iter().map(|(id, p, g)| json!({
                "id": id, "permission": p,
                "holder": {"type": "group", "parameter": g, "group": {"name": g}}
            })).collect::<Vec<_>>()
        });
        crate::api::permissions::scheme_from_json(&v).unwrap()
    }

    #[test]
    fn schemes_whose_grant_ids_differ_grant_the_same() {
        let a = scheme(&[("1", "BROWSE_PROJECTS", "qa")]);
        let b = scheme(&[("99", "BROWSE_PROJECTS", "qa")]);
        assert_eq!(grants_differ(&a, &b), (vec![], vec![]));
    }

    #[test]
    fn a_missing_grant_is_named_and_a_wiped_scheme_names_them_all() {
        let a = scheme(&[("1", "BROWSE_PROJECTS", "qa"), ("2", "CREATE_ISSUES", "qa")]);
        let b = scheme(&[("3", "BROWSE_PROJECTS", "qa")]);
        let (missing, extra) = grants_differ(&a, &b);
        assert_eq!(
            missing,
            [("CREATE_ISSUES".to_string(), "group:qa".to_string())]
        );
        assert!(extra.is_empty());
        let wiped = scheme(&[]);
        assert_eq!(grants_differ(&a, &wiped).0.len(), 2);
    }
}
