//! `jired reset` — put the working copy back to the last synced state.
//!
//! The mirror of `pull --force`, pointing the other way. A forced pull moves a
//! file *forward* to whatever the server holds now; a reset moves it *back* to
//! what jired last wrote there. That earlier state is exactly what `push` diffs
//! against, so a reset issue has nothing left to send — the edits are gone, not
//! stashed.
//!
//! Every file is re-rendered from its base snapshot through the same renderer
//! `pull` uses, so a reset and a fresh pull of an unchanged issue produce the
//! same bytes. Nothing here touches the network: base is already on disk, which
//! is what makes this the recovery path for a file that no longer parses.
//!
//! Two kinds of local work are deliberately *not* dropped, because base cannot
//! bring them back: a staged attachment, whose only copy is the file in the
//! folder, and a locally created issue, which has no earlier state at all.
//! Both are reported rather than silently kept, and `--include-new` opts into
//! deleting the second.

use crate::context::Context;
use crate::convert::ast::RawBlock;
use crate::doc::IssueDoc;
use crate::error::{JiredError, Result};
use crate::sync::render::{render_issue, RenderContext};
use crate::sync::{attachments, group, Engine};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ResetReport {
    /// True when the run listed the work and did none of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    /// Files put back to the last synced state.
    pub restored: Vec<ResetIssue>,
    /// Locally created issues deleted outright: with no earlier state to go
    /// back to, dropping their changes means dropping them.
    pub removed: Vec<ResetIssue>,
    /// Local work this left alone, and why.
    pub kept: Vec<KeptIssue>,
    /// Issues named on the command line that had nothing to drop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clean: Vec<String>,
    /// Cards dragged between board columns, put back where base says they go.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves_undone: Vec<String>,
    pub conflicts_cleared: usize,
    pub pending_ops_cleared: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groups: Option<group::GroupReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResetIssue {
    pub key: String,
    pub file: String,
    /// What the working copy was holding, named field by field. Empty when the
    /// file differs in a way no single field describes — or when it no longer
    /// parses, which is one of the better reasons to be running this.
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KeptIssue {
    pub key: String,
    pub file: String,
    pub reason: String,
}

impl ResetReport {
    /// Whether the run found anything at all worth reporting.
    pub fn is_empty(&self) -> bool {
        self.restored.is_empty()
            && self.removed.is_empty()
            && self.kept.is_empty()
            && self.clean.is_empty()
            && self.moves_undone.is_empty()
            && self.conflicts_cleared == 0
            && self.pending_ops_cleared == 0
    }

    /// The one line that says what happened, after the work is done.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.restored.is_empty() {
            parts.push(format!(
                "{} file(s) put back to the last sync",
                self.restored.len()
            ));
        }
        if !self.removed.is_empty() {
            parts.push(format!("{} local issue(s) deleted", self.removed.len()));
        }
        if self.conflicts_cleared > 0 {
            parts.push(format!("{} conflict(s) cleared", self.conflicts_cleared));
        }
        if self.pending_ops_cleared > 0 {
            parts.push(format!(
                "{} unfinished push operation(s) discarded",
                self.pending_ops_cleared
            ));
        }
        if parts.is_empty() {
            return "nothing was changed".to_string();
        }
        parts.join(", ")
    }
}

/// One file's worth of work, held between the listing and the confirmation.
struct Restore {
    key: String,
    file: String,
    /// The file as base renders it.
    doc: IssueDoc,
    description_raw: Vec<RawBlock>,
    body_raw: BTreeMap<String, Vec<RawBlock>>,
}

/// Everything the run intends to do, planned before anything is asked.
pub struct Plan {
    pub report: ResetReport,
    restores: Vec<Restore>,
    removals: Vec<(String, String)>,
    /// Every issue this changes. Their recorded conflicts and journal rows go
    /// with the edits, since both describe a local state that will not exist.
    keys: Vec<String>,
    regroup: bool,
}

impl Plan {
    /// How many issues this would change. A `kept` entry is not one of them,
    /// so a run that only has those has nothing to ask about.
    pub fn issues_affected(&self) -> usize {
        self.keys.len()
    }
}

/// What a reset is asked to do: the engine's half of `jired reset`'s flags.
#[derive(Debug, Clone, Default)]
pub struct ResetOptions {
    pub issues: Vec<String>,
    pub include_new: bool,
}

