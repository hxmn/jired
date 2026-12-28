//! A project's screens as files under `admin/screens/`.
//!
//! (Not `screen.rs`, which is something else: the check that a field is on an
//! issue's edit screen.)
//!
//! A screen is ordered — tabs in order, fields in order on each — so unlike a
//! permission scheme or a role it cannot be merged as a set. What it can be is
//! planned: from the screen as the server holds it to the screen as the file
//! wants it, the fewest calls, in an order where every call is legal when it
//! is sent. [`plan`] is that, and [`apply`] is the oracle its tests check it
//! against.

use crate::api::model;
use crate::api::screens::FieldPlace;
use crate::api::JiraApi;
use crate::context::Context;
use crate::doc::screens::{
    render_scheme, screen_id_of, SchemeUseDoc, ScreenDoc, TabDoc, DIR, SCHEME_FILE,
};
use crate::error::Result;
use crate::store::state::SchemeSide;
use crate::sync::permissions::SchemeFetch;
use crate::sync::pull::Strategy;
use crate::sync::Engine;
use futures::StreamExt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A tab a call names: one the server has, by id, or one this plan creates,
/// by name, until the server answers with its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabRef {
    Id(String),
    New(String),
}

/// One call that changes a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenOp {
    AddTab {
        name: String,
    },
    RenameTab {
        tab: String,
        name: String,
    },
    RemoveField {
        tab: String,
        field: String,
    },
    AddField {
        tab: TabRef,
        field: String,
    },
    MoveField {
        tab: TabRef,
        field: String,
        place: FieldPlace,
    },
    MoveTab {
        tab: TabRef,
        pos: usize,
    },
    DeleteTab {
        tab: String,
    },
}

/// A tab as the plan tracks it: what calls name it by, and its fields.
#[derive(Debug, Clone)]
struct SimTab {
    key: TabRef,
    name: String,
    fields: Vec<String>,
}

fn key_of(tab: &crate::doc::screens::TabDoc) -> TabRef {
    match &tab.id {
        Some(id) => TabRef::Id(id.clone()),
        None => TabRef::New(tab.name.clone()),
    }
}

/// The longest run of `want`'s fields that `cur` already holds in the same
/// order: they stay where they are, and every other field is moved.
fn kept(cur: &[String], want: &[String]) -> Vec<bool> {
    let pos: Vec<Option<usize>> = want
        .iter()
        .map(|f| cur.iter().position(|c| c == f))
        .collect();
    let n = want.len();
    // Longest strictly increasing subsequence of the positions, O(n²): a tab
    // holds tens of fields, not thousands.
    let mut len = vec![0usize; n];
    let mut prev = vec![None; n];
    for i in 0..n {
        let Some(pi) = pos[i] else { continue };
        len[i] = 1;
        for j in 0..i {
            if let Some(pj) = pos[j] {
                if pj < pi && len[j] + 1 > len[i] {
                    len[i] = len[j] + 1;
                    prev[i] = Some(j);
                }
            }
        }
    }
    let mut keep = vec![false; n];
    // On a tie, the first longest run found.
    let mut at = (0..n)
        .filter(|&i| len[i] > 0)
        .max_by(|&a, &b| len[a].cmp(&len[b]).then(b.cmp(&a)));
    while let Some(i) = at {
        keep[i] = true;
        at = prev[i];
    }
    keep
}

/// The calls that turn `current` into `wanted`, in an order every one of them
/// is legal in: new tabs, renames, fields leaving a tab, fields arriving,
/// order within each tab, tabs deleted — once every field moved off them has
/// left — and tab order last, among the tabs that remain.
pub fn plan(current: &model::Screen, wanted: &ScreenDoc) -> Vec<ScreenOp> {
    let mut ops = Vec::new();
    let mut sim: Vec<SimTab> = current
        .tabs
        .iter()
        .map(|t| SimTab {
            key: TabRef::Id(t.id.clone()),
            name: t.name.clone(),
            fields: t.fields.iter().map(|f| f.id.clone()).collect(),
        })
        .collect();
    let kept_ids: Vec<&str> = wanted.tabs.iter().filter_map(|t| t.id.as_deref()).collect();
    let deleted: Vec<String> = current
        .tabs
        .iter()
        .filter(|t| !kept_ids.contains(&t.id.as_str()))
        .map(|t| t.id.clone())
        .collect();

    // 1. New tabs, in the file's order: each lands last.
    for t in wanted.tabs.iter().filter(|t| t.id.is_none()) {
        ops.push(ScreenOp::AddTab {
            name: t.name.clone(),
        });
        sim.push(SimTab {
            key: key_of(t),
            name: t.name.clone(),
            fields: Vec::new(),
        });
    }
    // 2. Renames.
    for t in &wanted.tabs {
        let Some(id) = &t.id else { continue };
        if let Some(s) = sim.iter_mut().find(|s| s.key == TabRef::Id(id.clone())) {
            if s.name != t.name {
                ops.push(ScreenOp::RenameTab {
                    tab: id.clone(),
                    name: t.name.clone(),
                });
                s.name = t.name.clone();
            }
        }
    }
    // Where the file puts each field.
    let home = |field: &str| {
        wanted
            .tabs
            .iter()
            .find(|t| t.fields.iter().any(|f| f == field))
            .map(key_of)
    };
    // 3. Fields leaving a tab — for another, or for nowhere. One on a tab that
    // is about to be deleted and is wanted nowhere goes with the tab, uncalled.
    for s in sim.iter_mut() {
        let TabRef::Id(id) = s.key.clone() else {
            continue;
        };
        let going = deleted.contains(&id);
        let mut stay = Vec::new();
        for f in std::mem::take(&mut s.fields) {
            match home(&f) {
                Some(k) if k == s.key => stay.push(f),
                None if going => stay.push(f),
                _ => ops.push(ScreenOp::RemoveField {
                    tab: id.clone(),
                    field: f,
                }),
            }
        }
        s.fields = stay;
    }
    // 4. Fields arriving: each lands last on its tab.
    for t in &wanted.tabs {
        let key = key_of(t);
        let Some(s) = sim.iter_mut().find(|s| s.key == key) else {
            continue;
        };
        for f in &t.fields {
            if !s.fields.contains(f) {
                ops.push(ScreenOp::AddField {
                    tab: key.clone(),
                    field: f.clone(),
                });
                s.fields.push(f.clone());
            }
        }
    }
    // 5. Order within each tab: the longest run already in order stays, and
    // every other field is moved, in the file's order, after the one before it
    // — which is by then where it belongs.
    for t in &wanted.tabs {
        let key = key_of(t);
        let Some(s) = sim.iter_mut().find(|s| s.key == key) else {
            continue;
        };
        let keep = kept(&s.fields, &t.fields);
        for (i, f) in t.fields.iter().enumerate() {
            if keep[i] {
                continue;
            }
            let place = match i {
                0 => FieldPlace::First,
                _ => FieldPlace::After(t.fields[i - 1].clone()),
            };
            s.fields.retain(|x| x != f);
            let at = match &place {
                FieldPlace::First => 0,
                FieldPlace::After(o) => s.fields.iter().position(|x| x == o).map_or(0, |p| p + 1),
            };
            s.fields.insert(at, f.clone());
            ops.push(ScreenOp::MoveField {
                tab: key.clone(),
                field: f.clone(),
                place,
            });
        }
    }
    // 6. Tabs deleted: every field the file wants elsewhere has left them by
    // now, and a tab that is going needs no place in the order.
    for id in &deleted {
        ops.push(ScreenOp::DeleteTab { tab: id.clone() });
        sim.retain(|s| s.key != TabRef::Id(id.clone()));
    }
    // 7. Tab order: the file's.
    for (i, t) in wanted.tabs.iter().enumerate() {
        let want = key_of(t);
        if sim.get(i).map(|s| &s.key) == Some(&want) {
            continue;
        }
        if let Some(from) = sim.iter().position(|s| s.key == want) {
            let tab = sim.remove(from);
            sim.insert(i, tab);
            ops.push(ScreenOp::MoveTab { tab: want, pos: i });
        }
    }
    ops
}

