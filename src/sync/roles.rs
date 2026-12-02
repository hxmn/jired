//! Who holds each project role, as `admin/roles.toml`.
//!
//! M9's permission scheme a second time, for a simpler object. The file is a
//! set of memberships — a role and a member — synced as a set: fetch keeps the
//! server's copy as a snapshot, pull merges what the server gained and lost
//! into the file, and push sends what the file gained and lost as members
//! added and removed. Two sides adding or removing members never contradict
//! each other, so there are no conflicts to record.
//!
//! Off unless `admin.sync` names `roles`: reading the members takes one
//! request per role, and an instance can define ninety.

use crate::api::roles::role_members_from_json;
use crate::api::{JiraApi, RoleMembers};
use crate::context::Context;
use crate::doc::holders::split_holder;
use crate::doc::roles::{Notes, RolesDoc, FILE_NAME};
use crate::error::Result;
use crate::store::state::SchemeSide;
use crate::sync::permissions::{Problems, SchemeFetch};
use crate::sync::pull::Strategy;
use crate::sync::{holders, Engine};
use futures::StreamExt;
use serde::Serialize;
use serde_json::Value;

/// One membership, as the file spells it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct MemberChange {
    pub role: String,
    pub member: String,
}

/// What `to` has that `from` lacks, and the reverse.
pub(crate) fn diff(from: &RolesDoc, to: &RolesDoc) -> (Vec<MemberChange>, Vec<MemberChange>) {
    let (added, removed) = holders::diff(&from.roles, &to.roles);
    let changes = |pairs: Vec<holders::Pair>| {
        pairs
            .into_iter()
            .map(|(role, member)| MemberChange { role, member })
            .collect()
    };
    (changes(added), changes(removed))
}

/// The working file with what the server did since `base` applied to it.
pub(crate) fn merge(base: &RolesDoc, remote: &RolesDoc, working: &RolesDoc) -> RolesDoc {
    RolesDoc {
        roles: holders::merge(&base.roles, &remote.roles, &working.roles),
    }
}

/// The roles as the file spells them, and the comments that go with them.
/// Every role is listed, held or not: a role missing from the file is one
/// nobody could see to give someone.
pub fn to_doc(roles: &[RoleMembers], project: &str) -> (RolesDoc, Notes) {
    let mut doc = RolesDoc::default();
    let mut notes = Notes {
        project: project.to_string(),
        ..Default::default()
    };
    for r in roles {
        let members = doc.roles.entry(r.role.name.clone()).or_default();
        for m in &r.members {
            if let Some(label) = &m.label {
                notes.member_labels.insert(m.spelling(), label.clone());
            }
            members.insert(m.spelling());
        }
    }
    (doc, notes)
}

/// What became of the role file in a pull.
#[derive(Debug, Clone, Serialize)]
pub struct RolesPull {
    pub file: String,
    /// `created`, `updated`, `unchanged`, or `unsynced` when the file was left
    /// alone because jired cannot tell its edits from the server's.
    pub outcome: &'static str,
    /// What the server added since the last sync.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<MemberChange>,
    /// What the server took away since the last sync.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<MemberChange>,
    /// Memberships the file adds or removes that are still waiting for a push.
    pub local_edits: usize,
}

/// `admin.sync` names `roles`; off by default.
pub fn enabled(ctx: &mut Context) -> Result<bool> {
    Ok(ctx
        .resolver
        .get_list("admin.sync")?
        .iter()
        .any(|f| f.eq_ignore_ascii_case("roles")))
}

