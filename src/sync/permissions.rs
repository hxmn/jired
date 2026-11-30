//! The project's permission scheme as `permission-scheme.toml`.
//!
//! A scheme is a set of grants — a permission and who holds it — and that is
//! how it is synced: as a set. Fetch keeps the server's copy as a snapshot,
//! pull merges what the server gained and lost into the file, and push sends
//! what the file gained and lost as grants and revokes. Two sides adding or
//! removing grants never contradict each other, so unlike an issue's fields
//! the scheme has no conflicts to record.
//!
//! The snapshots live in `state.db`'s key/value table rather than a table of
//! their own: there is one scheme per workspace, it is read whole, and the
//! raw payload is what is worth keeping.

use crate::api::permissions::scheme_from_json;
use crate::api::{JiraApi, PermissionDef, PermissionScheme};
use crate::context::Context;
use crate::doc::permissions::{Notes, SchemeDoc, FILE_NAME};
use crate::error::Result;
use crate::store::state::SchemeSide;
use crate::sync::pull::Strategy;
use crate::sync::Engine;
use serde::Serialize;
use std::collections::BTreeSet;

/// One grant, as the file spells it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GrantChange {
    pub permission: String,
    pub holder: String,
}

/// What one side grants that the other does not, both ways.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delta {
    pub added: Vec<GrantChange>,
    pub removed: Vec<GrantChange>,
}

impl Delta {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }

    pub fn len(&self) -> usize {
        self.added.len() + self.removed.len()
    }
}

fn changes(pairs: BTreeSet<(String, String)>) -> Vec<GrantChange> {
    pairs
        .into_iter()
        .map(|(permission, holder)| GrantChange { permission, holder })
        .collect()
}

/// The scheme as the file spells it, and the comments that go with it.
///
/// Every project permission the instance defines gets an entry, held by nobody
/// or not: a permission missing from the file is one nobody could see to
/// grant. A grant on a permission the catalog does not list — one from an app,
/// or a catalog that could not be read — is listed all the same.
pub fn to_doc(
    scheme: &PermissionScheme,
    catalog: &[PermissionDef],
    project: &str,
) -> (SchemeDoc, Notes) {
    let mut doc = SchemeDoc {
        id: Some(scheme.id.clone()),
        name: Some(scheme.name.clone()).filter(|n| !n.is_empty()),
        description: scheme.description.clone(),
        permissions: Default::default(),
    };
    let mut notes = Notes {
        project: project.to_string(),
        ..Default::default()
    };
    for def in catalog.iter().filter(|d| d.project) {
        doc.permissions.entry(def.key.clone()).or_default();
    }
    for grant in &scheme.grants {
        let holder = grant.holder.spelling();
        if let Some(label) = &grant.holder.label {
            notes.holder_labels.insert(holder.clone(), label.clone());
        }
        doc.permissions
            .entry(grant.permission.clone())
            .or_default()
            .insert(holder);
    }
    for def in catalog {
        if doc.permissions.contains_key(&def.key) {
            notes
                .permission_names
                .insert(def.key.clone(), def.name.clone());
        }
    }
    (doc, notes)
}

/// What `to` grants that `from` does not, and the reverse.
pub fn diff(from: &SchemeDoc, to: &SchemeDoc) -> Delta {
    let (from, to) = (from.grants(), to.grants());
    Delta {
        added: changes(to.difference(&from).cloned().collect()),
        removed: changes(from.difference(&to).cloned().collect()),
    }
}

/// The working file with what the server did since `base` applied to it.
///
/// `(working − (base − remote)) ∪ (remote − base)`: a grant the server revoked
/// leaves the file, one it added joins it, and the file's own additions and
/// removals stand. A grant both sides added, or both removed, comes out once.
pub fn merge(base: &SchemeDoc, remote: &SchemeDoc, working: &SchemeDoc) -> SchemeDoc {
    let (b, r) = (base.grants(), remote.grants());
    let revoked: BTreeSet<_> = b.difference(&r).cloned().collect();
    let granted: BTreeSet<_> = r.difference(&b).cloned().collect();
    let mut merged = SchemeDoc {
        id: remote.id.clone(),
        name: remote.name.clone(),
        description: remote.description.clone(),
        permissions: remote
            .permissions
            .keys()
            .map(|k| (k.clone(), BTreeSet::new()))
            .collect(),
    };
    for (key, holder) in working.grants().difference(&revoked).chain(granted.iter()) {
        merged
            .permissions
            .entry(key.clone())
            .or_default()
            .insert(holder.clone());
    }
    merged
}