/// What a server holding `current` would hold after `ops`: a tab the plan
/// created is given the id `new:<name>`.
pub fn apply(current: &model::Screen, ops: &[ScreenOp]) -> model::Screen {
    let mut screen = current.clone();
    let id_of = |r: &TabRef| match r {
        TabRef::Id(id) => id.clone(),
        TabRef::New(name) => format!("new:{name}"),
    };
    let tab = |s: &mut model::Screen, id: &str| -> usize {
        s.tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or_else(|| panic!("no tab {id}"))
    };
    for op in ops {
        match op {
            ScreenOp::AddTab { name } => screen.tabs.push(model::ScreenTab {
                id: format!("new:{name}"),
                name: name.clone(),
                fields: Vec::new(),
            }),
            ScreenOp::RenameTab { tab: t, name } => {
                let i = tab(&mut screen, t);
                screen.tabs[i].name = name.clone();
            }
            ScreenOp::RemoveField { tab: t, field } => {
                let i = tab(&mut screen, t);
                let before = screen.tabs[i].fields.len();
                screen.tabs[i].fields.retain(|f| &f.id != field);
                assert_eq!(
                    before,
                    screen.tabs[i].fields.len() + 1,
                    "{field} not on {t}"
                );
            }
            ScreenOp::AddField { tab: t, field } => {
                assert!(
                    !screen
                        .tabs
                        .iter()
                        .any(|x| x.fields.iter().any(|f| &f.id == field)),
                    "{field} is already on the screen"
                );
                let i = tab(&mut screen, &id_of(t));
                screen.tabs[i].fields.push(model::ScreenField {
                    id: field.clone(),
                    name: None,
                });
            }
            ScreenOp::MoveField {
                tab: t,
                field,
                place,
            } => {
                let i = tab(&mut screen, &id_of(t));
                let fields = &mut screen.tabs[i].fields;
                let from = fields
                    .iter()
                    .position(|f| &f.id == field)
                    .expect("on the tab");
                let f = fields.remove(from);
                let at = match place {
                    FieldPlace::First => 0,
                    FieldPlace::After(o) => {
                        fields
                            .iter()
                            .position(|x| &x.id == o)
                            .expect("anchor on the tab")
                            + 1
                    }
                };
                fields.insert(at, f);
            }
            ScreenOp::MoveTab { tab: t, pos } => {
                let i = tab(&mut screen, &id_of(t));
                let moved = screen.tabs.remove(i);
                screen.tabs.insert(*pos, moved);
            }
            ScreenOp::DeleteTab { tab: t } => {
                let i = tab(&mut screen, t);
                screen.tabs.remove(i);
            }
        }
    }
    screen
}

/// Whether a screen is what a file asks for: the same name, the same tabs in
/// the same order — by id where the file gives one — and the same fields in
/// the same order on each. Comments, spacing and field names do not count.
pub fn same(a: &model::Screen, b: &ScreenDoc) -> bool {
    a.name == b.name
        && a.tabs.len() == b.tabs.len()
        && a.tabs.iter().zip(&b.tabs).all(|(x, y)| {
            x.name == y.name
                && y.id.as_ref().is_none_or(|id| *id == x.id)
                && x.fields.len() == y.fields.len()
                && x.fields.iter().zip(&y.fields).all(|(f, g)| f.id == *g)
        })
}

// ---- the files: fetch and pull ---------------------------------------------

/// `admin.sync` names `screens`; off by default.
pub fn enabled(ctx: &mut Context) -> Result<bool> {
    Ok(ctx
        .resolver
        .resolve_list("admin.sync")?
        .iter()
        .any(|f| f.eq_ignore_ascii_case("screens")))
}

/// A screen's file stem: its id, then its name made safe for a file name —
/// the rule issue files follow, the id being what identifies it.
pub fn stem(id: &str, name: &str) -> String {
    let name = crate::project::naming::sanitize(name);
    if name.is_empty() {
        id.to_string()
    } else {
        format!("{id} {name}")
    }
}

/// A screen as its file spells it.
pub fn doc_of(screen: &model::Screen) -> ScreenDoc {
    ScreenDoc {
        id: screen.id.clone(),
        name: screen.name.clone(),
        tabs: screen
            .tabs
            .iter()
            .map(|t| TabDoc {
                id: Some(t.id.clone()),
                name: t.name.clone(),
                fields: t.fields.iter().map(|f| f.id.clone()).collect(),
            })
            .collect(),
    }
}

/// The field names a screen's file shows as comments.
pub fn field_names(screens: &[&model::Screen]) -> BTreeMap<String, String> {
    screens
        .iter()
        .flat_map(|s| s.tabs.iter())
        .flat_map(|t| t.fields.iter())
        .filter_map(|f| Some((f.id.clone(), f.name.clone()?)))
        .collect()
}

