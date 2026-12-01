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
use crate::api::{GrantInput, JiraApi, PermissionDef, PermissionScheme};
use crate::context::Context;
use crate::doc::permissions::{split_holder, Notes, SchemeDoc, FILE_NAME};
use crate::error::{JiredError, Result};
use crate::store::state::SchemeSide;
use crate::sync::pull::Strategy;
use crate::sync::push::{IssueResult, OpOutcome, OpReport, PushOptions};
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

/// What is wrong with a scheme file, before anything is asked of the server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Problems {
    /// Reasons the file cannot be pushed as it stands.
    pub errors: Vec<String>,
    /// Things worth saying that stop nothing.
    pub warnings: Vec<String>,
}

/// Holder types that name something, and so need a `:` and what they name.
const NAMING: &[&str] = &[
    "group",
    "projectRole",
    "user",
    "userCustomField",
    "groupCustomField",
];
/// Holder types that name nothing.
const BARE: &[&str] = &["anyone", "reporter", "assignee", "projectLead"];
/// The permissions a project is unusable without: emptying one is allowed,
/// since an administrator may mean it, and said.
const LOCKOUT: &[&str] = &["ADMINISTER_PROJECTS", "BROWSE_PROJECTS"];

/// The checks that need nothing but the file, the synced copy and the cached
/// catalog: what `status` reports and what `push` refuses on before it asks
/// the server anything.
pub fn validate(working: &SchemeDoc, base: &SchemeDoc, catalog: &[PermissionDef]) -> Problems {
    let mut p = Problems::default();
    if let (Some(mine), Some(theirs)) = (&working.id, &base.id) {
        if mine != theirs {
            p.errors.push(format!(
                "`[scheme].id` is {mine}, but this workspace's scheme is {theirs}: \
                 the file is another scheme's"
            ));
        }
    }
    for (field, mine, theirs) in [
        ("name", &working.name, &base.name),
        ("description", &working.description, &base.description),
    ] {
        if mine.is_some() && mine != theirs {
            p.warnings.push(format!(
                "`[scheme].{field}` is read-only: the edit is not sent"
            ));
        }
    }
    let known_kinds: BTreeSet<&str> = base
        .permissions
        .values()
        .flatten()
        .map(|h| split_holder(h).0)
        .collect();
    for (key, holders) in &working.permissions {
        let known = catalog.iter().any(|d| &d.key == key) || base.permissions.contains_key(key);
        // An empty catalog is one that could not be read, not a server with
        // no permissions: unknown is not "no".
        if !known && !catalog.is_empty() {
            p.errors
                .push(format!("`{key}` is not a permission this Jira defines"));
        }
        for holder in holders {
            match split_holder(holder) {
                (kind, None | Some("")) if NAMING.contains(&kind) => p.errors.push(format!(
                    "`{key}`: `{kind}` needs to say which, as `{kind}:NAME`"
                )),
                (kind, Some(_)) if BARE.contains(&kind) => p.errors.push(format!(
                    "`{key}`: `{kind}` takes nothing after it, as `{kind}`"
                )),
                (kind, _)
                    if !NAMING.contains(&kind)
                        && !BARE.contains(&kind)
                        && kind != "applicationRole"
                        && !known_kinds.contains(kind) =>
                {
                    p.errors.push(format!(
                        "`{key}`: `{holder}` is not a holder jired knows — see the list at \
                         the top of the file"
                    ))
                }
                _ => {}
            }
        }
        let had = base.permissions.get(key);
        if holders.contains("anyone") && !had.is_some_and(|h| h.contains("anyone")) {
            p.warnings.push(format!(
                "`{key}` would be granted to anyone, people who are not logged in included"
            ));
        }
        if LOCKOUT.contains(&key.as_str())
            && holders.is_empty()
            && had.is_some_and(|h| !h.is_empty())
        {
            p.warnings.push(format!("nobody would hold `{key}`"));
        }
    }
    for (key, holders) in &base.permissions {
        if !holders.is_empty() && !working.permissions.contains_key(key) {
            p.errors.push(format!(
                "`{key}` is missing: a deleted line is not read as revoking it from \
                 everyone — write `{key} = []` for that"
            ));
        }
    }
    p
}

