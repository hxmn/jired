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

use crate::api::{JiraApi, PermissionScheme, SchemeSummary};
use crate::cli::cmd::session::connect;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

#[derive(Args, Debug, Clone, Default)]
pub struct PermissionSchemesArgs {}

#[derive(Subcommand, Debug, Clone)]
pub enum PermissionSchemeCmd {
    /// A scheme and its grants; the project's own without an argument
    Show(ShowArgs),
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
    let mut s = connect(g, out)?;
    let client = s.client.as_ref();
    let schemes = all(client)?;
    let project = s.ctx.resolver.get_quiet("workspace.project")?;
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
    let mut s = connect(g, out)?;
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
}