/// Whether two snapshots of a screen are the same screen.
fn same_screen(a: &model::Screen, b: &model::Screen) -> bool {
    same(a, &doc_of(b))
}

/// Read everything about the project's screens: the wiring, then each screen
/// it reaches, a few at a time.
pub(crate) fn read_all(client: &dyn JiraApi, project: &str) -> Result<model::ProjectScreens> {
    let wiring = crate::api::block_on(client.screen_wiring(project))?;
    let mut ids: Vec<String> = Vec::new();
    for u in &wiring.screen_schemes {
        for id in [&u.create, &u.edit, &u.view] {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    let reads = ids
        .iter()
        .map(|id| async move { (id.clone(), client.screen_tabs(id).await) });
    let mut read: Vec<(String, Result<Vec<model::ScreenTab>>)> = crate::api::block_on(
        futures::stream::iter(reads)
            .buffer_unordered(crate::api::CONCURRENCY)
            .collect::<Vec<_>>(),
    );
    read.sort_by_key(|(id, _)| ids.iter().position(|x| x == id));
    let mut screens = Vec::new();
    for (id, tabs) in read {
        screens.push(model::Screen {
            name: wiring
                .screen_names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| id.clone()),
            id,
            tabs: tabs?,
        });
    }
    Ok(model::ProjectScreens {
        scheme: wiring.scheme,
        screen_schemes: wiring.screen_schemes,
        screens,
    })
}

/// Refresh the remote snapshot. A project whose screens the account may not
/// read is not a failed fetch: it is reported, and nothing else changes.
pub fn refresh(engine: &Engine, client: &dyn JiraApi, project: &str) -> Result<SchemeFetch> {
    let all = match read_all(client, project) {
        Ok(all) => all,
        Err(e) => {
            tracing::debug!("cannot read the project's screens: {}", e.message);
            return Ok(SchemeFetch {
                status: "unavailable",
                reason: Some(e.message.clone()),
            });
        }
    };
    let raw = serde_json::to_value(&all)?;
    let before = engine.state.project_screens(project, SchemeSide::Remote)?;
    engine
        .state
        .set_project_screens(project, SchemeSide::Remote, Some(&raw))?;
    Ok(SchemeFetch {
        status: if before.as_ref() == Some(&raw) {
            "unchanged"
        } else {
            "refreshed"
        },
        reason: None,
    })
}

pub(crate) fn stored(
    engine: &Engine,
    project: &str,
    side: SchemeSide,
) -> Result<Option<model::ProjectScreens>> {
    Ok(engine
        .state
        .project_screens(project, side)?
        .and_then(|v| serde_json::from_value(v).ok()))
}

/// The screen files in the folder, by the id their names start with.
pub(crate) fn files(root: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let dir = root.join(DIR);
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(out);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(id) = screen_id_of(&format!("{DIR}/{name}")) {
            out.insert(id, entry.path());
        }
    }
    Ok(out)
}

/// The workspace-relative name of a screen's file.
pub fn file_name(id: &str, name: &str) -> String {
    format!("{DIR}/{}.toml", stem(id, name))
}

fn scheme_text(project: &str, all: &model::ProjectScreens) -> String {
    let stems: BTreeMap<&str, String> = all
        .screens
        .iter()
        .map(|s| (s.id.as_str(), stem(&s.id, &s.name)))
        .collect();
    let stem_of = |id: &str| stems.get(id).cloned().unwrap_or_else(|| id.to_string());
    let uses: Vec<SchemeUseDoc> = all
        .screen_schemes
        .iter()
        .map(|u| SchemeUseDoc {
            id: u.id.clone(),
            name: u.name.clone(),
            default: u.default,
            issue_types: u.issue_types.clone(),
            create: stem_of(&u.create),
            edit: stem_of(&u.edit),
            view: stem_of(&u.view),
        })
        .collect();
    render_scheme(project, (&all.scheme.id, &all.scheme.name), &uses)
}

/// What became of one screen's file in a pull.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenPull {
    pub file: String,
    /// `created`, `updated`, `renamed`, `deleted`, or `unsynced` when the file
    /// was left alone because jired cannot tell its edits from the server's.
    pub outcome: &'static str,
}

/// What became of the screen files in a pull.
#[derive(Debug, Clone, Serialize)]
pub struct ScreensPull {
    /// What became of `scheme.toml`: `created`, `updated` or `unchanged`.
    pub scheme: &'static str,
    /// Every screen file that changed or was left unsynced; unchanged ones are
    /// not listed.
    pub screens: Vec<ScreenPull>,
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| crate::error::io_error("create", dir, e))?;
    }
    crate::workspace::write_atomic(path, text).map_err(|e| crate::error::io_error("write", path, e))
}