/// The scheme file's standing, for `status`.
#[derive(Debug, Clone, Serialize)]
pub struct SchemeStatus {
    pub file: String,
    /// `dirty`: edits to push. `unsynced`: no synced copy to tell edits by.
    /// `invalid`: the file cannot be read or cannot be pushed as it is.
    pub state: &'static str,
    pub added: Vec<GrantChange>,
    pub removed: Vec<GrantChange>,
    pub problems: Vec<String>,
}

/// The synced copy edits are read against: the base, as long as it is of
/// the scheme the server last said the project uses.
fn usable_base(engine: &Engine, project: &str) -> Result<Option<PermissionScheme>> {
    let remote = stored(engine, project, SchemeSide::Remote)?;
    Ok(stored(engine, project, SchemeSide::Base)?
        .filter(|b| remote.as_ref().is_none_or(|r| r.id == b.id)))
}

/// The scheme file's local edits, or `None` when there are none to speak of.
pub fn local(ctx: &mut Context, engine: &Engine) -> Result<Option<SchemeStatus>> {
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
    let status = |state, delta: Delta, problems| SchemeStatus {
        file: FILE_NAME.to_string(),
        state,
        added: delta.added,
        removed: delta.removed,
        problems,
    };
    let working = match SchemeDoc::parse(&text) {
        Ok(doc) => doc,
        Err(e) => {
            return Ok(Some(status(
                "invalid",
                Delta::default(),
                vec![e.message.clone()],
            )))
        }
    };
    let catalog = engine.state.permission_catalog()?;
    let Some(base) = usable_base(engine, &project)? else {
        let remote = stored(engine, &project, SchemeSide::Remote)?;
        if remote.is_some_and(|r| to_doc(&r, &catalog, &project).0.grants() == working.grants()) {
            return Ok(None);
        }
        return Ok(Some(status(
            "unsynced",
            Delta::default(),
            vec!["no synced copy to compare against — run `jired pull`".to_string()],
        )));
    };
    let base = to_doc(&base, &catalog, &project).0;
    let delta = diff(&base, &working);
    let errors = validate(&working, &base, &catalog).errors;
    if delta.is_empty() && errors.is_empty() {
        return Ok(None);
    }
    let state = if errors.is_empty() {
        "dirty"
    } else {
        "invalid"
    };
    Ok(Some(status(state, delta, errors)))
}

/// One planned call on the scheme.
struct SchemeOp {
    kind: &'static str,
    summary: String,
    call: crate::api::filter::Call,
    /// The pair the re-read has to show, or not show.
    pair: (String, String),
    /// The grant a revoke names, for checking it went.
    grant_id: Option<String>,
}

fn refused(err: JiredError) -> Result<Option<IssueResult>> {
    Ok(Some(IssueResult::failed(FILE_NAME, &err)))
}

/// Turn the file's spelling of a holder into what a grant is sent with.
///
/// `Err` is a problem with the file: a role the project lacks, a group or a
/// user the server has never heard of. A lookup that could not be made is
/// not one — unknown is not "no" — so the holder goes as written and the
/// server has the last word.
struct Resolver<'a> {
    client: &'a dyn JiraApi,
    engine: &'a Engine,
    project: &'a str,
    roles: Option<Result<Vec<crate::api::ProjectRole>>>,
    fields: Option<std::collections::BTreeMap<String, crate::api::FieldMeta>>,
}