/// Work out what a reset would drop, without dropping any of it.
#[expect(
    clippy::too_many_lines,
    reason = "one case after another, over the same state"
)]
pub fn plan(ctx: &mut Context, args: &ResetOptions) -> Result<Plan> {
    let engine = Engine::open(ctx)?;
    let wanted: Vec<String> = args
        .issues
        .iter()
        .map(|k| crate::project::naming::key_from_input(k))
        .collect::<crate::error::Result<_>>()?;

    let files = engine.projector.scan()?;
    let rows = engine.state.issues()?;

    for key in &wanted {
        if !rows.iter().any(|r| &r.key == key) && !files.contains_key(key) {
            return Err(
                JiredError::usage(format!("`{key}` is not in this workspace"))
                    .with_detail("issue", key.clone())
                    .with_hint("run `jired status` to see what is here"),
            );
        }
    }
    let touches = |key: &str| wanted.is_empty() || wanted.iter().any(|k| k == key);

    let field_map = engine.field_map()?;
    let base_url = engine.base_url().to_string();
    let render_ctx = RenderContext {
        base_url: &base_url,
        ignored_custom: &field_map.ignored,
    };

    let mut report = ResetReport::default();
    let mut restores = Vec::new();
    let mut removals = Vec::new();
    let mut keys: Vec<String> = Vec::new();

    for row in &rows {
        if !touches(&row.key) {
            continue;
        }
        let Some(file) = files.get(&row.key) else {
            continue;
        };

        if row.key.starts_with(crate::doc::TEMP_KEY_PREFIX) {
            if args.include_new {
                keys.push(row.key.clone());
                removals.push((row.key.clone(), file.relative.clone()));
                report.removed.push(ResetIssue {
                    key: row.key.clone(),
                    file: file.relative.clone(),
                    dropped: vec!["the whole issue".into()],
                });
            } else {
                report.kept.push(KeptIssue {
                    key: row.key.clone(),
                    file: file.relative.clone(),
                    reason: "created locally and never pushed — `--include-new` deletes it".into(),
                });
            }
            continue;
        }

        let Some(base) = &row.base else {
            continue;
        };

        // The test `push` uses, so both agree on which files hold work (ADR-0077).
        let dirty = engine
            .projector
            .hash_of(&file.relative)
            .is_some_and(|hash| hash != base.md_hash);

        let uploads = attachments::pending_uploads(
            &engine.state,
            &row.key,
            &engine.projector.attachment_dir(&file.relative),
        )?;
        if !uploads.is_empty() {
            report.kept.push(KeptIssue {
                key: row.key.clone(),
                file: file.relative.clone(),
                reason: format!(
                    "{} staged attachment upload(s) — the folder holds their only copy",
                    uploads.len()
                ),
            });
        }
        if !dirty {
            continue;
        }

        let rendered = render_base(
            engine.markup(),
            &field_map,
            &render_ctx,
            &row.key,
            &base.raw,
        )?;

        // A file that does not parse is what reset is for, so go on (ADR-0074).
        let dropped = if let Ok(working) = engine.projector.read(&file.relative) {
            dropped_fields(&rendered.doc, &working)
        } else {
            report.warnings.push(format!(
                "{}: the file no longer parses; it is being rewritten from the last sync",
                file.relative
            ));
            Vec::new()
        };

        keys.push(row.key.clone());
        report.restored.push(ResetIssue {
            key: row.key.clone(),
            file: file.relative.clone(),
            dropped,
        });
        restores.push(Restore {
            key: row.key.clone(),
            file: file.relative.clone(),
            doc: rendered.doc,
            description_raw: rendered.description_raw,
            body_raw: rendered.body_raw,
        });
    }

    let (moves, move_warnings) = group::detect_moves(&engine, engine.projector.root())?;
    report.warnings.extend(move_warnings);
    for m in moves {
        if !touches(&m.key) {
            continue;
        }
        report.moves_undone.push(m.key.clone());
        if !keys.contains(&m.key) {
            keys.push(m.key);
        }
    }

    for c in engine.state.conflicts()? {
        if !touches(&c.issue_key) {
            continue;
        }
        report.conflicts_cleared += 1;
        if !keys.contains(&c.issue_key) {
            keys.push(c.issue_key);
        }
    }
    for op in engine.state.pending_ops()? {
        if !touches(&op.issue_key) {
            continue;
        }
        report.pending_ops_cleared += 1;
        if !keys.contains(&op.issue_key) {
            keys.push(op.issue_key);
        }
    }

    for key in &wanted {
        let is_affected = keys.contains(key) || report.kept.iter().any(|k| &k.key == key);
        if !is_affected {
            report.clean.push(key.clone());
        }
    }

    let regroup = !restores.is_empty() || !removals.is_empty() || !report.moves_undone.is_empty();
    Ok(Plan {
        report,
        restores,
        removals,
        keys,
        regroup,
    })
}

