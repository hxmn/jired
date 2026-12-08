//! `jired issue-types`, `statuses`, `priorities`, `resolutions`, `link-types`
//! — what the instance lets the built-in fields hold.
//!
//! The values `type:`, `priority:` and `resolution:` take, what `transition
//! --to` and `link` name: none of them is a jired setting, all of them are the
//! instance's, and the only places to find them were `GET issuetype` with a
//! token read out of the keychain, or the distinct values of `state.db` —
//! which shows what synced issues already use and nothing they do not. Like
//! `jired roles`, these always ask the server.

use crate::api::{IssueLinkType, IssueType, Priority, Resolution, Status};
use crate::cli::cmd::session::connect_instance;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, Result};
use crate::json::Out;
use crate::style::{self, DIM};
use clap::Args;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Args, Debug, Clone, Default)]
pub struct IssueTypesArgs {
    /// Only the types whose name or id contains this
    #[arg(value_name = "TEXT")]
    pub text: Option<String>,

    /// Only sub-task types
    #[arg(long, conflicts_with = "standard")]
    pub subtask: bool,

    /// Only the types that are not sub-tasks
    #[arg(long)]
    pub standard: bool,

    /// Only the types this project can create
    // Not `project`: that id is the global `--project`, which this would
    // replace, as on `boards`.
    #[arg(long = "for-project", id = "for_project", value_name = "KEY")]
    pub project: Option<String>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct StatusesArgs {
    /// Only the statuses whose name or id contains this
    #[arg(value_name = "TEXT")]
    pub text: Option<String>,

    /// Only the statuses this project's workflows use, by issue type
    #[arg(long = "for-project", id = "for_project", value_name = "KEY")]
    pub project: Option<String>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct PrioritiesArgs {}

#[derive(Args, Debug, Clone, Default)]
pub struct ResolutionsArgs {}

#[derive(Args, Debug, Clone, Default)]
pub struct LinkTypesArgs {
    /// Only the link types whose name, id or either direction contains this
    #[arg(value_name = "TEXT")]
    pub text: Option<String>,
}

/// Whether any of `fields` contains `text`, ignoring case; no text matches
/// everything.
fn matches(text: Option<&str>, fields: &[&str]) -> bool {
    let Some(text) = text else {
        return true;
    };
    let text = text.to_lowercase();
    fields.iter().any(|f| f.to_lowercase().contains(&text))
}

/// The width of the id column: ids are numbers, right-aligned so they line up.
fn id_width<'a>(ids: impl Iterator<Item = &'a str>) -> usize {
    ids.map(str::len).max().unwrap_or(0)
}

/// What an empty listing says: that nothing matched, or that there is
/// nothing at all.
fn none_found(out: Out, what: &str, text: Option<&str>, project: Option<&str>) {
    let place = project.map(|p| format!(" in {p}")).unwrap_or_default();
    out.say(match text {
        Some(t) => format!("no {what}{place} matches `{t}`"),
        None => format!("no {what}{place}"),
    });
}

// ---- issue-types -----------------------------------------------------------

fn issue_type_doc(t: &IssueType) -> serde_json::Value {
    json!({
        "id": t.id,
        "name": t.name,
        "subtask": t.subtask,
        "hierarchy_level": t.hierarchy_level,
        "scope_project": t.scope_project,
        "description": t.description,
    })
}

pub fn run_issue_types(g: &GlobalArgs, args: &IssueTypesArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let all = crate::api::block_on(s.client.issue_types(args.project.as_deref()))?;
    let text = args.text.as_deref();
    let shown: Vec<&IssueType> = all
        .iter()
        .filter(|t| !(args.subtask && !t.subtask) && !(args.standard && t.subtask))
        .filter(|t| matches(text, &[&t.name, &t.id]))
        .collect();

    if shown.is_empty() {
        none_found(out, "issue type", text, args.project.as_deref());
    }
    let w = id_width(shown.iter().map(|t| t.id.as_str()));
    let nw = shown.iter().map(|t| t.name.len()).max().unwrap_or(0);
    // A column only when something is in it: a filter for one kind leaves
    // the other's mark blank on every row.
    let kw = if shown.iter().any(|t| t.subtask) {
        10
    } else {
        0
    };
    for t in &shown {
        let kind = if t.subtask { "  sub-task" } else { "" };
        let mut line = format!("{:>w$}  {:<nw$}{kind:<kw$}", t.id, t.name);
        if let Some(p) = &t.scope_project {
            line.push_str(&style::out(DIM, format!("  project {p}")));
        }
        if let Some(d) = &t.description {
            line.push_str("  ");
            line.push_str(&style::out(DIM, d));
        }
        out.say(line.trim_end());
    }
    out.emit(
        "issue-types",
        &json!({
            "query": args.text,
            "project": args.project,
            "issue_types": shown.iter().map(|t| issue_type_doc(t)).collect::<Vec<_>>(),
        }),
    );
    Ok(ExitCode::Success)
}

// ---- statuses --------------------------------------------------------------

fn status_doc(s: &Status) -> serde_json::Value {
    json!({ "id": s.id, "name": s.name, "category": s.category })
}

pub fn run_statuses(g: &GlobalArgs, args: &StatusesArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let listing = crate::api::block_on(s.client.statuses(args.project.as_deref()))?;
    let text = args.text.as_deref();
    let shown: Vec<&Status> = listing
        .statuses
        .iter()
        .filter(|st| matches(text, &[&st.name, &st.id]))
        .collect();
    // The map says which types use the statuses listed: one narrowed by TEXT
    // keeps only those, and a type left with none of them is left out.
    let by_type: Option<BTreeMap<String, Vec<String>>> = listing.by_issue_type.map(|map| {
        map.into_iter()
            .map(|(t, ids)| {
                let ids: Vec<String> = ids
                    .into_iter()
                    .filter(|id| shown.iter().any(|st| &st.id == id))
                    .collect();
                (t, ids)
            })
            .filter(|(_, ids)| !ids.is_empty())
            .collect()
    });

    if shown.is_empty() {
        none_found(out, "status", text, args.project.as_deref());
    }
    let w = id_width(shown.iter().map(|st| st.id.as_str()));
    let nw = shown.iter().map(|st| st.name.len()).max().unwrap_or(0);
    for st in &shown {
        let category = st.category.as_deref().unwrap_or("");
        // Padded before painting: escape codes count towards a format width.
        let name = style::status(&format!("{:<nw$}", st.name), category);
        out.say(format!("{:>w$}  {name}  {}", st.id, style::out(DIM, category)).trim_end());
    }
    if let Some(map) = &by_type {
        for (t, ids) in map {
            let names: Vec<&str> = ids
                .iter()
                .map(|id| {
                    shown
                        .iter()
                        .find(|st| &st.id == id)
                        .map_or(id.as_str(), |st| st.name.as_str())
                })
                .collect();
            out.say(style::out(DIM, format!("{t}: {}", names.join(", "))));
        }
    }
    out.emit(
        "statuses",
        &json!({
            "query": args.text,
            "project": args.project,
            "statuses": shown.iter().map(|st| status_doc(st)).collect::<Vec<_>>(),
            "by_issue_type": by_type,
        }),
    );
    Ok(ExitCode::Success)
}

// ---- priorities ------------------------------------------------------------

fn priority_doc(p: &Priority) -> serde_json::Value {
    json!({ "id": p.id, "name": p.name, "description": p.description })
}

pub fn run_priorities(g: &GlobalArgs, _args: &PrioritiesArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let all = crate::api::block_on(s.client.priorities())?;
    if all.is_empty() {
        none_found(out, "priority", None, None);
    }
    let w = id_width(all.iter().map(|p| p.id.as_str()));
    let nw = all.iter().map(|p| p.name.len()).max().unwrap_or(0);
    for p in &all {
        let description = p.description.as_deref().unwrap_or("");
        let line = format!(
            "{:>w$}  {:<nw$}  {}",
            p.id,
            p.name,
            style::out(DIM, description)
        );
        out.say(line.trim_end());
    }
    out.emit(
        "priorities",
        &json!({ "priorities": all.iter().map(priority_doc).collect::<Vec<_>>() }),
    );
    Ok(ExitCode::Success)
}

// ---- resolutions -----------------------------------------------------------

fn resolution_doc(r: &Resolution) -> serde_json::Value {
    json!({
        "id": r.id,
        "name": r.name,
        "description": r.description,
        "default": r.default,
    })
}

pub fn run_resolutions(g: &GlobalArgs, _args: &ResolutionsArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let all = crate::api::block_on(s.client.resolutions())?;
    if all.is_empty() {
        none_found(out, "resolution", None, None);
    }
    let w = id_width(all.iter().map(|r| r.id.as_str()));
    let nw = all.iter().map(|r| r.name.len()).max().unwrap_or(0);
    // Data Center never says which is the default, and an empty column on
    // every row says nothing either.
    let mw = if all.iter().any(|r| r.default == Some(true)) {
        9
    } else {
        0
    };
    for r in &all {
        let mark = if r.default == Some(true) {
            "  default"
        } else {
            ""
        };
        let description = r.description.as_deref().unwrap_or("");
        let line = format!(
            "{:>w$}  {:<nw$}{mark:<mw$}  {}",
            r.id,
            r.name,
            style::out(DIM, description)
        );
        out.say(line.trim_end());
    }
    out.emit(
        "resolutions",
        &json!({ "resolutions": all.iter().map(resolution_doc).collect::<Vec<_>>() }),
    );
    Ok(ExitCode::Success)
}

// ---- link-types ------------------------------------------------------------

fn link_type_doc(t: &IssueLinkType) -> serde_json::Value {
    json!({ "id": t.id, "name": t.name, "outward": t.outward, "inward": t.inward })
}

pub fn run_link_types(g: &GlobalArgs, args: &LinkTypesArgs, out: Out) -> Result<ExitCode> {
    let s = connect_instance(g, out)?;
    let mut all = crate::api::block_on(s.client.link_types())?;
    all.sort_by_key(|t| t.name.to_lowercase());
    let text = args.text.as_deref();
    let shown: Vec<&IssueLinkType> = all
        .iter()
        .filter(|t| matches(text, &[&t.name, &t.id, &t.outward, &t.inward]))
        .collect();

    if shown.is_empty() {
        none_found(out, "link type", text, None);
    }
    let w = id_width(shown.iter().map(|t| t.id.as_str()));
    let nw = shown.iter().map(|t| t.name.len()).max().unwrap_or(0);
    for t in &shown {
        // Both directions are what `jired link` and a `links:` line take;
        // outward first, as `jired link A blocks B` reads.
        out.say(format!(
            "{:>w$}  {:<nw$}  {} {}",
            t.id,
            t.name,
            t.outward,
            style::out(DIM, format!("/ {}", t.inward))
        ));
    }
    out.emit(
        "link-types",
        &json!({
            "query": args.text,
            "link_types": shown.iter().map(|t| link_type_doc(t)).collect::<Vec<_>>(),
        }),
    );
    Ok(ExitCode::Success)
}