/// Write the remote snapshot into `admin/screens/`.
///
/// A screen both sides changed is one side's or the other's, by `--strategy`:
/// there is no merging an order. A problem with a file never fails the pull.
pub fn pull(
    ctx: &mut Context,
    engine: &Engine,
    strategy: Strategy,
    dry_run: bool,
    fetched: Option<&SchemeFetch>,
    warnings: &mut Vec<String>,
) -> Result<Option<ScreensPull>> {
    if !enabled(ctx)? {
        return Ok(None);
    }
    let Some(project) = ctx.resolver.resolve_quiet("workspace.project")? else {
        return Ok(None);
    };
    let root = engine.projector.root().to_path_buf();
    if let Some(SchemeFetch {
        status: "unavailable",
        reason,
    }) = fetched
    {
        if root.join(DIR).exists() {
            warnings.push(format!(
                "cannot read the project's screens: {} — {DIR}/ was left as it was",
                reason.as_deref().unwrap_or("the server refused")
            ));
        }
        return Ok(None);
    }
    let Some(remote) = stored(engine, &project, SchemeSide::Remote)? else {
        return Ok(None);
    };
    let base = stored(engine, &project, SchemeSide::Base)?;
    let base_screen = |id: &str| {
        base.as_ref()
            .and_then(|b| b.screens.iter().find(|s| s.id == id))
            .cloned()
    };
    let theirs = strategy == Strategy::Theirs;
    let mut report = ScreensPull {
        scheme: "unchanged",
        screens: Vec::new(),
    };
    let mut writes: Vec<(PathBuf, String)> = Vec::new();
    let mut removals: Vec<PathBuf> = Vec::new();

    // The wiring file is only ever written: an edit to it is overwritten, and
    // said to be, since it changes nothing on the server.
    let scheme_path = root.join(SCHEME_FILE);
    let wanted = scheme_text(&project, &remote);
    match std::fs::read_to_string(&scheme_path) {
        Err(_) => {
            report.scheme = "created";
            writes.push((scheme_path.clone(), wanted.clone()));
        }
        Ok(text) if text != wanted => {
            let edited = base
                .as_ref()
                .is_none_or(|b| text != scheme_text(&project, b));
            if edited {
                warnings.push(format!(
                    "{SCHEME_FILE} is read-only: your edit was overwritten"
                ));
            }
            report.scheme = "updated";
            writes.push((scheme_path.clone(), wanted.clone()));
        }
        Ok(_) => {}
    }

    let on_disk = files(&root)?;
    let all_names: Vec<&model::Screen> = remote.screens.iter().collect();
    let names = field_names(&all_names);
    let mut settled: Vec<model::Screen> = Vec::new();
    for r in &remote.screens {
        let target = root.join(file_name(&r.id, &r.name));
        let shown = file_name(&r.id, &r.name);
        let b = base_screen(&r.id);
        let existing = on_disk.get(&r.id);
        let text = r_text(r, &names);
        let Some(path) = existing else {
            report.screens.push(ScreenPull {
                file: shown,
                outcome: "created",
            });
            writes.push((target, text));
            settled.push(r.clone());
            continue;
        };
        let rename = |report: &mut ScreensPull,
                      removals: &mut Vec<PathBuf>,
                      writes: &mut Vec<(PathBuf, String)>,
                      text: String,
                      outcome: &'static str| {
            if path != &target {
                removals.push(path.clone());
            }
            writes.push((target.clone(), text));
            report.screens.push(ScreenPull {
                file: shown.clone(),
                outcome,
            });
        };
        let parsed = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| ScreenDoc::parse(&t, &shown).ok());
        let Some(w) = parsed else {
            if theirs {
                rename(&mut report, &mut removals, &mut writes, text, "updated");
                settled.push(r.clone());
            } else {
                warnings.push(format!(
                    "{} does not parse — fix it, or delete it and pull again",
                    path.display()
                ));
                report.screens.push(ScreenPull {
                    file: shown,
                    outcome: "unsynced",
                });
                settled.extend(b);
            }
            continue;
        };
        let w_is_b = b.as_ref().is_some_and(|b| same(b, &w));
        let r_is_b = b.as_ref().is_some_and(|b| same_screen(b, r));
        if w_is_b {
            if r_is_b {
                if path != &target {
                    rename(&mut report, &mut removals, &mut writes, text, "renamed");
                }
            } else {
                rename(&mut report, &mut removals, &mut writes, text, "updated");
            }
            settled.push(r.clone());
        } else if r_is_b && theirs {
            // `theirs` discards local edits here as it does an issue's.
            rename(&mut report, &mut removals, &mut writes, text, "updated");
            settled.push(r.clone());
        } else if r_is_b {
            // A local edit, waiting for a push.
            settled.extend(b);
        } else if same(r, &w) {
            settled.push(r.clone());
        } else {
            match strategy {
                Strategy::Theirs => {
                    rename(&mut report, &mut removals, &mut writes, text, "updated");
                    settled.push(r.clone());
                }
                // A screen cannot be merged: `merge` keeps the file, as `ours`
                // does, and its difference from the server is now an edit.
                Strategy::Ours | Strategy::Merge => settled.push(r.clone()),
                Strategy::Abort => {
                    warnings.push(format!(
                        "{shown} was changed both here and on the server, and a screen's \
                         order cannot be merged: `jired pull --strategy theirs` takes the \
                         server's, `--strategy ours` keeps yours as an edit to push"
                    ));
                    report.screens.push(ScreenPull {
                        file: shown,
                        outcome: "unsynced",
                    });
                    settled.extend(b);
                }
            }
        }
    }
    // A screen the project no longer uses: its file goes when it holds nothing
    // of the user's, and stays, said, when it does.
    for (id, path) in &on_disk {
        if remote.screens.iter().any(|s| &s.id == id) {
            continue;
        }
        let shown = format!(
            "{DIR}/{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let untouched = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| ScreenDoc::parse(&t, &shown).ok())
            .zip(base_screen(id))
            .is_some_and(|(w, b)| same(&b, &w));
        if untouched {
            removals.push(path.clone());
            report.screens.push(ScreenPull {
                file: shown,
                outcome: "deleted",
            });
        } else {
            warnings.push(format!(
                "{shown}: the project no longer uses this screen, and the file has edits, so \
                 it was left"
            ));
        }
    }

    if dry_run {
        return Ok(Some(report));
    }
    for path in &removals {
        let _ = std::fs::remove_file(path);
    }
    for (path, text) in &writes {
        write(path, text)?;
    }
    let new_base = model::ProjectScreens {
        scheme: remote.scheme.clone(),
        screen_schemes: remote.screen_schemes.clone(),
        screens: settled,
    };
    engine.state.set_project_screens(
        &project,
        SchemeSide::Base,
        Some(&serde_json::to_value(&new_base)?),
    )?;
    Ok(Some(report))
}

fn r_text(r: &model::Screen, names: &BTreeMap<String, String>) -> String {
    doc_of(r).render(names)
}

// ---- status and push ---------------------------------------------------------

/// What a screen's file says that would stop a push, before anything is asked
/// of the server, and what is worth saying that would not.
pub fn validate(
    working: &ScreenDoc,
    file_id: &str,
    base: &model::Screen,
) -> crate::sync::permissions::Problems {
    let mut p = crate::sync::permissions::Problems::default();
    if working.id != file_id {
        p.errors.push(format!(
            "`[screen] id` is {}, but the file's name says {file_id}",
            working.id
        ));
    }
    if working.name != base.name {
        p.errors.push(format!(
            "renaming a screen is not done here yet: rename \"{}\" in Jira, and pull",
            base.name
        ));
    }
    let mut ids: Vec<&str> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut fields: Vec<&str> = Vec::new();
    for t in &working.tabs {
        if let Some(id) = &t.id {
            if !base.tabs.iter().any(|b| &b.id == id) {
                p.errors.push(format!(
                    "tab {id} is not a tab of this screen: a new tab has a name and no id"
                ));
            }
            if ids.contains(&id.as_str()) {
                p.errors.push(format!("tab {id} is listed twice"));
            }
            ids.push(id);
        }
        if names.contains(&t.name.as_str()) {
            p.errors.push(format!("two tabs are called \"{}\"", t.name));
        }
        names.push(&t.name);
        for f in &t.fields {
            if fields.contains(&f.as_str()) {
                p.errors.push(format!(
                    "`{f}` is listed twice: a field is on a screen once, on one tab"
                ));
            }
            fields.push(f);
        }
    }
    for b in &base.tabs {
        if !ids.contains(&b.id.as_str()) {
            p.warnings.push(format!(
                "tab \"{}\" is not in the file: it will be deleted, with any field on it \
                 the file does not put elsewhere",
                b.name
            ));
        }
    }
    p
}