/// What became of the scheme in a fetch.
#[derive(Debug, Clone, Serialize)]
pub struct SchemeFetch {
    /// `refreshed`, `unchanged`, or `unavailable` when the server would not
    /// say — which is what most accounts are told.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SchemeRef {
    pub id: String,
    pub name: String,
}

/// What became of the scheme file in a pull.
#[derive(Debug, Clone, Serialize)]
pub struct SchemePull {
    pub file: String,
    pub scheme: SchemeRef,
    /// `created`, `updated`, `unchanged`, or `unsynced` when the file was left
    /// alone because jired cannot tell its edits from the server's.
    pub outcome: &'static str,
    /// What the server granted since the last sync.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<GrantChange>,
    /// What the server revoked since the last sync.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<GrantChange>,
    /// Grants the file adds or removes that are still waiting for a push.
    pub local_edits: usize,
}

/// `permissions.sync`, on unless a workspace turned it off.
pub fn enabled(ctx: &mut Context) -> Result<bool> {
    Ok(ctx.resolver.get_bool("permissions.sync")?.unwrap_or(true))
}

/// Refresh the remote snapshot and the permission catalog.
///
/// A scheme the account may not read is not a failed fetch: reading one takes
/// project or Jira administration, and most people pulling a project have
/// neither. It is reported, and nothing else changes.
pub fn refresh(engine: &Engine, client: &dyn JiraApi, project: &str) -> Result<SchemeFetch> {
    let scheme = match crate::api::block_on(client.permission_scheme(project)) {
        Ok(scheme) => scheme,
        Err(e) => {
            tracing::debug!("cannot read the permission scheme: {}", e.message);
            return Ok(SchemeFetch {
                status: "unavailable",
                reason: Some(e.message.clone()),
            });
        }
    };
    // The catalog only names permissions; a stale one still names them.
    match crate::api::block_on(client.permission_catalog()) {
        Ok(defs) if !defs.is_empty() => engine.state.save_permission_catalog(&defs)?,
        Ok(_) => {}
        Err(e) => tracing::debug!("cannot list the permissions: {}", e.message),
    }
    let before = engine
        .state
        .permission_scheme(project, SchemeSide::Remote)?;
    engine
        .state
        .set_permission_scheme(project, SchemeSide::Remote, Some(&scheme.raw))?;
    Ok(SchemeFetch {
        status: if before.as_ref() == Some(&scheme.raw) {
            "unchanged"
        } else {
            "refreshed"
        },
        reason: None,
    })
}

/// A stored snapshot, read the way the server's answer is.
fn stored(engine: &Engine, project: &str, side: SchemeSide) -> Result<Option<PermissionScheme>> {
    Ok(engine
        .state
        .permission_scheme(project, side)?
        .as_ref()
        .and_then(scheme_from_json))
}