/// Carry out a plan. Everything destructive lives here and nowhere else.
pub fn apply(ctx: &mut Context, plan: Plan) -> Result<ResetReport> {
    let Plan {
        mut report,
        restores,
        removals,
        keys,
        regroup,
    } = plan;
    let engine = Engine::open(ctx)?;

    for r in restores {
        restore(&engine, r)?;
    }

    for (key, file) in &removals {
        engine.projector.remove(file)?;
        engine.state.forget_issue(key)?;
        engine.state.forget_new_issue_project(key)?;
    }

    for key in &keys {
        engine.state.clear_conflicts(key)?;
        engine.state.clear_ops(key)?;
    }

    if regroup {
        let options = group::GroupOptions::from_context(ctx)?;
        match group::regroup(&engine, engine.projector.root(), &options) {
            Ok(groups) => {
                report.warnings.extend(groups.warnings.iter().cloned());
                report.groups = Some(groups);
            }
            Err(e) => report.warnings.push(format!(
                "cannot rebuild grouping folders: {e:#} — `jired doctor --regroup` retries it"
            )),
        }
    }

    Ok(report)
}

/// What the working copy holds that base does not, named field by field.
///
/// Only used for the listing: the restore happens on the hash, so a field this
/// misses is still put back. Read-only fields are deliberately absent — a local
/// edit to `updated` was never going anywhere, and naming it as something the
/// user is about to lose would be a lie.
/// Base as today's renderer writes it.
fn render_base(
    markup: crate::api::Markup,
    field_map: &crate::api::normalize::FieldMap,
    render_ctx: &RenderContext<'_>,
    key: &str,
    raw: &serde_json::Value,
) -> Result<crate::sync::render::Rendered> {
    let issue = crate::api::normalize::issue_from_json(raw, markup, field_map).map_err(|e| {
        JiredError::corrupt(format!("{key}: stored snapshot is unreadable"))
            .with_source(e)
            .with_hint("delete .jired/state.db and run `jired fetch` to rebuild it")
    })?;
    render_issue(&issue, render_ctx)
}

/// Write base's rendering over a file, returning where the file is now.
fn restore(engine: &Engine, r: Restore) -> Result<String> {
    let mut doc = r.doc;
    crate::sync::render::seal(&mut doc)?;

    let outcome = engine.projector.write(&doc, Some(&r.file))?;
    engine
        .state
        .replace_raw_blocks(&r.key, "description", &r.description_raw)?;
    for (container, blocks) in &r.body_raw {
        engine.state.replace_raw_blocks(&r.key, container, blocks)?;
    }
    // Base stays, but the path and hash must match the file now on disk (ADR-0077).
    engine.state.set_file_path(&r.key, &outcome.relative)?;
    engine
        .state
        .set_base_md_hash(&r.key, &outcome.content_hash)?;
    Ok(outcome.relative)
}

/// Bring a file nobody has edited up to today's rendering of its base, before
/// a command edits it, and return where the file is now.
///
/// A pull leaves an issue it is level with alone, so a file keeps the
/// rendering of the jired that wrote it until the server changes the issue.
/// `diff`, `status` and `push` compare a file against base as it renders
/// today, and stop short of that only while the file is byte for byte what
/// was written. The first edit ended it: every way the older rendering
/// differed from today's — a checklist bracket once shown escaped, an image
/// with parameters once written as prose and now a read-only region — became
/// an edit to send alongside the one asked for, and the image would have
/// gone out as its own source text. Rendered first, the edit is the only
/// difference.
///
/// A file that already holds edits is left as it is: nothing can tell its
/// edits from its rendering, and dropping them is `reset`, asked for.
pub fn refresh(engine: &Engine, key: &str, file: &str) -> Result<String> {
    let Some(base) = engine.state.issue(key)?.and_then(|row| row.base) else {
        return Ok(file.to_string());
    };
    if engine.projector.hash_of(file).as_deref() != Some(base.md_hash.as_str()) {
        return Ok(file.to_string());
    }
    let field_map = engine.field_map()?;
    let base_url = engine.base_url().to_string();
    let render_ctx = RenderContext {
        base_url: &base_url,
        ignored_custom: &field_map.ignored,
    };
    let rendered = render_base(engine.markup(), &field_map, &render_ctx, key, &base.raw)?;
    restore(
        engine,
        Restore {
            key: key.to_string(),
            file: file.to_string(),
            doc: rendered.doc,
            description_raw: rendered.description_raw,
            body_raw: rendered.body_raw,
        },
    )
}