/// A tab's name, for what a call is said to do.
fn tab_name(screen: &model::Screen, tab: &TabRef) -> String {
    match tab {
        TabRef::New(name) => name.clone(),
        TabRef::Id(id) => screen
            .tabs
            .iter()
            .find(|t| &t.id == id)
            .map_or_else(|| id.clone(), |t| t.name.clone()),
    }
}

/// The op's kind, as a push report names it.
pub fn kind(op: &ScreenOp) -> &'static str {
    match op {
        ScreenOp::AddTab { .. } => "add_screen_tab",
        ScreenOp::RenameTab { .. } => "rename_screen_tab",
        ScreenOp::RemoveField { .. } => "remove_screen_field",
        ScreenOp::AddField { .. } => "add_screen_field",
        ScreenOp::MoveField { .. } => "move_screen_field",
        ScreenOp::MoveTab { .. } => "move_screen_tab",
        ScreenOp::DeleteTab { .. } => "delete_screen_tab",
    }
}

/// What the op does, as a person reads it.
pub fn summary(op: &ScreenOp, screen: &model::Screen) -> String {
    let id = |t: &str| TabRef::Id(t.to_string());
    match op {
        ScreenOp::AddTab { name } => format!("new tab {name}"),
        ScreenOp::RenameTab { tab, name } => format!("{} → {name}", tab_name(screen, &id(tab))),
        ScreenOp::RemoveField { tab, field } => {
            format!("{field} off {}", tab_name(screen, &id(tab)))
        }
        ScreenOp::AddField { tab, field } => format!("{field} on {}", tab_name(screen, tab)),
        ScreenOp::MoveField { field, place, .. } => match place {
            FieldPlace::First => format!("{field} first"),
            FieldPlace::After(other) => format!("{field} after {other}"),
        },
        ScreenOp::MoveTab { tab, pos } => {
            format!("{} to position {}", tab_name(screen, tab), pos + 1)
        }
        ScreenOp::DeleteTab { tab } => format!("delete tab {}", tab_name(screen, &id(tab))),
    }
}

/// A screen file's state, for `status`.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenStatus {
    pub file: String,
    /// `dirty`: edits to push. `unsynced`: no synced copy to tell edits by.
    /// `invalid`: the file cannot be read or cannot be pushed as it is.
    pub state: &'static str,
    /// What a push would do, one line per call.
    pub changes: Vec<String>,
    pub problems: Vec<String>,
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every screen file with something to push or in the way of pushing.
pub fn local(ctx: &mut Context, engine: &Engine) -> Result<Vec<ScreenStatus>> {
    if !enabled(ctx)? {
        return Ok(Vec::new());
    }
    let Some(project) = ctx.resolver.resolve_quiet("workspace.project")? else {
        return Ok(Vec::new());
    };
    let root = engine.projector.root().to_path_buf();
    let base = stored(engine, &project, SchemeSide::Base)?;
    let remote = stored(engine, &project, SchemeSide::Remote)?;
    let mut out = Vec::new();
    for (id, path) in files(&root)? {
        let file = relative(&root, &path);
        let status = |state, changes, problems| ScreenStatus {
            file: file.clone(),
            state,
            changes,
            problems,
        };
        let text =
            std::fs::read_to_string(&path).map_err(|e| crate::error::io_error("read", &path, e))?;
        let w = match ScreenDoc::parse(&text, &file) {
            Ok(w) => w,
            Err(e) => {
                out.push(status("invalid", Vec::new(), vec![e.message.clone()]));
                continue;
            }
        };
        let b = base
            .as_ref()
            .and_then(|b| b.screens.iter().find(|s| s.id == id));
        let Some(b) = b else {
            let level = remote
                .as_ref()
                .and_then(|r| r.screens.iter().find(|s| s.id == id))
                .is_some_and(|r| same(r, &w));
            if !level {
                out.push(status(
                    "unsynced",
                    Vec::new(),
                    vec!["no synced copy to compare against — run `jired pull`".into()],
                ));
            }
            continue;
        };
        let problems = validate(&w, &id, b);
        let ops = if problems.errors.is_empty() {
            plan(b, &w)
        } else {
            Vec::new()
        };
        if ops.is_empty() && problems.errors.is_empty() {
            continue;
        }
        let state = if problems.errors.is_empty() {
            "dirty"
        } else {
            "invalid"
        };
        let changes = ops.iter().map(|op| summary(op, b)).collect();
        out.push(status(state, changes, problems.errors));
    }
    Ok(out)
}

/// The call an op sends, with the ids the server has given so far. A tab this
/// push creates and has not yet: its id shows as `{new:NAME}`, put in after
/// the path is built, since a path's arguments are escaped.
fn call_for(
    op: &ScreenOp,
    d: crate::api::Deployment,
    screen: &str,
    created: &BTreeMap<String, String>,
) -> crate::api::filter::Call {
    use crate::api::screens as wire;
    const STAND_IN: &str = "NEWTAB";
    let mut new_name: Option<String> = None;
    let mut tab = |r: &TabRef| -> String {
        match r {
            TabRef::Id(id) => id.clone(),
            TabRef::New(name) => match created.get(name) {
                Some(id) => id.clone(),
                None => {
                    new_name = Some(name.clone());
                    STAND_IN.to_string()
                }
            },
        }
    };
    let mut call = match op {
        ScreenOp::AddTab { name } => wire::add_tab(d, screen, name),
        ScreenOp::RenameTab { tab: t, name } => wire::rename_tab(d, screen, t, name),
        ScreenOp::RemoveField { tab: t, field } => wire::remove_field(d, screen, t, field),
        ScreenOp::AddField { tab: t, field } => wire::add_field(d, screen, &tab(t), field),
        ScreenOp::MoveField {
            tab: t,
            field,
            place,
        } => wire::move_field(d, screen, &tab(t), field, place),
        ScreenOp::MoveTab { tab: t, pos } => wire::move_tab(d, screen, &tab(t), *pos),
        ScreenOp::DeleteTab { tab: t } => wire::delete_tab(d, screen, t),
    };
    if let Some(name) = new_name {
        call.path = call.path.replace(
            &format!("/tabs/{STAND_IN}"),
            &format!("/tabs/{{new:{name}}}"),
        );
    }
    call
}