/// Every role of the project with its members, read a few roles at a time.
pub(crate) fn read_all(client: &dyn JiraApi, project: &str) -> Result<Vec<RoleMembers>> {
    let listed = crate::api::block_on(client.project_roles(project))?;
    let reads = listed
        .iter()
        .map(|r| async move { client.role_members(project, &r.id).await });
    let mut roles = crate::api::block_on(
        futures::stream::iter(reads)
            .buffer_unordered(crate::api::CONCURRENCY)
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .collect::<Result<Vec<_>>>()?;
    roles.sort_by(|a, b| a.role.name.cmp(&b.role.name));
    Ok(roles)
}

/// The array a snapshot keeps: each role's payload as the server sent it.
pub(crate) fn snapshot(roles: &[RoleMembers]) -> Value {
    Value::Array(roles.iter().map(|r| r.raw.clone()).collect())
}

/// Refresh the remote snapshot. A project whose roles the account may not
/// read is not a failed fetch: it is reported, and nothing else changes.
pub fn refresh(engine: &Engine, client: &dyn JiraApi, project: &str) -> Result<SchemeFetch> {
    let roles = match read_all(client, project) {
        Ok(roles) => roles,
        Err(e) => {
            tracing::debug!("cannot read the project roles: {}", e.message);
            return Ok(SchemeFetch {
                status: "unavailable",
                reason: Some(e.message.clone()),
            });
        }
    };
    let raw = snapshot(&roles);
    let before = engine.state.project_roles(project, SchemeSide::Remote)?;
    engine
        .state
        .set_project_roles(project, SchemeSide::Remote, Some(&raw))?;
    Ok(SchemeFetch {
        status: if before.as_ref() == Some(&raw) {
            "unchanged"
        } else {
            "refreshed"
        },
        reason: None,
    })
}

/// A stored snapshot, read the way the server's answers are.
pub(crate) fn stored(
    engine: &Engine,
    project: &str,
    side: SchemeSide,
) -> Result<Option<Vec<RoleMembers>>> {
    Ok(engine
        .state
        .project_roles(project, side)?
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(role_members_from_json).collect()))
}

/// Merge the remote snapshot into `admin/roles.toml`.
///
/// `None` when there are no roles to speak of: the sync is off, the workspace
/// names no project, or no fetch has read them. A problem with the file never
/// fails the pull — the issues are what a pull is for — so it is said in
/// `warnings` and the file is left as it was.
pub fn pull(
    ctx: &mut Context,
    engine: &Engine,
    strategy: Strategy,
    dry_run: bool,
    fetched: Option<&SchemeFetch>,
    warnings: &mut Vec<String>,
) -> Result<Option<RolesPull>> {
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
                "cannot read the project roles: {} — {FILE_NAME} was left as it was",
                reason.as_deref().unwrap_or("the server refused")
            ));
        }
        return Ok(None);
    }
    let Some(remote_raw) = engine.state.project_roles(&project, SchemeSide::Remote)? else {
        return Ok(None);
    };
    let Some(remote) = stored(engine, &project, SchemeSide::Remote)? else {
        return Ok(None);
    };
    let (remote_doc, notes) = to_doc(&remote, &project);
    // Usable whenever there is one: unlike a scheme, the roles have no
    // identity that could have changed under the file.
    let base_doc = stored(engine, &project, SchemeSide::Base)?.map(|b| to_doc(&b, &project).0);

    let theirs = strategy == Strategy::Theirs;
    let mut result = RolesPull {
        file: FILE_NAME.to_string(),
        outcome: "unchanged",
        added: Vec::new(),
        removed: Vec::new(),
        local_edits: 0,
    };
    let mut write: Option<RolesDoc> = None;
    let mut settle = true;

    let text = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(crate::error::io_error("read", &path, e)),
    };
    match text.map(|t| RolesDoc::parse(&t)) {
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
                let (server_added, server_removed) = diff(base, &remote_doc);
                // A role added or removed on the server moves the file even
                // when no member did: its key appears or goes.
                let moved = !server_added.is_empty()
                    || !server_removed.is_empty()
                    || base.roles.keys().ne(remote_doc.roles.keys());
                let (local_added, local_removed) = diff(base, &working);
                let local = local_added.len() + local_removed.len();
                if theirs && (moved || local > 0) {
                    result.outcome = "updated";
                    write = Some(remote_doc.clone());
                } else if moved {
                    let merged = merge(base, &remote_doc, &working);
                    let (a, r) = diff(&remote_doc, &merged);
                    result.local_edits = a.len() + r.len();
                    result.outcome = "updated";
                    write = Some(merged);
                } else {
                    result.local_edits = local;
                }
                if moved {
                    result.added = server_added;
                    result.removed = server_removed;
                }
            }
            None if working.memberships() == remote_doc.memberships() => {}
            None => match strategy {
                Strategy::Theirs => {
                    result.outcome = "updated";
                    write = Some(remote_doc.clone());
                }
                // Nothing to merge against: the file stands, and the server's
                // copy becomes the base it differs from.
                Strategy::Ours | Strategy::Merge => {
                    let (a, r) = diff(&remote_doc, &working);
                    result.local_edits = a.len() + r.len();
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
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| crate::error::io_error("create", dir, e))?;
        }
        crate::workspace::write_atomic(&path, doc.render(&notes))
            .map_err(|e| crate::error::io_error("write", &path, e))?;
    }
    if settle {
        engine
            .state
            .set_project_roles(&project, SchemeSide::Base, Some(&remote_raw))?;
    }
    Ok(Some(result))
}