impl Resolver<'_> {
    fn grant(
        &mut self,
        permission: &str,
        holder: &str,
        warnings: &mut Vec<String>,
    ) -> std::result::Result<GrantInput, String> {
        let (kind, parameter) = split_holder(holder);
        let mut input = GrantInput {
            permission: permission.to_string(),
            kind: kind.to_string(),
            parameter: parameter.map(str::to_string),
            value: None,
        };
        let name = parameter.unwrap_or_default();
        match kind {
            "projectRole" => {
                let roles = self.roles.get_or_insert_with(|| {
                    crate::api::block_on(self.client.project_roles(self.project))
                });
                let roles = match roles {
                    Ok(roles) => roles,
                    Err(e) => {
                        return Err(format!(
                            "`{permission}`: cannot list the project's roles to find `{name}`: {}",
                            e.message
                        ))
                    }
                };
                let role = roles
                    .iter()
                    .find(|r| r.name.eq_ignore_ascii_case(name))
                    .or_else(|| roles.iter().find(|r| r.id == name));
                match role {
                    Some(role) => input.parameter = Some(role.id.clone()),
                    None => {
                        let mut names: Vec<&str> = roles.iter().map(|r| r.name.as_str()).collect();
                        names.sort();
                        return Err(format!(
                            "`{permission}`: the project has no role `{name}` (it has: {})",
                            names.join(", ")
                        ));
                    }
                }
            }
            "group" => match crate::api::block_on(self.client.find_group(name)) {
                Ok(Some(group)) => {
                    input.parameter = Some(group.name);
                    // Cloud names a group by id too, and prefers it: a name can
                    // be changed under a grant, an id cannot.
                    if self.engine.account.deployment == crate::api::Deployment::Cloud {
                        input.value = group.id;
                    }
                }
                Ok(None) => {
                    return Err(format!("`{permission}`: there is no group named `{name}`"))
                }
                Err(e) => warnings.push(format!(
                    "{FILE_NAME}: cannot look up the group `{name}` ({}); it is sent as written",
                    e.message
                )),
            },
            "user" => match crate::api::block_on(self.client.find_user(name)) {
                // Data Center stores a user grant by key, which is not the
                // username anybody types.
                Ok(Some(user)) => input.parameter = Some(user.key.unwrap_or(user.id)),
                Ok(None) => return Err(format!("`{permission}`: there is no user `{name}`")),
                Err(e) => warnings.push(format!(
                    "{FILE_NAME}: cannot look up the user `{name}` ({}); it is sent as written",
                    e.message
                )),
            },
            "userCustomField" | "groupCustomField" => {
                if self.fields.is_none() {
                    self.fields = Some(self.engine.state.field_meta_by_id().unwrap_or_default());
                }
                let fields = self.fields.as_ref().expect("just filled");
                if !fields.is_empty() && !fields.contains_key(name) {
                    return Err(format!(
                        "`{permission}`: there is no field `{name}` — `jired fields --custom` lists them"
                    ));
                }
            }
            "anyone" | "reporter" | "assignee" | "projectLead" | "applicationRole" => {}
            other => warnings.push(format!(
                "{FILE_NAME}: `{other}` is not a holder type jired knows; it is sent as written"
            )),
        }
        Ok(input)
    }
}