/// Send one op, with the ids the server has given so far; an added tab's id is
/// remembered for the ops after it.
async fn send(
    client: &dyn JiraApi,
    op: &ScreenOp,
    screen: &str,
    created: &mut BTreeMap<String, String>,
) -> Result<()> {
    let tab = |r: &TabRef, created: &BTreeMap<String, String>| match r {
        TabRef::Id(id) => id.clone(),
        TabRef::New(name) => created.get(name).cloned().unwrap_or_default(),
    };
    match op {
        ScreenOp::AddTab { name } => {
            let made = client.add_screen_tab(screen, name).await?;
            created.insert(name.clone(), made.id);
        }
        ScreenOp::RenameTab { tab: t, name } => client.rename_screen_tab(screen, t, name).await?,
        ScreenOp::RemoveField { tab: t, field } => {
            client.remove_screen_field(screen, t, field).await?
        }
        ScreenOp::AddField { tab: t, field } => {
            client
                .add_screen_field(screen, &tab(t, created), field)
                .await?
        }
        ScreenOp::MoveField {
            tab: t,
            field,
            place,
        } => {
            client
                .move_screen_field(screen, &tab(t, created), field, place)
                .await?
        }
        ScreenOp::MoveTab { tab: t, pos } => {
            client
                .move_screen_tab(screen, &tab(t, created), *pos)
                .await?
        }
        ScreenOp::DeleteTab { tab: t } => client.delete_screen_tab(screen, t).await?,
    }
    Ok(())
}