/// The checks that need nothing but the file and the synced copy: what
/// `status` reports and what `push` refuses on before it asks the server
/// anything.
pub fn validate(working: &RolesDoc, base: &RolesDoc) -> Problems {
    let mut p = Problems::default();
    for (role, members) in &working.roles {
        if !base.roles.contains_key(role) {
            p.errors.push(format!(
                "`{role}` is not a role this project has: jired does not create roles from \
                 the file — `jired role create {role}` makes one, and a pull then lists it"
            ));
            continue;
        }
        for member in members {
            match split_holder(member) {
                ("user" | "group", Some(name)) if !name.trim().is_empty() => {}
                ("user" | "group", _) => p.errors.push(format!(
                    "`{role}`: `{member}` names nobody — write `{}:NAME`",
                    split_holder(member).0
                )),
                (other, _) => p.errors.push(format!(
                    "`{role}`: `{other}` is not a kind of member — a role is held by \
                     `user:NAME` or `group:NAME`"
                )),
            }
        }
    }
    for (role, members) in &base.roles {
        match working.roles.get(role) {
            // Read as "take every member away", a deleted line would be the
            // largest change the file can make, from the smallest edit.
            None if !members.is_empty() => p.errors.push(format!(
                "`{role}` is missing from the file: write `{} = []` to leave it to nobody",
                crate::doc::holders::bare_or_quoted(role)
            )),
            Some(now) if now.is_empty() && !members.is_empty() => p
                .warnings
                .push(format!("`{role}` would be held by nobody in this project")),
            _ => {}
        }
    }
    p
}

/// The role file's state, for `status`.
#[derive(Debug, Clone, Serialize)]
pub struct RolesStatus {
    pub file: String,
    /// `dirty`: edits to push. `unsynced`: no synced copy to tell edits by.
    /// `invalid`: the file cannot be read or cannot be pushed as it is.
    pub state: &'static str,
    pub added: Vec<MemberChange>,
    pub removed: Vec<MemberChange>,
    pub problems: Vec<String>,
}