fn dropped_fields(base: &IssueDoc, working: &IssueDoc) -> Vec<String> {
    let mut fields = Vec::new();
    for name in crate::doc::frontmatter::EDITABLE {
        if base.frontmatter.field(name) != working.frontmatter.field(name) {
            fields.push((*name).to_string());
        }
    }
    if base.description != working.description {
        fields.push("description".into());
    }
    if base.children != working.children {
        fields.push("children".into());
    }
    // Headings can spell author and time differently with no edit made (ADR-0077).
    let comments_moved = base.comments.len() != working.comments.len()
        || base
            .comments
            .iter()
            .zip(&working.comments)
            .any(|(b, w)| b.id != w.id || b.body != w.body);
    if comments_moved {
        fields.push("comments".into());
    }
    if working.new_worklogs().count() > 0 || base.worklogs != working.worklogs {
        fields.push("worklogs".into());
    }
    if base.extra_sections != working.extra_sections {
        fields.push("extra sections".into());
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{CommentBlock, CommentId, Frontmatter, SyncMeta};

    fn doc(summary: &str, description: &str) -> IssueDoc {
        IssueDoc {
            frontmatter: Frontmatter {
                key: "PROJ-1".into(),
                id: "1".into(),
                summary: summary.into(),
                jired: SyncMeta::default(),
                ..Default::default()
            },
            heading: summary.into(),
            preamble: String::new(),
            description: description.into(),
            checklist: vec![],
            children: vec![],
            comments: vec![],
            worklogs: vec![],
            attachments: vec![],
            extra_sections: vec![],
        }
    }

    #[test]
    fn an_untouched_file_drops_nothing() {
        let base = doc("Fix login flow", "body");
        assert_eq!(
            dropped_fields(&base, &base.clone()),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn every_kind_of_edit_is_named() {
        let base = doc("Fix login flow", "body");
        let mut working = base.clone();
        working.frontmatter.summary = "Fix login flow properly".into();
        working.frontmatter.labels = vec!["auth".into()];
        working.description = "body, rewritten".into();
        working.extra_sections = vec![("Notes".into(), "mine".into())];
        working.comments.push(CommentBlock {
            id: CommentId::New,
            author: String::new(),
            timestamp: String::new(),
            note: String::new(),
            body: "unpushed".into(),
        });

        assert_eq!(
            dropped_fields(&base, &working),
            [
                "summary",
                "labels",
                "description",
                "comments",
                "extra sections"
            ]
        );
    }

    /// A comment jired re-renders with a different author spelling has not been
    /// edited, and listing it as work about to be lost would be wrong.
    #[test]
    fn a_comment_whose_body_is_unchanged_is_not_reported() {
        let mut base = doc("s", "b");
        base.comments.push(CommentBlock {
            id: CommentId::Existing("c1".into()),
            author: "Jane D".into(),
            timestamp: "2026-08-01T00:00:00Z".into(),
            note: String::new(),
            body: "hello".into(),
        });
        let mut working = base.clone();
        working.comments[0].author = "Jane Doe".into();
        working.comments[0].note = "edited".into();

        assert_eq!(
            dropped_fields(&base, &working),
            [] as [std::string::String; 0]
        );
    }

    /// Read-only fields are the server's to set, so a stale `updated` in the
    /// file is not something the user is about to lose.
    #[test]
    fn a_read_only_field_is_not_named_as_dropped() {
        let base = doc("s", "b");
        let mut working = base.clone();
        working.frontmatter.updated = Some("1999-01-01T00:00:00Z".into());
        assert_eq!(
            dropped_fields(&base, &working),
            [] as [std::string::String; 0]
        );
    }
}