/// Send what the scheme file adds and removes.
///
/// `None` when the file has nothing to send. Every refusal is a result rather
/// than an `Err`: a scheme that cannot be pushed is no reason to lose the
/// report of the issues that were.
pub fn push(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    args: &PushOptions,
    warnings: &mut Vec<String>,
) -> Result<Option<IssueResult>> {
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
    let working = match SchemeDoc::parse(&text) {
        Ok(doc) => doc,
        Err(e) => return refused(e),
    };
    let catalog = engine.state.permission_catalog()?;
    let Some(base) = usable_base(engine, &project)? else {
        // A file that is the server's scheme has nothing to send, synced copy
        // or not: the copy is what a rebuilt `state.db` lost.
        let remote = stored(engine, &project, SchemeSide::Remote)?;
        if remote.is_some_and(|r| to_doc(&r, &catalog, &project).0.grants() == working.grants()) {
            return Ok(None);
        }
        return refused(
            JiredError::conflict(format!("{FILE_NAME} has no synced copy to compare against"))
                .with_hint("run `jired pull` first"),
        );
    };
    let base_doc = to_doc(&base, &catalog, &project).0;
    let problems = validate(&working, &base_doc, &catalog);
    warnings.extend(
        problems
            .warnings
            .iter()
            .map(|w| format!("{FILE_NAME}: {w}")),
    );
    let delta = diff(&base_doc, &working);
    if delta.is_empty() {
        return Ok(None);
    }
    if !problems.errors.is_empty() {
        return refused(invalid(&problems.errors));
    }

    let live = match crate::api::block_on(client.permission_scheme(&project)) {
        Ok(live) => live,
        Err(e) => return refused(e),
    };
    if live.id != base.id {
        return refused(
            JiredError::conflict(format!(
                "{project} now uses the permission scheme `{}` ({}), not `{}` ({}) the file is of",
                live.name, live.id, base.name, base.id
            ))
            .with_hint("`jired pull` writes the new one"),
        );
    }
    let live_doc = to_doc(&live, &catalog, &project).0;
    if live_doc.grants() != base_doc.grants() && !args.force && !args.refresh_stale {
        return refused(
            JiredError::conflict("the permission scheme changed on the server since the last pull")
                .with_detail("file", FILE_NAME)
                .with_hint(
                    "`jired pull` merges it in — grants merge as a set and cannot conflict — \
                     or `jired push --force` sends your changes on top",
                ),
        );
    }

    // What the server knows now, for the permissions an addition names. The
    // cached list stands in when it cannot be read; with neither, nothing is
    // refused on its account.
    let live_catalog = match crate::api::block_on(client.permission_catalog()) {
        Ok(defs) if !defs.is_empty() => defs,
        _ => catalog.clone(),
    };
    let mut resolver = Resolver {
        client,
        engine,
        project: &project,
        roles: None,
        fields: None,
    };
    let deployment = engine.account.deployment;
    let live_grants = live_doc.grants();
    let mut errors = Vec::new();
    let mut ops: Vec<SchemeOp> = Vec::new();
    for change in &delta.added {
        if !live_catalog.is_empty() && !live_catalog.iter().any(|d| d.key == change.permission) {
            errors.push(format!(
                "`{}` is not a permission this Jira defines",
                change.permission
            ));
            continue;
        }
        let pair = (change.permission.clone(), change.holder.clone());
        if live_grants.contains(&pair) {
            continue;
        }
        match resolver.grant(&change.permission, &change.holder, warnings) {
            Ok(input) => ops.push(SchemeOp {
                kind: "grant_permission",
                summary: format!("{} to {}", change.permission, change.holder),
                call: crate::api::permissions::add_grant(deployment, &live.id, &input),
                pair,
                grant_id: None,
            }),
            Err(problem) => errors.push(problem),
        }
    }
    if !errors.is_empty() {
        return refused(invalid(&errors));
    }
    // Revokes after every grant, so that swapping one administrator for
    // another never leaves the project with none in between.
    for change in &delta.removed {
        for grant in live
            .grants
            .iter()
            .filter(|g| g.permission == change.permission && g.holder.spelling() == change.holder)
        {
            ops.push(SchemeOp {
                kind: "revoke_permission",
                summary: format!("{} from {}", change.permission, change.holder),
                call: crate::api::permissions::delete_grant(deployment, &live.id, &grant.id),
                pair: (change.permission.clone(), change.holder.clone()),
                grant_id: Some(grant.id.clone()),
            });
        }
    }

    let report = |op: &SchemeOp, status, error: Option<String>| OpReport {
        kind: op.kind,
        status,
        summary: Some(op.summary.clone()),
        request: Some(serde_json::json!({
            "method": op.call.method,
            "path": op.call.path,
            "body": op.call.body,
        })),
        error,
    };
    if args.dry_run {
        if ops.is_empty() {
            return Ok(None);
        }
        let planned = ops
            .iter()
            .map(|op| report(op, OpOutcome::Planned, None))
            .collect();
        return Ok(Some(IssueResult::ok(FILE_NAME, planned)));
    }

    let mut reports = Vec::with_capacity(ops.len());
    let mut first_error: Option<JiredError> = None;
    for op in &ops {
        if first_error.is_some() {
            reports.push(report(op, OpOutcome::Skipped, None));
            continue;
        }
        let sent = match op.kind {
            "grant_permission" => {
                let input = grant_input_of(&op.call);
                crate::api::block_on(client.add_permission_grant(&live.id, &input))
            }
            _ => crate::api::block_on(
                client
                    .delete_permission_grant(&live.id, op.grant_id.as_deref().unwrap_or_default()),
            ),
        };
        match sent {
            Ok(()) => reports.push(report(op, OpOutcome::Done, None)),
            Err(e) => {
                reports.push(report(op, OpOutcome::Failed, Some(e.message.clone())));
                first_error = Some(e);
            }
        }
    }

    // A 2xx is not taken on trust: what the scheme holds afterwards is.
    let after = match crate::api::block_on(client.permission_scheme(&project)) {
        Ok(after) => after,
        Err(e) => {
            let mut result = IssueResult::failed(
                FILE_NAME,
                &e.with_hint("the grants may have gone out; run `jired pull`"),
            );
            result.ops = reports;
            return Ok(Some(result));
        }
    };
    let (after_doc, notes) = to_doc(&after, &catalog, &project);
    let held = after_doc.grants();
    let still: BTreeSet<&str> = after.grants.iter().map(|g| g.id.as_str()).collect();
    for (op, report) in ops.iter().zip(reports.iter_mut()) {
        if report.status != OpOutcome::Done {
            continue;
        }
        let applied = match op.kind {
            "grant_permission" => held.contains(&op.pair),
            _ => !op.grant_id.as_deref().is_some_and(|id| still.contains(id)),
        };
        if !applied {
            report.status = OpOutcome::Failed;
            report.error =
                Some("the server accepted it and the scheme does not show it".to_string());
            if first_error.is_none() {
                first_error = Some(
                    JiredError::unsupported_server(format!(
                        "{FILE_NAME}: {} — the server accepted it and the scheme does not show it",
                        op.summary
                    ))
                    .with_hint("the change is still in the file; make it in Jira's own screen"),
                );
            }
        }
    }

    // Settled the same way whatever happened: what the server holds now, with
    // whatever the file still asks for on top. After a full success that is
    // the server's scheme; after a partial one the next push plans the rest.
    let settled = merge(&base_doc, &after_doc, &working);
    crate::workspace::write_atomic(&path, settled.render(&notes))
        .map_err(|e| crate::error::io_error("write", &path, e))?;
    for side in [SchemeSide::Base, SchemeSide::Remote] {
        engine
            .state
            .set_permission_scheme(&project, side, Some(&after.raw))?;
    }

    Ok(Some(match first_error {
        None => IssueResult::ok(FILE_NAME, reports),
        Some(e) => {
            let mut result = IssueResult::failed(FILE_NAME, &e);
            result.ops = reports;
            result
        }
    }))
}