/// The role file's local edits, or `None` when there are none to speak of.
pub fn local(ctx: &mut Context, engine: &Engine) -> Result<Option<RolesStatus>> {
    if !enabled(ctx)? {
        return Ok(None);
    }
    let Some(project) = ctx.resolver.get_quiet("workspace.project")? else {
        return Ok(None);
    };
    let path = engine.projector.root().join(FILE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(crate::error::io_error("read", &path, e)),
    };
    let status = |state, (added, removed), problems| RolesStatus {
        file: FILE_NAME.to_string(),
        state,
        added,
        removed,
        problems,
    };
    let working = match RolesDoc::parse(&text) {
        Ok(doc) => doc,
        Err(e) => {
            return Ok(Some(status(
                "invalid",
                (Vec::new(), Vec::new()),
                vec![e.message.clone()],
            )))
        }
    };
    let Some(base) = stored(engine, &project, SchemeSide::Base)? else {
        let remote = stored(engine, &project, SchemeSide::Remote)?;
        if remote.is_some_and(|r| to_doc(&r, &project).0.memberships() == working.memberships()) {
            return Ok(None);
        }
        return Ok(Some(status(
            "unsynced",
            (Vec::new(), Vec::new()),
            vec!["no synced copy to compare against — run `jired pull`".to_string()],
        )));
    };
    let base = to_doc(&base, &project).0;
    let delta = diff(&base, &working);
    let errors = validate(&working, &base).errors;
    if delta.0.is_empty() && delta.1.is_empty() && errors.is_empty() {
        return Ok(None);
    }
    let state = if errors.is_empty() {
        "dirty"
    } else {
        "invalid"
    };
    Ok(Some(status(state, delta, errors)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{ProjectRole, RoleMember, RoleMemberKind};

    fn role(name: &str, members: Vec<RoleMember>) -> RoleMembers {
        RoleMembers {
            role: ProjectRole {
                id: "1".into(),
                name: name.into(),
                description: None,
            },
            members,
            raw: Value::Null,
        }
    }

    fn doc(roles: &[(&str, &[&str])]) -> RolesDoc {
        RolesDoc {
            roles: roles
                .iter()
                .map(|(r, ms)| (r.to_string(), ms.iter().map(|m| m.to_string()).collect()))
                .collect(),
        }
    }

    fn base() -> RolesDoc {
        doc(&[
            ("Developers", &["group:dc-ops", "user:jane"]),
            ("Users", &[]),
        ])
    }

    fn only_problem(working: RolesDoc) -> Problems {
        validate(&working, &base())
    }

    #[test]
    fn the_synced_roles_have_no_problems() {
        assert_eq!(validate(&base(), &base()), Problems::default());
    }

    #[test]
    fn a_role_the_project_does_not_have_is_an_error_naming_role_create() {
        let p = only_problem(doc(&[
            ("Developers", &["group:dc-ops", "user:jane"]),
            ("Users", &[]),
            ("QA", &["user:jane"]),
        ]));
        assert_eq!(p.errors.len(), 1, "{p:?}");
        assert!(p.errors[0].contains("jired role create QA"), "{p:?}");
    }

    #[test]
    fn a_deleted_role_line_is_an_error_not_remove_everyone() {
        let p = only_problem(doc(&[("Users", &[])]));
        assert_eq!(p.errors.len(), 1, "{p:?}");
        assert!(p.errors[0].contains("`Developers = []`"), "{p:?}");
        // An empty role may go: it says nothing either way.
        assert!(
            only_problem(doc(&[("Developers", &["group:dc-ops", "user:jane"])]))
                .errors
                .is_empty()
        );
    }

    #[test]
    fn a_member_of_another_kind_or_without_a_name_is_an_error() {
        let p = only_problem(doc(&[
            (
                "Developers",
                &["group:dc-ops", "user:jane", "projectRole:Users"],
            ),
            ("Users", &["user:"]),
        ]));
        assert_eq!(p.errors.len(), 2, "{p:?}");
        assert!(
            p.errors
                .iter()
                .any(|e| e.contains("`projectRole` is not a kind")),
            "{p:?}"
        );
        assert!(p.errors.iter().any(|e| e.contains("names nobody")), "{p:?}");
    }

    #[test]
    fn emptying_a_role_is_a_warning() {
        let p = only_problem(doc(&[("Developers", &[]), ("Users", &[])]));
        assert!(p.errors.is_empty(), "{p:?}");
        assert_eq!(p.warnings.len(), 1, "{p:?}");
    }

    #[test]
    fn every_role_is_listed_and_a_users_name_is_noted() {
        let jane = RoleMember {
            kind: RoleMemberKind::User,
            name: "jane".into(),
            group_id: None,
            label: Some("Jane D".into()),
        };
        let (doc, notes) = to_doc(
            &[role("Developers", vec![jane]), role("Users", vec![])],
            "DC",
        );
        assert_eq!(doc.roles["Developers"].len(), 1);
        assert!(doc.roles["Users"].is_empty(), "an empty role is listed");
        assert_eq!(notes.member_labels["user:jane"], "Jane D");
        assert_eq!(notes.project, "DC");
    }
}