/// Merge the remote snapshot into `permission-scheme.toml`.
///
/// `None` when there is no scheme to speak of: the sync is off, the workspace
/// names no project, or no fetch has ever read the scheme. A problem with the
/// file itself never fails the pull — the issues are what a pull is for — so
/// it is said in `warnings` and the file is left as it was.
pub fn pull(
    ctx: &mut Context,
    engine: &Engine,
    strategy: Strategy,
    dry_run: bool,
    fetched: Option<&SchemeFetch>,
    warnings: &mut Vec<String>,
) -> Result<Option<SchemePull>> {
    if !enabled(ctx)? {
        return Ok(None);
    }
    let Some(project) = ctx.resolver.get_quiet("workspace.project")? else {
        return Ok(None);
    };
    let path = engine.projector.root().join(FILE_NAME);
    if let Some(SchemeFetch {
        status: "unavailable",
        reason,
    }) = fetched
    {
        if path.exists() {
            warnings.push(format!(
                "cannot read the permission scheme: {} — {FILE_NAME} was left as it was",
                reason.as_deref().unwrap_or("the server refused")
            ));
        }
        return Ok(None);
    }
    let Some(remote) = stored(engine, &project, SchemeSide::Remote)? else {
        return Ok(None);
    };
    let catalog = engine.state.permission_catalog()?;
    let (remote_doc, notes) = to_doc(&remote, &catalog, &project);
    // A base of another scheme says nothing about this one's edits: the
    // project was given a different scheme since the last pull.
    let base_doc = stored(engine, &project, SchemeSide::Base)?
        .filter(|b| b.id == remote.id)
        .map(|b| to_doc(&b, &catalog, &project).0);

    let theirs = strategy == Strategy::Theirs;
    let mut result = SchemePull {
        file: FILE_NAME.to_string(),
        scheme: SchemeRef {
            id: remote.id.clone(),
            name: remote.name.clone(),
        },
        outcome: "unchanged",
        added: Vec::new(),
        removed: Vec::new(),
        local_edits: 0,
    };
    // What the pull writes, if anything, and whether base moves to remote.
    let mut write: Option<SchemeDoc> = None;
    let mut settle = true;

    let text = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(crate::error::io_error("read", &path, e)),
    };
    match text.map(|t| SchemeDoc::parse(&t)) {
        None => {
            result.outcome = "created";
            write = Some(remote_doc.clone());
        }
        Some(Err(_)) if theirs => {
            result.outcome = "updated";
            write = Some(remote_doc.clone());
        }
        Some(Err(e)) => {
            warnings.push(format!(
                "{} — fix it, or delete it and pull again",
                e.message
            ));
            result.outcome = "unsynced";
            settle = false;
        }
        Some(Ok(working)) => match &base_doc {
            Some(base) => {
                let server = diff(base, &remote_doc);
                let moved = !server.is_empty()
                    || base.name != remote_doc.name
                    || base.description != remote_doc.description;
                let local = diff(base, &working);
                if theirs && (moved || !local.is_empty()) {
                    result.outcome = "updated";
                    write = Some(remote_doc.clone());
                } else if moved {
                    let merged = merge(base, &remote_doc, &working);
                    result.local_edits = diff(&remote_doc, &merged).len();
                    result.outcome = "updated";
                    write = Some(merged);
                } else {
                    result.local_edits = local.len();
                }
                if moved {
                    result.added = server.added;
                    result.removed = server.removed;
                }
            }
            None if working.grants() == remote_doc.grants() => {}
            None => match strategy {
                Strategy::Theirs => {
                    result.outcome = "updated";
                    write = Some(remote_doc.clone());
                }
                // Nothing to merge against: the file stands, and the server's
                // copy becomes the base it differs from, as an issue file's
                // does after a rebuilt `state.db`.
                Strategy::Ours | Strategy::Merge => {
                    result.local_edits = diff(&remote_doc, &working).len();
                }
                Strategy::Abort => {
                    warnings.push(format!(
                        "{FILE_NAME} differs from the server and jired has no synced copy to \
                         tell your edits from the server's: delete the file and pull to take \
                         the server's, or `jired pull --strategy ours` to keep it as an edit"
                    ));
                    result.outcome = "unsynced";
                    settle = false;
                }
            },
        },
    }

    if dry_run {
        return Ok(Some(result));
    }
    if let Some(doc) = write {
        crate::workspace::write_atomic(&path, doc.render(&notes))
            .map_err(|e| crate::error::io_error("write", &path, e))?;
    }
    if settle {
        engine
            .state
            .set_permission_scheme(&project, SchemeSide::Base, Some(&remote.raw))?;
    }
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{PermissionGrant, PermissionHolder};

    fn doc(grants: &[(&str, &str)], keys: &[&str]) -> SchemeDoc {
        let mut d = SchemeDoc {
            id: Some("1".into()),
            ..Default::default()
        };
        for k in keys {
            d.permissions.entry(k.to_string()).or_default();
        }
        for (k, h) in grants {
            d.permissions
                .entry(k.to_string())
                .or_default()
                .insert(h.to_string());
        }
        d
    }

    fn change(p: &str, h: &str) -> GrantChange {
        GrantChange {
            permission: p.into(),
            holder: h.into(),
        }
    }

    #[test]
    fn a_diff_is_what_each_side_has_that_the_other_does_not() {
        let from = doc(&[("A", "reporter"), ("B", "group:qa")], &[]);
        let to = doc(&[("A", "reporter"), ("C", "anyone")], &["B"]);
        let d = diff(&from, &to);
        assert_eq!(d.added, [change("C", "anyone")]);
        assert_eq!(d.removed, [change("B", "group:qa")]);
        assert_eq!(d.len(), 2);
        assert!(diff(&to, &to).is_empty());
    }

    #[test]
    fn the_merge_keeps_both_sides_changes() {
        let base = doc(
            &[("A", "reporter"), ("A", "group:qa"), ("B", "assignee")],
            &[],
        );
        // The server dropped A/group:qa and gained B/anyone.
        let remote = doc(
            &[("A", "reporter"), ("B", "assignee"), ("B", "anyone")],
            &["C"],
        );
        // The file dropped A/reporter and gained C/projectLead.
        let working = doc(
            &[("A", "group:qa"), ("B", "assignee"), ("C", "projectLead")],
            &[],
        );
        let merged = merge(&base, &remote, &working);
        assert_eq!(
            merged.grants(),
            doc(
                &[("B", "assignee"), ("B", "anyone"), ("C", "projectLead")],
                &[]
            )
            .grants()
        );
        // The server's keys stand, held by nobody or not.
        assert!(merged.permissions.contains_key("A"));
        assert!(merged.permissions["A"].is_empty());
    }

    #[test]
    fn a_change_both_sides_made_comes_out_once() {
        let base = doc(&[("A", "reporter")], &[]);
        let both = doc(&[("A", "anyone")], &[]);
        assert_eq!(merge(&base, &both, &both).grants(), both.grants());
        // Untouched on both sides: nothing moves.
        assert_eq!(merge(&base, &base, &base).grants(), base.grants());
        // Only the file moved: the file stands.
        let working = doc(&[("A", "reporter"), ("B", "group:qa")], &[]);
        assert_eq!(merge(&base, &base, &working).grants(), working.grants());
        // Only the server moved: the server's comes in.
        assert_eq!(merge(&base, &both, &base).grants(), both.grants());
    }

    #[test]
    fn the_file_lists_every_project_permission_and_only_those() {
        let scheme = PermissionScheme {
            id: "10000".into(),
            name: "S".into(),
            description: None,
            grants: vec![PermissionGrant {
                id: "1".into(),
                permission: "FROM_AN_APP".into(),
                holder: PermissionHolder {
                    kind: "user".into(),
                    parameter: Some("JIRAUSER1".into()),
                    name: Some("jane".into()),
                    label: Some("Jane D".into()),
                },
            }],
            raw: serde_json::Value::Null,
        };
        let def = |key: &str, project: bool| PermissionDef {
            key: key.into(),
            name: key.to_lowercase(),
            description: None,
            project,
        };
        let (doc, notes) = to_doc(
            &scheme,
            &[def("BROWSE_PROJECTS", true), def("ADMINISTER", false)],
            "DC",
        );
        assert_eq!(
            doc.permissions.keys().collect::<Vec<_>>(),
            ["BROWSE_PROJECTS", "FROM_AN_APP"]
        );
        assert!(doc.permissions["BROWSE_PROJECTS"].is_empty());
        assert_eq!(notes.holder_labels["user:jane"], "Jane D");
        assert_eq!(notes.permission_names["BROWSE_PROJECTS"], "browse_projects");
        assert!(!notes.permission_names.contains_key("ADMINISTER"));
    }
}