/// The grant a planned call carries, back out of its body: what is sent is
/// what the dry run printed, with nothing rebuilt in between.
fn grant_input_of(call: &crate::api::filter::Call) -> GrantInput {
    let text = |p: &str| {
        call.body
            .pointer(p)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    GrantInput {
        permission: text("/permission").unwrap_or_default(),
        kind: text("/holder/type").unwrap_or_default(),
        parameter: text("/holder/parameter"),
        value: text("/holder/value"),
    }
}

fn invalid(problems: &[String]) -> JiredError {
    JiredError::usage(format!("{FILE_NAME}: {}", problems.join("; ")))
        .with_detail("file", FILE_NAME)
        .with_detail("problems", serde_json::json!(problems))
        .with_hint("fix the file and push again; nothing was sent")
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

    fn catalog() -> Vec<PermissionDef> {
        ["ADMINISTER_PROJECTS", "BROWSE_PROJECTS", "EDIT_ISSUES"]
            .map(|key| PermissionDef {
                key: key.into(),
                name: key.into(),
                description: None,
                project: true,
            })
            .into()
    }

    fn base() -> SchemeDoc {
        let mut d = doc(
            &[
                ("ADMINISTER_PROJECTS", "projectRole:Administrators"),
                ("BROWSE_PROJECTS", "projectRole:Developers"),
                ("EDIT_ISSUES", "reporter"),
                ("EDIT_ISSUES", "app:custom-holder"),
            ],
            &[],
        );
        d.name = Some("Default".into());
        d
    }

    /// The one problem `edit` makes of the base, and which list it is in.
    fn only_problem(edit: impl Fn(&mut SchemeDoc)) -> Problems {
        let mut working = base();
        edit(&mut working);
        let p = validate(&working, &base(), &catalog());
        assert_eq!(p.errors.len() + p.warnings.len(), 1, "{p:?}");
        p
    }

    fn grant(d: &mut SchemeDoc, key: &str, holder: &str) {
        d.permissions
            .entry(key.into())
            .or_default()
            .insert(holder.into());
    }

    #[test]
    fn the_synced_scheme_has_no_problems() {
        assert_eq!(validate(&base(), &base(), &catalog()), Problems::default());
    }

    #[test]
    fn a_permission_this_jira_does_not_define_is_an_error() {
        let p = only_problem(|d| grant(d, "EDIT_ISUES", "reporter"));
        assert!(
            p.errors[0].contains("`EDIT_ISUES` is not a permission"),
            "{p:?}"
        );
        // With no catalog to go by, nothing is refused on its account.
        let mut working = base();
        grant(&mut working, "EDIT_ISUES", "reporter");
        assert!(validate(&working, &base(), &[]).errors.is_empty());
    }

    #[test]
    fn a_deleted_permission_line_is_an_error_not_a_revoke() {
        let p = only_problem(|d| {
            d.permissions.remove("EDIT_ISSUES");
        });
        assert!(p.errors[0].contains("`EDIT_ISSUES = []`"), "{p:?}");
    }

    #[test]
    fn a_holder_that_needs_a_name_and_has_none_is_an_error() {
        let p = only_problem(|d| grant(d, "EDIT_ISSUES", "group"));
        assert!(p.errors[0].contains("`group:NAME`"), "{p:?}");
        let p = only_problem(|d| grant(d, "EDIT_ISSUES", "user:"));
        assert!(p.errors[0].contains("`user:NAME`"), "{p:?}");
    }

    #[test]
    fn a_holder_that_names_nothing_and_is_given_a_name_is_an_error() {
        let p = only_problem(|d| grant(d, "EDIT_ISSUES", "assignee:jane"));
        assert!(p.errors[0].contains("takes nothing after it"), "{p:?}");
    }

    #[test]
    fn an_unknown_holder_type_is_an_error_unless_the_scheme_already_has_it() {
        let p = only_problem(|d| grant(d, "EDIT_ISSUES", "grup:qa"));
        assert!(p.errors[0].contains("`grup:qa` is not a holder"), "{p:?}");
        // One the server itself wrote, which jired has simply not heard of.
        let mut working = base();
        grant(&mut working, "BROWSE_PROJECTS", "app:other");
        assert!(validate(&working, &base(), &catalog()).errors.is_empty());
    }

    #[test]
    fn another_schemes_file_is_an_error() {
        let p = only_problem(|d| d.id = Some("10001".into()));
        assert!(p.errors[0].contains("another scheme's"), "{p:?}");
    }

    #[test]
    fn an_edited_name_is_a_warning_and_is_not_sent() {
        let p = only_problem(|d| d.name = Some("Renamed".into()));
        assert!(
            p.warnings[0].contains("`[scheme].name` is read-only"),
            "{p:?}"
        );
        let p = only_problem(|d| d.description = Some("New".into()));
        assert!(p.warnings[0].contains("`[scheme].description`"), "{p:?}");
    }

    #[test]
    fn leaving_a_project_without_administrators_is_a_warning() {
        let p = only_problem(|d| {
            d.permissions
                .get_mut("ADMINISTER_PROJECTS")
                .unwrap()
                .clear();
        });
        assert_eq!(p.warnings, ["nobody would hold `ADMINISTER_PROJECTS`"]);
    }

    #[test]
    fn granting_anyone_is_a_warning() {
        let p = only_problem(|d| grant(d, "BROWSE_PROJECTS", "anyone"));
        assert!(p.warnings[0].contains("not logged in"), "{p:?}");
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