/// Send what each screen file changes.
///
/// One result per screen with something to send, in the order of the files'
/// names. Every refusal is a result rather than an `Err`, so that a screen
/// that cannot be pushed costs the report of nothing else.
pub fn push(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    args: &crate::sync::push::PushOptions,
    warnings: &mut Vec<String>,
) -> Result<Vec<crate::sync::push::IssueResult>> {
    use crate::error::JiredError;
    use crate::sync::push::{IssueResult, OpOutcome, OpReport};
    if !enabled(ctx)? {
        return Ok(Vec::new());
    }
    let Some(project) = ctx.resolver.resolve_quiet("workspace.project")? else {
        return Ok(Vec::new());
    };
    let root = engine.projector.root().to_path_buf();
    let Some(mut base) = stored(engine, &project, SchemeSide::Base)? else {
        return Ok(Vec::new());
    };
    let mut remote = stored(engine, &project, SchemeSide::Remote)?;
    let d = engine.account.deployment;
    let mut results = Vec::new();
    for (id, path) in files(&root)? {
        if !args.screen_files.is_empty() && !args.screen_files.contains(&id) {
            continue;
        }
        let file = relative(&root, &path);
        let refuse = |e: JiredError| IssueResult::failed(&file, &e);
        let text =
            std::fs::read_to_string(&path).map_err(|e| crate::error::io_error("read", &path, e))?;
        let w = match ScreenDoc::parse(&text, &file) {
            Ok(w) => w,
            Err(e) => {
                results.push(refuse(e));
                continue;
            }
        };
        let Some(b) = base.screens.iter().find(|s| s.id == id).cloned() else {
            results.push(refuse(
                JiredError::conflict(format!("{file} has no synced copy to compare against"))
                    .with_hint("run `jired pull` first"),
            ));
            continue;
        };
        let problems = validate(&w, &id, &b);
        warnings.extend(problems.warnings.iter().map(|p| format!("{file}: {p}")));
        if !problems.errors.is_empty() {
            results.push(refuse(
                JiredError::usage(format!("{file}: {}", problems.errors.join("; ")))
                    .with_detail("file", file.clone())
                    .with_hint("fix the file and push again; nothing was sent"),
            ));
            continue;
        }
        if plan(&b, &w).is_empty() {
            continue;
        }

        let live = match crate::api::block_on(client.screen_tabs(&id)) {
            Ok(tabs) => model::Screen {
                id: id.clone(),
                name: b.name.clone(),
                tabs,
            },
            Err(e) => {
                results.push(refuse(e));
                continue;
            }
        };
        if !same_screen(&live, &b) && !args.force && !args.refresh_stale {
            results.push(refuse(
                JiredError::conflict(format!(
                    "{file}: the screen changed on the server since the last pull"
                ))
                .with_detail("file", file.clone())
                .with_hint(
                    "`jired pull` brings it in (`--strategy ours` keeps your file), or \
                     `jired push --force` makes the server match the file",
                ),
            ));
            continue;
        }
        // Against what the server holds now: under `--force` the file is the
        // wanted state, whatever the server did since.
        let ops = plan(&live, &w);
        if ops.is_empty() {
            continue;
        }
        // A field put on the screen — not one moved between its tabs — must be
        // one the screen can take.
        let on_screen: Vec<&str> = live
            .tabs
            .iter()
            .flat_map(|t| t.fields.iter().map(|f| f.id.as_str()))
            .collect();
        let arriving: Vec<&String> = w
            .tabs
            .iter()
            .flat_map(|t| t.fields.iter())
            .filter(|f| !on_screen.contains(&f.as_str()))
            .collect();
        let mut names = field_names(&[&live]);
        if !arriving.is_empty() {
            let available = match crate::api::block_on(client.screen_available_fields(&id)) {
                Ok(a) => a,
                Err(e) => {
                    results.push(refuse(e));
                    continue;
                }
            };
            let missing: Vec<&str> = arriving
                .iter()
                .filter(|f| !available.iter().any(|a| a.id == ***f))
                .map(|f| f.as_str())
                .collect();
            if !missing.is_empty() {
                results.push(refuse(
                    JiredError::usage(format!(
                        "{file}: not a field this screen can take: {}",
                        missing.join(", ")
                    ))
                    .with_detail("file", file.clone())
                    .with_hint("`jired fields` lists the instance's fields; nothing was sent"),
                ));
                continue;
            }
            names.extend(available.into_iter().filter_map(|a| Some((a.id, a.name?))));
        }

        let mut created: BTreeMap<String, String> = BTreeMap::new();
        let report = |op: &ScreenOp, created: &BTreeMap<String, String>, status, error| {
            let call = call_for(op, d, &id, created);
            OpReport {
                kind: kind(op),
                status,
                summary: Some(summary(op, &live)),
                request: Some(serde_json::json!({
                    "method": call.method, "path": call.path, "body": call.body,
                })),
                error,
            }
        };
        if args.dry_run {
            let planned = ops
                .iter()
                .map(|op| report(op, &created, OpOutcome::Planned, None))
                .collect();
            results.push(IssueResult::ok(&file, planned));
            continue;
        }
        let mut reports = Vec::new();
        let mut first_error: Option<JiredError> = None;
        for op in &ops {
            if first_error.is_some() {
                reports.push(report(op, &created, OpOutcome::Skipped, None));
                continue;
            }
            match crate::api::block_on(send(client, op, &id, &mut created)) {
                Ok(()) => reports.push(report(op, &created, OpOutcome::Done, None)),
                Err(e) => {
                    reports.push(report(
                        op,
                        &created,
                        OpOutcome::Failed,
                        Some(e.message.clone()),
                    ));
                    first_error = Some(e);
                }
            }
        }

        // A 2xx is not taken on trust: what the screen holds afterwards is.
        let after = match crate::api::block_on(client.screen_tabs(&id)) {
            Ok(tabs) => model::Screen {
                id: id.clone(),
                name: b.name.clone(),
                tabs,
            },
            Err(e) => {
                let mut r = IssueResult::failed(
                    &file,
                    &e.with_hint("the changes may have gone out; run `jired pull`"),
                );
                r.ops = reports;
                results.push(r);
                continue;
            }
        };
        // The file keeps what it asked for, with the ids of the tabs that were
        // made: after a partial push the next one plans only the rest.
        let mut settled = w.clone();
        for t in settled.tabs.iter_mut().filter(|t| t.id.is_none()) {
            t.id = created.get(&t.name).cloned();
        }
        if first_error.is_none() && !same(&after, &settled) {
            first_error = Some(
                JiredError::unsupported_server(format!(
                    "{file}: the server accepted every call and the screen is not as the file \
                     asks"
                ))
                .with_hint("the change is still in the file; make it in Jira's own screen"),
            );
            if let Some(last) = reports
                .iter_mut()
                .rev()
                .find(|r| r.status == OpOutcome::Done)
            {
                last.status = OpOutcome::Failed;
                last.error = Some("the server accepted it and the screen does not show it".into());
            }
        }
        names.extend(field_names(&[&after]));
        crate::workspace::write_atomic(&path, settled.render(&names))
            .map_err(|e| crate::error::io_error("write", &path, e))?;
        for set in std::iter::once(&mut base).chain(remote.as_mut()) {
            match set.screens.iter_mut().find(|s| s.id == id) {
                Some(s) => *s = after.clone(),
                None => set.screens.push(after.clone()),
            }
        }
        results.push(match first_error {
            None => IssueResult::ok(&file, reports),
            Some(e) => {
                let mut r = IssueResult::failed(&file, &e);
                r.ops = reports;
                r
            }
        });
    }
    if !args.dry_run {
        engine.state.set_project_screens(
            &project,
            SchemeSide::Base,
            Some(&serde_json::to_value(&base)?),
        )?;
        if let Some(remote) = &remote {
            engine.state.set_project_screens(
                &project,
                SchemeSide::Remote,
                Some(&serde_json::to_value(remote)?),
            )?;
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::screens::TabDoc;

    fn screen(tabs: &[(&str, &str, &[&str])]) -> model::Screen {
        model::Screen {
            id: "1".into(),
            name: "S".into(),
            tabs: tabs
                .iter()
                .map(|(id, name, fields)| model::ScreenTab {
                    id: id.to_string(),
                    name: name.to_string(),
                    fields: fields
                        .iter()
                        .map(|f| model::ScreenField {
                            id: f.to_string(),
                            name: None,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn doc(tabs: &[(Option<&str>, &str, &[&str])]) -> ScreenDoc {
        ScreenDoc {
            id: "1".into(),
            name: "S".into(),
            tabs: tabs
                .iter()
                .map(|(id, name, fields)| TabDoc {
                    id: id.map(str::to_string),
                    name: name.to_string(),
                    fields: fields.iter().map(|f| f.to_string()).collect(),
                })
                .collect(),
        }
    }

    fn moves(ops: &[ScreenOp]) -> usize {
        ops.iter()
            .filter(|o| matches!(o, ScreenOp::MoveField { .. }))
            .count()
    }

    fn checked(cur: &model::Screen, want: &ScreenDoc) -> Vec<ScreenOp> {
        let ops = plan(cur, want);
        assert!(same(&apply(cur, &ops), want), "{ops:?}");
        ops
    }

    #[test]
    fn nothing_to_do_is_no_calls() {
        let cur = screen(&[("10", "Main", &["a", "b", "c"])]);
        assert!(plan(&cur, &doc(&[(Some("10"), "Main", &["a", "b", "c"])])).is_empty());
    }

    #[test]
    fn a_field_inserted_in_the_middle_is_one_add_and_one_move() {
        let cur = screen(&[("10", "Main", &["a", "b", "c"])]);
        let ops = checked(&cur, &doc(&[(Some("10"), "Main", &["a", "x", "b", "c"])]));
        assert_eq!(
            ops,
            [
                ScreenOp::AddField {
                    tab: TabRef::Id("10".into()),
                    field: "x".into()
                },
                ScreenOp::MoveField {
                    tab: TabRef::Id("10".into()),
                    field: "x".into(),
                    place: FieldPlace::After("a".into())
                },
            ]
        );
    }

    #[test]
    fn a_field_moved_down_five_places_is_one_move() {
        let cur = screen(&[("10", "Main", &["a", "b", "c", "d", "e", "f"])]);
        let ops = checked(
            &cur,
            &doc(&[(Some("10"), "Main", &["b", "c", "d", "e", "f", "a"])]),
        );
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(moves(&ops), 1);
    }

    #[test]
    fn two_fields_swapped_is_one_move_and_a_reversed_four_is_three() {
        let cur = screen(&[("10", "Main", &["a", "b"])]);
        assert_eq!(
            moves(&checked(&cur, &doc(&[(Some("10"), "Main", &["b", "a"])]))),
            1
        );
        let cur = screen(&[("10", "Main", &["a", "b", "c", "d"])]);
        let ops = checked(&cur, &doc(&[(Some("10"), "Main", &["d", "c", "b", "a"])]));
        assert_eq!(moves(&ops), 3, "{ops:?}");
    }

    #[test]
    fn a_field_moved_to_another_tab_is_a_remove_an_add_and_a_move_unless_last() {
        let cur = screen(&[("10", "Main", &["a", "b"]), ("11", "More", &["c"])]);
        let last = checked(
            &cur,
            &doc(&[
                (Some("10"), "Main", &["a"]),
                (Some("11"), "More", &["c", "b"]),
            ]),
        );
        assert_eq!(
            last,
            [
                ScreenOp::RemoveField {
                    tab: "10".into(),
                    field: "b".into()
                },
                ScreenOp::AddField {
                    tab: TabRef::Id("11".into()),
                    field: "b".into()
                },
            ]
        );
        let first = checked(
            &cur,
            &doc(&[
                (Some("10"), "Main", &["a"]),
                (Some("11"), "More", &["b", "c"]),
            ]),
        );
        assert_eq!(first.len(), 3, "{first:?}");
        assert_eq!(moves(&first), 1);
    }

    #[test]
    fn a_new_tab_is_made_and_filled() {
        let cur = screen(&[("10", "Main", &["a", "b"])]);
        let ops = checked(
            &cur,
            &doc(&[(Some("10"), "Main", &["a"]), (None, "Review", &["b", "x"])]),
        );
        assert_eq!(
            ops[0],
            ScreenOp::AddTab {
                name: "Review".into()
            }
        );
        assert!(ops.contains(&ScreenOp::AddField {
            tab: TabRef::New("Review".into()),
            field: "x".into()
        }));
    }

    #[test]
    fn a_tab_is_deleted_after_its_field_moved_off_and_tabs_are_renamed_and_reordered() {
        let cur = screen(&[
            ("10", "Main", &["a"]),
            ("11", "Old", &["b", "c"]),
            ("12", "Last", &[]),
        ]);
        let want = doc(&[
            (Some("12"), "First", &[]),
            (Some("10"), "Main", &["a", "b"]),
        ]);
        let ops = checked(&cur, &want);
        let delete = ops
            .iter()
            .position(|o| *o == ScreenOp::DeleteTab { tab: "11".into() });
        let arrival = ops
            .iter()
            .position(|o| matches!(o, ScreenOp::AddField { field, .. } if field == "b"));
        assert!(delete > arrival, "{ops:?}");
        assert!(ops.contains(&ScreenOp::RenameTab {
            tab: "12".into(),
            name: "First".into()
        }));
        // `c` goes with its tab: no call is spent taking it off first.
        assert!(!ops
            .iter()
            .any(|o| matches!(o, ScreenOp::RemoveField { field, .. } if field == "c")));
    }

    /// A small deterministic generator: no new dependency for a property test.
    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn lcs(a: &[String], b: &[String]) -> usize {
        let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                t[i][j] = if a[i - 1] == b[j - 1] {
                    t[i - 1][j - 1] + 1
                } else {
                    t[i - 1][j].max(t[i][j - 1])
                };
            }
        }
        t[a.len()][b.len()]
    }

    #[test]
    fn any_screen_is_turned_into_any_other_with_the_fewest_moves() {
        let mut rng = XorShift(0x5eed_1234_abcd_0001);
        let pool: Vec<String> = (0..12).map(|i| format!("f{i}")).collect();
        for _ in 0..400 {
            // A current screen: a few tabs, a random subset of the pool spread over them.
            let ntabs = 1 + rng.below(4);
            let mut cur_tabs: Vec<(String, String, Vec<String>)> = (0..ntabs)
                .map(|i| (format!("{}", 10 + i), format!("T{i}"), Vec::new()))
                .collect();
            for f in &pool {
                if rng.below(3) > 0 {
                    let t = rng.below(ntabs);
                    cur_tabs[t].2.push(f.clone());
                }
            }
            // A wanted screen: some tabs kept (renamed, reordered), some new,
            // fields reshuffled over them.
            let mut want: Vec<(Option<String>, String, Vec<String>)> = Vec::new();
            for (id, name, _) in &cur_tabs {
                if rng.below(4) > 0 {
                    let name = if rng.below(4) == 0 {
                        format!("{name}*")
                    } else {
                        name.clone()
                    };
                    want.push((Some(id.clone()), name, Vec::new()));
                }
            }
            for i in 0..rng.below(3) {
                want.push((None, format!("N{i}"), Vec::new()));
            }
            if want.is_empty() {
                want.push((None, "N".into(), Vec::new()));
            }
            for i in (1..want.len()).rev() {
                let j = rng.below(i + 1);
                want.swap(i, j);
            }
            for f in &pool {
                if rng.below(3) > 0 {
                    let t = rng.below(want.len());
                    let at = rng.below(want[t].2.len() + 1);
                    want[t].2.insert(at, f.clone());
                }
            }
            let cur = model::Screen {
                id: "1".into(),
                name: "S".into(),
                tabs: cur_tabs
                    .iter()
                    .map(|(id, name, fs)| model::ScreenTab {
                        id: id.clone(),
                        name: name.clone(),
                        fields: fs
                            .iter()
                            .map(|f| model::ScreenField {
                                id: f.clone(),
                                name: None,
                            })
                            .collect(),
                    })
                    .collect(),
            };
            let wanted = ScreenDoc {
                id: "1".into(),
                name: "S".into(),
                tabs: want
                    .iter()
                    .map(|(id, name, fs)| TabDoc {
                        id: id.clone(),
                        name: name.clone(),
                        fields: fs.clone(),
                    })
                    .collect(),
            };
            let ops = plan(&cur, &wanted);
            let after = apply(&cur, &ops);
            assert!(same(&after, &wanted), "{cur:?}\n{wanted:?}\n{ops:?}");
            // Per tab: never more moves than the fields out of the longest run
            // already in order.
            for t in &wanted.tabs {
                let key = key_of(t);
                let n = ops
                    .iter()
                    .filter(|o| matches!(o, ScreenOp::MoveField { tab, .. } if *tab == key))
                    .count();
                let before: Vec<String> = match &t.id {
                    Some(id) => cur
                        .tabs
                        .iter()
                        .find(|x| &x.id == id)
                        .map(|x| {
                            x.fields
                                .iter()
                                .map(|f| f.id.clone())
                                .filter(|f| t.fields.contains(f))
                                .collect()
                        })
                        .unwrap_or_default(),
                    None => Vec::new(),
                };
                let bound = t.fields.len() - lcs(&before, &t.fields);
                assert!(n <= bound, "{n} moves > {bound} in {t:?}: {ops:?}");
            }
        }
    }
}
