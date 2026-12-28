//! `jired push` [M2.8, M2.9] — apply the working-copy delta to Jira.
//!
//! Two invariants shape this module:
//!
//! * base advances only for an issue whose every operation the server
//!   confirmed, so `state.db` can never claim a push that did not happen;
//! * a lossy region is rebuilt from its stored original, never from the file,
//!   so untouched read-only content goes back byte-identical.

use crate::api::{JiraApi, Markup, RemoteIssue, RichText, WorklogInput};
use crate::context::Context;
use crate::convert;
use crate::doc::{CommentId, IssueDoc, WorklogEntry, WorklogId};
use crate::error::{ExitCode, JiredError, Result};
use crate::store::state::OpStatus;
use crate::sync::render::{render_issue, RenderContext};
use crate::sync::screen::Screen;
use crate::sync::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The outcome in one line, before the array anybody would otherwise read to
/// work it out. A caller checking whether a push went through should not have
/// to walk every operation of every issue to find out.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PushSummary {
    pub ok: usize,
    pub failed: usize,
    /// Issues the server had moved on from; they were not sent.
    pub stale: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PushReport {
    /// First, so it is the first thing read.
    pub summary: PushSummary,
    pub dry_run: bool,
    pub results: Vec<IssueResult>,
    pub stale: Vec<String>,
    /// Rebuilt when a push moved an issue somewhere a grouping folder shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groups: Option<crate::sync::group::GroupReport>,
    /// Things push deliberately did not do, and why.
    pub warnings: Vec<String>,
    /// Under `--verify`: every field a pushed issue's file asked for that the
    /// server, read again afterwards, does not hold. Absent without the flag,
    /// empty when everything matched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<Vec<Mismatch>>,
    /// What became of `permission-scheme.toml`, in the shape an issue's
    /// result has. Not in `results`, which is issues: `--verify`, the stale
    /// list and the journal each read it as such. Absent when the scheme had
    /// nothing to send, or was not part of the push.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_scheme: Option<IssueResult>,
    /// What became of `admin/roles.toml`, in the same shape and for the same
    /// reason apart from `results`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_roles: Option<IssueResult>,
    /// What became of each screen file under `admin/screens/` that had
    /// something to send, in the same shape.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub project_screens: Vec<IssueResult>,
}

/// One field the server does not hold the way the file asked for it.
#[derive(Debug, Clone, Serialize)]
pub struct Mismatch {
    pub key: String,
    pub field: String,
    pub expected: Value,
    pub actual: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssueResult {
    pub key: String,
    pub ok: bool,
    pub new_key: Option<String>,
    pub error: Option<String>,
    pub error_kind: Option<String>,
    /// What to do about `error`; dropping it left the user with a bare failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub ops: Vec<OpReport>,
}

impl IssueResult {
    /// A failure for one issue, carrying everything the error knew.
    ///
    /// Built rather than propagated: one issue that cannot be pushed must not
    /// discard the report of the issues that already went out.
    pub(crate) fn failed(key: &str, e: &JiredError) -> Self {
        Self {
            key: key.to_string(),
            ok: false,
            new_key: None,
            error: Some(e.message.clone()),
            error_kind: Some(e.kind.as_str().to_string()),
            hint: e.hint.clone(),
            ops: vec![],
        }
    }

    pub(crate) fn ok(key: &str, ops: Vec<OpReport>) -> Self {
        Self {
            key: key.to_string(),
            ok: true,
            new_key: None,
            error: None,
            error_kind: None,
            hint: None,
            ops,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OpReport {
    pub kind: &'static str,
    pub status: OpOutcome,
    pub summary: Option<String>,
    pub request: Option<Value>,
    pub error: Option<String>,
}

/// What became of one planned operation. Spelled as before in the JSON;
/// typed here, where four strings compared by hand at a dozen places could
/// be misspelled and still compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OpOutcome {
    /// Shown by a dry run, not sent.
    Planned,
    Done,
    Failed,
    /// Not sent, because one before it failed or the issue was stale.
    Skipped,
}

impl PushReport {
    /// A report of nothing yet.
    pub fn empty(dry_run: bool) -> Self {
        Self {
            summary: PushSummary::default(),
            dry_run,
            results: Vec::new(),
            stale: Vec::new(),
            groups: None,
            warnings: Vec::new(),
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        }
    }

    /// Every result: the issues', then the scheme's, then the roles'.
    pub fn all_results(&self) -> impl Iterator<Item = &IssueResult> {
        self.results
            .iter()
            .chain(&self.permission_scheme)
            .chain(&self.project_roles)
            .chain(&self.project_screens)
    }

    /// Whether anything at all was planned or sent.
    pub fn is_empty(&self) -> bool {
        self.all_results().next().is_none()
    }

    /// Settled once everything is in: each file counts as one result.
    fn summarize(&mut self) {
        self.summary = PushSummary {
            ok: self.all_results().filter(|r| r.ok).count(),
            failed: self.all_results().filter(|r| !r.ok).count(),
            stale: self.stale.clone(),
        };
    }

    pub fn exit_code(&self) -> ExitCode {
        if !self.stale.is_empty() {
            return ExitCode::Conflict;
        }
        let mut kinds: std::collections::BTreeSet<&str> = self
            .all_results()
            .filter(|r| !r.ok)
            .filter_map(|r| r.error_kind.as_deref())
            .collect();
        // A field the server does not hold after it accepted the write is the
        // same failure as a write the re-read shows was swallowed.
        if self.verify.as_ref().is_some_and(|v| !v.is_empty()) {
            kinds.insert("unsupported_server");
        }
        match kinds.len() {
            0 => ExitCode::Success,
            // One kind of failure gets its own exit code: an auth problem and a
            // lossy block are different situations, and collapsing both to 1
            // defeats the exit-code contract agents rely on.
            1 => match *kinds.iter().next().expect("checked") {
                "auth" => ExitCode::Auth,
                "network" => ExitCode::Network,
                "lossy" => ExitCode::LossyBlocked,
                "usage" => ExitCode::Usage,
                "conflict" => ExitCode::Conflict,
                "locked" => ExitCode::Locked,
                "corrupt_state" => ExitCode::CorruptState,
                "unsupported_server" => ExitCode::UnsupportedServer,
                "missing_value" => ExitCode::MissingValue,
                _ => ExitCode::Generic,
            },
            // Mixed causes have no single right code.
            _ => ExitCode::Generic,
        }
    }

    /// Total operations across every issue, for the confirmation prompt.
    pub fn op_count(&self) -> usize {
        self.all_results().map(|r| r.ops.len()).sum()
    }
}

/// One planned API call.
struct Op {
    kind: &'static str,
    summary: String,
    request: Value,
    action: Action,
}

enum Action {
    UpdateFields(Value),
    UpdateDescription(RichText),
    /// Replace the checklist through Smart Checklist's issue property — Data
    /// Center's route, which no edit screen stands in the way of. The text is
    /// kept so the re-read can be asked whether the plugin took it up.
    SetChecklist {
        text: String,
    },
    Transition {
        to_status: String,
    },
    /// `entry` counts the `[new]` comments in the file, this one among them,
    /// so the file can be given the comment's id the moment it exists.
    CreateComment {
        body: RichText,
        entry: usize,
    },
    UpdateComment {
        id: String,
        body: RichText,
    },
    DeleteComment {
        id: String,
    },
    /// `entry` as for [`Action::CreateComment`], among the `[new]` worklogs.
    CreateWorklog {
        worklog: WorklogInput,
        entry: usize,
    },
    UpdateWorklog {
        id: String,
        worklog: WorklogInput,
    },
    DeleteWorklog {
        id: String,
    },
    UploadAttachment {
        filename: String,
        bytes: Vec<u8>,
    },
    /// Move the issue into a sprint, or out of every sprint for the backlog.
    MoveSprint {
        /// The sprint's id, or `None` for the backlog.
        sprint: Option<String>,
        /// The sprint's name, or `None` for the backlog: what the re-read after
        /// the push has to show for the move to have happened. Ids do not
        /// survive into a rendered issue — names are what the file carries — so
        /// the check is made on the name.
        to: Option<String>,
        /// Where it was. A move to the backlog is checked against this rather
        /// than against an empty list: Jira keeps the sprints an issue was in
        /// when they closed, so "in no sprint at all" is not what leaving one
        /// looks like.
        from: Option<String>,
    },
    /// Put a sub-task under a different parent. Its own operation because Data
    /// Center has no field update that does it; see
    /// [`crate::api::datacenter::wizard::move_subtask_parent`].
    /// Set or clear the assignee, through the route Jira gives it.
    Assign {
        /// The user id, or `None` for nobody. Kept so the re-read can be asked
        /// whether the server actually did it.
        to: Option<String>,
    },
    MoveParent {
        /// The parent it must be under when the issue is read back.
        to: String,
    },
    /// Transition a *different* issue: ticking a subtask's box under `## Children`.
    TransitionOther {
        key: String,
        to_status: String,
    },
    /// Link this issue to another. The type's registered name, because that is
    /// what the create call takes; which side this issue is on, because the
    /// call does not know whose file the line was written in.
    CreateLink {
        type_name: String,
        other_key: String,
        /// Whether this issue is the link's *inward* issue — which, in Jira's
        /// backwards convention, is the side that bears the type's *outward*
        /// description: `blocks OTHER` puts this issue inward.
        self_is_inward: bool,
    },
    /// Unlink, by the link's own id out of the base snapshot — the only place
    /// it exists, since the file spells a link as a direction and a key.
    DeleteLink {
        id: String,
        /// The other end, which the deletion changes too.
        other_key: String,
    },
    /// Add a web link: a `- web: URL "title"` line.
    CreateRemoteLink {
        url: String,
        title: String,
    },
    /// Remove a web link, by its id out of the base snapshot.
    DeleteRemoteLink {
        id: String,
    },
}

/// Whether a push takes in one of the administration files beside the issues
/// — `permission-scheme.toml`, `admin/roles.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilePush {
    /// Not this file: what every caller but `jired push` itself wants. The
    /// default, so that a command pushing the issue it just staged can never
    /// send an administration change along with it.
    #[default]
    Skip,
    /// Issues, and the file after them.
    Include,
    /// The named files alone: no issue was named beside them.
    Only,
}

/// The administration files a push takes in, each after the issues and each
/// only when it is not [`FilePush::Skip`].
fn push_files(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    args: &PushOptions,
    report: &mut PushReport,
) -> Result<()> {
    if args.scheme != FilePush::Skip {
        report.permission_scheme =
            crate::sync::permissions::push(ctx, engine, client, args, &mut report.warnings)?;
    }
    if args.roles != FilePush::Skip {
        report.project_roles =
            crate::sync::roles::push(ctx, engine, client, args, &mut report.warnings)?;
    }
    if args.screens != FilePush::Skip {
        report.project_screens =
            crate::sync::screen_files::push(ctx, engine, client, args, &mut report.warnings)?;
    }
    Ok(())
}

/// What a push is asked to do: the engine's half of `jired push`'s flags.
#[derive(Debug, Clone, Default)]
pub struct PushOptions {
    pub issues: Vec<String>,
    pub dry_run: bool,
    pub force: bool,
    pub allow_lossy: bool,
    pub allow_comment_delete: bool,
    pub allow_worklog_delete: bool,
    pub resume: bool,
    pub refresh_stale: bool,
    pub verify: bool,
    /// Send every `PUT /issue` with `notifyUsers=false`: `--no-notify`, or
    /// `push.notify = false`, which [`run`] folds in. Only that call takes the
    /// parameter; the rest of a push still notifies.
    pub quiet: bool,
    pub scheme: FilePush,
    pub roles: FilePush,
    pub screens: FilePush,
    /// The screens whose files were named, by id; empty is every screen file.
    pub screen_files: Vec<String>,
}

pub fn run(ctx: &mut Context, args: &PushOptions) -> Result<PushReport> {
    let quiet = args.quiet || ctx.resolver.resolve_bool("push.notify")? == Some(false);
    let args = &PushOptions {
        quiet,
        ..args.clone()
    };
    let engine = Engine::open(ctx)?;
    let client = engine.client(ctx)?;
    if [args.scheme, args.roles, args.screens].contains(&FilePush::Only) {
        let mut report = PushReport::empty(args.dry_run);
        push_files(ctx, &engine, client.as_ref(), args, &mut report)?;
        report.summarize();
        return Ok(report);
    }
    let markup = engine.markup();
    let fields = engine.field_map()?;
    // Custom fields need their schema, not just their name: it is what says
    // whether a value goes out bare, wrapped in `{"value": …}`, or as a list.
    let field_meta = engine.state.field_meta_by_id()?;
    // Sprint names come from the board cache; moving between sprints needs the
    // id behind the name the file carries.
    let sprints = engine.state.sprints()?;
    let base_url = engine.base_url().to_string();
    let mut files = engine.projector.scan()?;
    let max_upload = ctx
        .resolver
        .resolve_u64("attachments.max_upload")?
        .unwrap_or(50 * 1024 * 1024);
    let done_transition = ctx.resolver.resolve_value("children.done_transition")?;
    let mut link_types = LinkTypes {
        client: client.as_ref(),
        cached: None,
    };
    let mut wanted: Vec<String> = args
        .issues
        .iter()
        .map(|k| crate::project::naming::key_from_input(k))
        .collect::<crate::error::Result<_>>()?;

    // `--resume` narrows the run to issues an interrupted push left unfinished.
    // Replaying is safe because base was never advanced for them: the working
    // copy still holds the edits, so re-planning reproduces the same work, and
    // the stale journal rows are cleared first so they cannot accumulate.
    if args.resume {
        // A create that stopped after the server made the issue has no
        // journal row left to replay, and is the most unfinished work of all.
        let rows = engine.state.issues()?;
        let unsettled = rows
            .iter()
            .filter(|row| crate::sync::unfinished_create(row, &files).is_some())
            .map(|row| row.key.clone());
        let unfinished: Vec<String> = engine
            .state
            .pending_ops()?
            .into_iter()
            .map(|op| op.issue_key)
            .chain(unsettled)
            .collect();
        if unfinished.is_empty() {
            return Ok(PushReport::empty(args.dry_run));
        }
        for key in &unfinished {
            // A `NEW-` issue's journal is its create, which says whether one
            // may already be on the server; `create_issue` reads it first.
            if !args.dry_run && !key.starts_with("NEW-") {
                engine.state.clear_ops(key)?;
            }
            if !wanted.contains(key) {
                wanted.push(key.clone());
            }
        }
    }

    let mut report = PushReport::empty(args.dry_run);

    if !args.dry_run {
        let finished = finish_unsettled_creates(
            ctx,
            &engine,
            client.as_ref(),
            &files,
            &mut wanted,
            &mut link_types,
            &mut report,
        )?;
        if finished {
            files = engine.projector.scan()?;
        }
    }

    // A key that was named and is not here is a failure of its own, not an
    // empty push: "nothing to push" for `jired push TSK-578` read as TSK-578
    // being clean, when the workspace had never heard of it.
    let present: std::collections::BTreeSet<String> = engine
        .state
        .issues()?
        .into_iter()
        .map(|row| row.key)
        .filter(|key| files.contains_key(key))
        .collect();
    for key in wanted.iter().filter(|k| !present.contains(*k)) {
        report.results.push(IssueResult::failed(
            key,
            &JiredError::usage(format!("`{key}` is not in this workspace"))
                .with_detail("issue", key.clone())
                .with_hint("run `jired pull` first, or check the key"),
        ));
    }
    wanted.retain(|k| present.contains(k));
    // Everything named was missing: there is nothing left to narrow to, and an
    // empty `wanted` means "every issue" below.
    if wanted.is_empty() && !report.results.is_empty() {
        report.summary.failed = report.results.len();
        return Ok(report);
    }

    // What each file asked for, as it was sent, for `--verify` to hold the
    // server to.
    let mut planned: BTreeMap<String, Asked> = BTreeMap::new();

    // Locally created issues go first: an existing issue may name one as its
    // parent or epic, and that reference has to resolve to a real key.
    let mut rekeyed: Vec<(String, String)> = Vec::new();
    for row in engine.state.issues()? {
        if !row.key.starts_with("NEW-") {
            continue;
        }
        if !wanted.is_empty() && !wanted.contains(&row.key) {
            continue;
        }
        let Some(file) = files.get(&row.key) else {
            continue;
        };
        let asked = engine.projector.read(&file.relative).ok();
        match create_issue(
            ctx,
            &engine,
            client.as_ref(),
            &row.key,
            &file.relative,
            args,
            &mut link_types,
        ) {
            Ok((result, touched)) => {
                if let Some(new_key) = &result.new_key {
                    rekeyed.push((row.key.clone(), new_key.clone()));
                    if let Some(doc) = asked {
                        planned.insert(
                            new_key.clone(),
                            Asked {
                                doc,
                                created: true,
                                removed_links: Vec::new(),
                            },
                        );
                    }
                }
                report.results.push(result);
                refresh_linked(
                    ctx,
                    &engine,
                    client.as_ref(),
                    &touched,
                    &mut report.warnings,
                )?;
            }
            Err(e) => report.results.push(IssueResult::failed(&row.key, &e)),
        }
    }

    // Re-scan: creating an issue renames its file, so the old paths are stale.
    let files = if rekeyed.is_empty() {
        files
    } else {
        engine.projector.scan()?
    };
    for (from, to) in &rekeyed {
        if let Some(pos) = wanted.iter().position(|k| k == from) {
            wanted[pos] = to.clone();
        }
    }

    // A card dragged between board columns stages a transition (decision D4).
    let (moves, move_warnings) =
        crate::sync::group::detect_moves(&engine, engine.projector.root())?;
    let board_moves: std::collections::BTreeMap<String, String> =
        moves.into_iter().map(|m| (m.key, m.to_status)).collect();
    report.warnings.extend(move_warnings);

    let mut quiet_edits = QuietEdits::default();
    let mut files = files;
    for listed in engine.state.issues()? {
        if listed.key.starts_with("NEW-") {
            continue;
        }
        // Read again rather than trusted from the listing: a link pushed for
        // an issue earlier in this loop changed this one on the server, and
        // the refresh that followed moved its base and maybe its file.
        let Some(row) = engine.state.issue(&listed.key)? else {
            continue;
        };
        // Created a moment ago, and already reported. A follow-up that failed
        // left its part in the file, so the issue reads as dirty — and sending
        // that again here would retry the same failure in the same push.
        if rekeyed.iter().any(|(_, to)| *to == row.key) {
            continue;
        }
        if !wanted.is_empty() && !wanted.contains(&row.key) {
            continue;
        }
        let (Some(base), Some(file)) = (&row.base, files.get(&row.key)) else {
            continue;
        };
        let Some(hash) = engine.projector.hash_of(&file.relative) else {
            continue;
        };
        // A staged attachment does not change the `.md` file, so the hash alone
        // would make the issue look clean and the upload would never be sent.
        let attachment_dir = engine.projector.attachment_dir(&file.relative);
        let has_uploads =
            !crate::sync::attachments::pending_uploads(&engine.state, &row.key, &attachment_dir)?
                .is_empty();
        let moved = board_moves.get(&row.key);
        if hash == base.md_hash && !has_uploads && moved.is_none() {
            continue;
        }

        match engine.projector.read_raw(&file.relative) {
            Ok(text) => {
                for heading in crate::doc::misplaced_comment_headings(&text) {
                    ctx.out.warn(format!(
                        "{}: `{heading}` is not under `## Comments` and will not be pushed",
                        file.relative
                    ));
                }
            }
            Err(e) => {
                report.results.push(IssueResult::failed(&row.key, &e));
                continue;
            }
        }

        // Everything from here to the API call can fail for *this* issue. Each
        // failure becomes a result and the loop goes on: `commands.md` promises
        // that one bad issue does not stop the others, and a `?` here would
        // throw away the report of everything already pushed.
        let mut asked: Option<IssueDoc> = None;
        let mut removed_links: Vec<(String, String)> = Vec::new();
        // Asked for at most once per issue: planning may need it to choose a
        // story-point field, and the screen check below always does.
        let mut edit_meta: Option<Result<Option<crate::api::ScreenMeta>>> = None;
        let prepared = (|| -> Result<Vec<Op>> {
            let mut working = engine.projector.read(&file.relative)?;
            let base_issue = crate::api::normalize::issue_from_json(&base.raw, markup, &fields)?;
            let base_doc = render_issue(
                &base_issue,
                &RenderContext {
                    markup,
                    base_url: &base_url,
                    ignored_custom: &fields.ignored,
                },
            )?
            .doc;
            crate::sync::check_identity(&row.key, &row.id, &working.frontmatter)?;
            epic_as_parent(
                engine.account.deployment,
                &base_doc.frontmatter,
                &mut working.frontmatter,
                &mut report.warnings,
            );

            // A read-only region that was edited must stop this issue before any
            // call is made, or the original markup would be silently discarded.
            //
            // The description is not the only place one can live: a comment or
            // a worklog note carries its own, and an edit inside one of those
            // went out as a success having sent the original text back, because
            // the payload is rebuilt from the store either way.
            let touched = edited_regions(&engine.state, &row.key, &base_doc, &working)?;
            let edited: Vec<String> = touched.iter().map(|(id, _)| id.clone()).collect();
            let labels: Vec<String> = touched.into_iter().map(|(_, label)| label).collect();

            let cannot = unrepresentable(&base_doc, &working);
            if !cannot.is_empty() && !args.allow_lossy {
                return Err(JiredError::lossy(format!(
                    "{}: {} cannot be sent as written: {}",
                    row.key, cannot[0].0, cannot[0].1
                ))
                .with_detail("issue", row.key.clone())
                .with_detail(
                    "reasons",
                    json!(cannot
                        .iter()
                        .map(|(t, r)| format!("{t}: {r}"))
                        .collect::<Vec<_>>()),
                )
                .with_hint(
                    "give the task item a line of its own, or pass --allow-lossy to send only \
                     the first line of it",
                ));
            }

            let foreign = foreign_regions(&engine.state, &row.key, &working)?;
            if !foreign.is_empty() {
                return Err(JiredError::usage(format!(
                    "{}: {} holds a read-only region that is not its own",
                    row.key, foreign[0].0
                ))
                .with_detail("issue", row.key.clone())
                .with_detail(
                    "regions",
                    json!(foreign.iter().map(|(_, id)| id).collect::<Vec<_>>()),
                )
                .with_hint(
                    "a region can only go back where it came from: remove its \
                     `<!--jired:raw:…-->` markers and write the text out instead",
                ));
            }

            if !edited.is_empty() {
                if !args.allow_lossy {
                    return Err(JiredError::lossy(format!(
                        "{}: a read-only region was edited and cannot be converted back",
                        row.key
                    ))
                    .with_detail("issue", row.key.clone())
                    .with_detail("regions", json!(edited))
                    .with_detail("node_types", json!(labels))
                    .with_hint(
                        "restore the region, or pass --allow-lossy to replace it with plain \
                         Markdown",
                    ));
                }
                // `--allow-lossy` says the region goes as plain Markdown, so the
                // markers come out and the file's own text is what is sent.
                // Left in, they would still resolve against the store and the
                // edit the flag was reached for would be dropped.
                unwrap_edited_regions(&mut working, &edited);
            }

            // A card dragged to another column asks for that status even
            // though the file's `status:` still says the old one, unless the
            // file was edited to say something else — which wins in `plan`.
            let mut sent = working.clone();
            if let Some(to) = moved {
                if working.frontmatter.status == base_doc.frontmatter.status {
                    sent.frontmatter.status = to.clone();
                }
            }
            let kept = working.frontmatter.link_pairs();
            removed_links = base_doc
                .frontmatter
                .link_pairs()
                .into_iter()
                .filter(|p| !kept.contains(p))
                .collect();
            asked = Some(sent);

            let raw = engine.state.raw_blocks(&row.key, "description")?;
            let base_fields = base.raw.get("fields").unwrap_or(&Value::Null);
            // With two story-point fields, the one this issue's estimate goes
            // to is the one its edit screen carries — the board's — so the
            // screen is asked before planning, and only then.
            let screen = match fields.story_points.len() > 1
                && base_doc.frontmatter.story_points != working.frontmatter.story_points
            {
                true => edit_meta
                    .get_or_insert_with(|| crate::api::block_on(client.edit_meta(&row.key)))
                    .as_ref()
                    .ok()
                    .and_then(Option::as_ref),
                false => None,
            };
            let plan_ctx = PlanContext {
                field_meta: &field_meta,
                fields: &fields,
                story_points_field: fields.story_points_field(base_fields, screen),
                checklist_field: fields.checklist_text.as_deref(),
                sprints: &sprints,
                markup,
                engine: &engine,
                args,
                max_upload,
                done_transition: done_transition.as_deref(),
            };
            plan(
                &plan_ctx,
                &base_doc,
                &working,
                &base.raw,
                &raw,
                &attachment_dir,
                moved.map(String::as_str),
                &mut link_types,
                &mut report.warnings,
            )
        })();

        let ops = match prepared {
            Ok(ops) => ops,
            Err(e) => {
                report.results.push(IssueResult::failed(&row.key, &e));
                continue;
            }
        };
        if ops.is_empty() {
            continue;
        }

        // What is about to go out in a `PUT /issue` — the field payload, and
        // the description, which travels in one too. Asked of the screen before
        // it is sent, so a field the screen does not carry is named here rather
        // than in a 400 that arrives after everything else in the push.
        let edited: Vec<&str> = ops
            .iter()
            .flat_map(|op| match &op.action {
                Action::UpdateFields(payload) => payload
                    .as_object()
                    .map(|o| o.keys().map(String::as_str).collect::<Vec<_>>())
                    .unwrap_or_default(),
                Action::UpdateDescription(_) => vec!["description"],
                _ => Vec::new(),
            })
            .collect();
        if !edited.is_empty() {
            let meta = edit_meta
                .take()
                .unwrap_or_else(|| crate::api::block_on(client.edit_meta(&row.key)));
            if let Err(e) = check_screen(&engine, &row.key, Screen::Edit, meta, edited, &field_meta)
            {
                report.results.push(IssueResult::failed(&row.key, &e));
                continue;
            }
            if args.quiet {
                if let Err(e) = quiet_edits.require(client.as_ref(), &row.key) {
                    report.results.push(IssueResult::failed(&row.key, &e));
                    continue;
                }
            }
        }
        let mut ops = ops;
        if args.quiet {
            ops.iter_mut()
                .for_each(|op| quieten(&op.action, &mut op.request));
        }

        if args.dry_run {
            report.results.push(IssueResult::ok(
                &row.key,
                ops.iter()
                    .map(|o| OpReport {
                        kind: o.kind,
                        status: OpOutcome::Planned,
                        summary: Some(o.summary.clone()),
                        request: Some(o.request.clone()),
                        error: None,
                    })
                    .collect(),
            ));
            continue;
        }

        let others: Vec<Option<String>> = ops.iter().map(|o| linked_issue(&o.action)).collect();
        match execute(
            ctx,
            &engine,
            client.as_ref(),
            &row.key,
            &base.updated,
            ops,
            args,
            &file.relative,
            markup,
            &base_url,
        ) {
            Ok(result) => {
                if result.error_kind.as_deref() == Some("conflict") {
                    report.stale.push(row.key.clone());
                }
                let touched = done_links(&others, &result.ops);
                if let Some(doc) = asked {
                    planned.insert(
                        row.key.clone(),
                        Asked {
                            doc,
                            created: false,
                            removed_links,
                        },
                    );
                }
                report.results.push(result);
                if refresh_linked(
                    ctx,
                    &engine,
                    client.as_ref(),
                    &touched,
                    &mut report.warnings,
                )? {
                    files = engine.projector.scan()?;
                }
            }
            Err(e) => report.results.push(IssueResult::failed(&row.key, &e)),
        }
    }

    report.results.sort_by(|a, b| a.key.cmp(&b.key));

    // Before the retry, which verifies what it sends against the files as the
    // re-fetch merged them; the docs held here predate that merge.
    if args.verify && !args.dry_run {
        report.verify = Some(verify(ctx, &engine, client.as_ref(), &report, &planned));
    }

    // Before the regroup below, so an issue that only went out on the retry
    // still moves the folders it belongs in. `engine` owns its handles rather
    // than borrowing `ctx`, so the retry can open its own alongside it.
    if args.refresh_stale && !args.dry_run && !report.stale.is_empty() {
        retry_stale(ctx, &mut report, args)?;
    }

    if !args.dry_run {
        refresh_parents(ctx, &engine, &mut report)?;
    }

    // After the issues, which a grant or a role has nothing to do with: a file
    // refused as stale or invalid must not keep an issue from going out.
    push_files(ctx, &engine, client.as_ref(), args, &mut report)?;
    report.summarize();

    // Work an earlier push left unfinished, for an issue this push did not
    // touch: `failed: 0` above is true of what was attempted now, and a caller
    // reading only this report would believe the queue is empty while
    // `--resume` still has something to retry. An issue in `results` already
    // tells its own story.
    for op in engine.state.pending_ops()? {
        if report
            .results
            .iter()
            .any(|r| r.key == op.issue_key || r.new_key.as_deref() == Some(&op.issue_key))
        {
            continue;
        }
        report.warnings.push(format!(
            "{}: a {} operation from an earlier push is still unfinished{} — \
             `jired push --resume` retries it",
            op.issue_key,
            op.kind,
            op.error
                .as_ref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default(),
        ));
    }

    // Grouping folders are views over base, and a push has just moved base: the
    // sprint an issue is in, the column it sits in, the parent it hangs from.
    // Rebuilding them here is what makes `sprints/<the sprint just created>`
    // appear from the push that filled it, rather than only from the next pull
    // that happens to write a file — which, after a push, is usually none.
    if !args.dry_run
        && report.results.iter().any(|r| {
            r.ops
                .iter()
                .any(|o| o.status == OpOutcome::Done && regroups(o.kind))
        })
    {
        let options = crate::sync::group::GroupOptions::from_context(ctx)?;
        match crate::sync::group::regroup(&engine, engine.projector.root(), &options) {
            Ok(groups) => {
                report.warnings.extend(groups.warnings.iter().cloned());
                report.groups = Some(groups);
            }
            Err(e) => report.warnings.push(format!(
                "cannot rebuild grouping folders: {} — `jired doctor --regroup` retries it",
                e.message
            )),
        }
    }
    Ok(report)
}

/// Every read-only region the user edited, by id and by what it is on the
/// server, across every container the issue carries.
///
/// `push` refuses the issue over this and `status` reports it, and the two have
/// to answer the same question or the file is clean right up until the push
/// that fails.
///
/// The description is checked always; a comment or a worklog only when its text
/// changed. A note nobody touched cannot have had its regions edited, and
/// checking it anyway would let some later difference in how it renders block a
/// push that has nothing to do with it.
/// What an edited text says that the AST cannot carry, with the text it is
/// in: see [`crate::convert::markdown::unrepresentable`]. Only texts that
/// changed are looked at; what jired wrote from the server is carried.
fn unrepresentable(base: &IssueDoc, working: &IssueDoc) -> Vec<(String, String)> {
    let mut texts: Vec<(String, &str)> = Vec::new();
    if working.description != base.description {
        texts.push(("the description".into(), &working.description));
    }
    for c in &working.comments {
        let changed = match &c.id {
            CommentId::Existing(id) => base.comment(id).is_none_or(|b| b.body != c.body),
            CommentId::New => true,
        };
        if changed {
            texts.push(("a comment".into(), &c.body));
        }
    }
    for w in &working.worklogs {
        let changed = match &w.id {
            WorklogId::Existing(id) => base.worklog(id).is_none_or(|b| b.body != w.body),
            WorklogId::New => true,
        };
        if changed {
            texts.push(("a worklog".into(), &w.body));
        }
    }
    texts
        .into_iter()
        .flat_map(|(name, text)| {
            crate::convert::markdown::unrepresentable(text)
                .into_iter()
                .map(move |reason| (name.clone(), reason))
        })
        .collect()
}

/// Regions a text holds that its own store does not: see
/// [`convert::unknown_regions`]. Each with the text it is in.
fn foreign_regions(
    state: &crate::store::state::StateStore,
    key: &str,
    working: &IssueDoc,
) -> Result<Vec<(String, String)>> {
    let mut texts: Vec<(String, String, &str)> = vec![(
        "the description".into(),
        "description".into(),
        working.description.as_str(),
    )];
    for c in &working.comments {
        let (name, container) = match &c.id {
            CommentId::Existing(id) => (format!("comment c-{id}"), format!("comment:{id}")),
            CommentId::New => ("a new comment".into(), String::new()),
        };
        texts.push((name, container, c.body.as_str()));
    }
    for w in &working.worklogs {
        let (name, container) = match &w.id {
            WorklogId::Existing(id) => (format!("worklog w-{id}"), format!("worklog:{id}")),
            WorklogId::New => ("a new worklog".into(), String::new()),
        };
        texts.push((name, container, w.body.as_str()));
    }
    let mut out = Vec::new();
    for (name, container, text) in texts {
        if !text.contains("<!--jired:raw:") {
            continue;
        }
        let raw = if container.is_empty() {
            Vec::new()
        } else {
            state.raw_blocks(key, &container)?
        };
        out.extend(
            convert::unknown_regions(text, &raw)
                .into_iter()
                .map(|id| (name.clone(), id)),
        );
    }
    Ok(out)
}

pub fn edited_regions(
    state: &crate::store::state::StateStore,
    key: &str,
    base: &IssueDoc,
    working: &IssueDoc,
) -> Result<Vec<(String, String)>> {
    let mut containers: Vec<(String, &str)> =
        vec![("description".into(), working.description.as_str())];
    for c in &working.comments {
        if let CommentId::Existing(id) = &c.id {
            if base.comment(id).is_some_and(|b| b.body != c.body) {
                containers.push((format!("comment:{id}"), c.body.as_str()));
            }
        }
    }
    for w in &working.worklogs {
        if let WorklogId::Existing(id) = &w.id {
            if base.worklog(id).is_some_and(|b| b.body != w.body) {
                containers.push((format!("worklog:{id}"), w.body.as_str()));
            }
        }
    }

    let mut out = Vec::new();
    for (container, text) in containers {
        let raw = state.raw_blocks(key, &container)?;
        for id in convert::edited_regions(text, &raw) {
            let label = raw
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.label.clone())
                .unwrap_or_default();
            out.push((id, label));
        }
    }
    Ok(out)
}

/// Take the markers of the edited regions out of every text the issue carries,
/// so what the file says is what gets converted.
///
/// Applied everywhere rather than only where each id was found: an id that is
/// not in a text is not in it, and looking is cheaper than tracking which
/// container each one came from.
fn unwrap_edited_regions(working: &mut IssueDoc, edited: &[String]) {
    working.description = convert::markdown::unwrap_regions(&working.description, edited);
    for c in &mut working.comments {
        c.body = convert::markdown::unwrap_regions(&c.body, edited);
    }
    for w in &mut working.worklogs {
        w.body = convert::markdown::unwrap_regions(&w.body, edited);
    }
}

/// Whether an applied op leaves the grouping folders describing where the issue
/// used to be. Everything else a push sends — a comment, a worklog, an upload —
/// changes the issue without changing where it is filed, and rebuilding the
/// tree for those would only risk discarding a card someone has dragged since.
fn regroups(kind: &str) -> bool {
    matches!(
        kind,
        "create_issue" | "move_sprint" | "transition" | "update_fields" | "rename_file"
    )
}

/// Create a locally authored `NEW-*` issue on the server.
///
/// On success the temporary key is replaced everywhere — state rows, the file
/// name and the attachment folder — so nothing keeps referring to a key that
/// never existed on the server.
/// Refuse the fields a screen does not carry, if the server described one.
///
/// Data Center only, for now. Cloud has both endpoints and both clients
/// implement them, but nothing in the tree has a recorded Cloud screen to check
/// the reading against — and a Cloud sub-task's re-parenting is an ordinary
/// `parent` field edit, so a company-managed screen that omitted `parent` while
/// the edit worked would turn a push that succeeds today into a refusal. A
/// false refusal is worse than the 400 it pre-empts. Lifting the gate is the
/// first line of this function.
fn check_screen(
    engine: &Engine,
    key: &str,
    screen: Screen,
    meta: Result<Option<crate::api::ScreenMeta>>,
    sent: Vec<&str>,
    field_meta: &BTreeMap<String, crate::api::FieldMeta>,
) -> Result<()> {
    if engine.account.deployment != crate::api::Deployment::DataCenter {
        return Ok(());
    }
    let meta = match meta {
        Ok(Some(meta)) => meta,
        // A server that describes no screen: unknown is not "no fields".
        Ok(None) => return Ok(()),
        // And a metadata call that failed is not a reason to fail the push —
        // the server's own answer to the write is still the backstop, and a
        // lookup must never turn a working push into a failing one.
        Err(e) => {
            tracing::warn!("{key}: cannot read the {screen:?} screen: {}", e.message);
            return Ok(());
        }
    };
    let names: BTreeMap<String, String> = field_meta
        .iter()
        .map(|(id, f)| (id.clone(), f.name.clone()))
        .collect();
    let refused = crate::sync::screen::refused_by_screen(&meta, sent.into_iter(), &names);
    match refused.is_empty() {
        true => Ok(()),
        false => Err(crate::sync::screen::refusal(key, screen, &refused)),
    }
}

fn create_issue(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    temp_key: &str,
    file: &str,
    args: &PushOptions,
    link_types: &mut LinkTypes<'_>,
) -> Result<(IssueResult, Vec<String>)> {
    let mut doc = engine.projector.read(file)?;
    // `create --epic` on Cloud: the epic is the parent the issue is made under.
    if engine.account.deployment == crate::api::Deployment::Cloud
        && doc.frontmatter.parent.is_none()
    {
        doc.frontmatter.parent = doc.frontmatter.epic.clone();
    }
    let project = engine
        .state
        .new_issue_project(temp_key)?
        .or_else(|| {
            ctx.resolver
                .resolve_quiet("workspace.project")
                .ok()
                .flatten()
        })
        .ok_or_else(|| {
            JiredError::missing_value(format!("{temp_key} has no project"))
                .with_hint("set workspace.project, or recreate the issue with --project")
        })?;

    for (field, values) in [
        ("fix_versions", &doc.frontmatter.fix_versions),
        ("affects_versions", &doc.frontmatter.affects_versions),
    ] {
        check_versions(&engine.state, temp_key, &project, field, &[], values)?;
    }

    let markup = engine.markup();
    let issue_type = match doc.frontmatter.issue_type.is_empty() {
        true => "Task".to_string(),
        false => doc.frontmatter.issue_type.clone(),
    };
    // Read before the payload is built rather than only to check it: on an
    // instance with two story-point fields it is the create screen that says
    // which one this project estimates with.
    let create_meta = crate::api::block_on(client.create_meta(&project, &issue_type));
    let mut fields = serde_json::Map::new();
    fields.insert("project".into(), json!({ "key": project }));
    fields.insert("summary".into(), json!(doc.frontmatter.summary));
    fields.insert("issuetype".into(), json!({ "name": issue_type }));
    if !doc.description.trim().is_empty() {
        let rich = convert::from_markdown(&doc.description, markup, &[]);
        fields.insert("description".into(), rich.to_field_value());
    }

    // Everything else the file already says, through the same mapping an update
    // uses. Building this list by hand is what lost `assignee`: it was handled
    // for updates and simply absent here, so a create sent four fields, dropped
    // the rest, and reported success.
    let field_map = engine.field_map()?;
    for name in crate::doc::frontmatter::EDITABLE {
        // Summary and type are already in, and the create call decides the
        // project rather than the file.
        if matches!(*name, "summary" | "type") {
            continue;
        }
        match issue_field(
            name,
            &doc.frontmatter,
            engine.account.deployment,
            field_map.story_points_field(
                &Value::Null,
                create_meta.as_ref().ok().and_then(Option::as_ref),
            ),
        ) {
            Mapped::Send(id, value) if worth_creating(&value) => {
                fields.insert(id, value);
            }
            Mapped::Send(_, _) | Mapped::Elsewhere => {}
            // Only worth saying when the file actually set the thing.
            Mapped::Refused(why) => {
                if doc
                    .frontmatter
                    .field(name)
                    .is_some_and(|v| worth_creating(&v))
                {
                    ctx.out
                        .warn(format!("{temp_key}: {why}; the value was not sent"));
                }
            }
        }
    }

    // A locally created issue may already carry custom fields; there is no
    // previous value to learn the shape from, so the schema decides.
    let field_meta = engine.state.field_meta_by_id()?;
    // Sprint names come from the board cache; moving between sprints needs the
    // id behind the name the file carries.
    let sprints = engine.state.sprints()?;
    for (id, value) in &doc.frontmatter.custom {
        let payload =
            crate::api::custom::expand(value, None, field_meta.get(id), engine.account.deployment);
        if !payload.is_null() {
            fields.insert(id.clone(), payload);
        }
    }

    let payload = Value::Object(fields);
    let request = json!({"method": "POST", "path": "/issue", "body": {"fields": payload}});

    // Before the create rather than after its 400: a field the create screen
    // does not carry is refused here, naming the field, where `--dry-run` shows
    // it and nothing has been sent.
    check_screen(
        engine,
        temp_key,
        Screen::Create,
        create_meta,
        payload
            .as_object()
            .map(|o| {
                o.keys()
                    // The two that choose the screen rather than sit on it.
                    .filter(|k| k.as_str() != "project" && k.as_str() != "issuetype")
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
        &field_meta,
    )?;

    // What the create call cannot carry, and so happens after it. Planned here
    // rather than after the write so `--dry-run` can show them: a plan that
    // listed only `create_issue` was how a move or a transition went unnoticed
    // until the file came back without it.
    let (follow_ups, follow_up_warnings) = follow_ups_after_create(
        &doc,
        engine.account.deployment,
        &sprints,
        field_map.checklist_text.as_deref(),
        link_types,
    )?;
    for w in &follow_up_warnings {
        ctx.out.warn(w);
    }
    // The create itself notifies whatever is asked — `POST /issue` takes no
    // `notifyUsers` — but an edit that follows it is held to the same rule as
    // any other, and checked before the issue exists rather than after.
    let mut follow_ups = follow_ups;
    if args.quiet && follow_ups.iter().any(|f| edits_issue(&f.action)) {
        QuietEdits::default().require_project(client, temp_key, &project)?;
        for f in &mut follow_ups {
            quieten(&f.action, &mut f.request);
        }
    }

    if args.dry_run {
        let mut ops = vec![OpReport {
            kind: "create_issue",
            status: OpOutcome::Planned,
            summary: Some(format!("{project}: {}", doc.frontmatter.summary)),
            request: Some(request),
            error: None,
        }];
        ops.extend(follow_ups.iter().map(|f| OpReport {
            kind: f.kind,
            status: OpOutcome::Planned,
            summary: Some(f.summary.clone()),
            request: Some(f.request.clone()),
            error: None,
        }));
        return Ok((
            IssueResult {
                key: temp_key.to_string(),
                ok: true,
                new_key: None,
                error: None,
                error_kind: None,
                hint: None,
                ops,
            },
            Vec::new(),
        ));
    }

    // A create that went out before and was never answered may have made the
    // issue: the process stopped, or the answer was lost. Creating again made a
    // second one, so the server is asked first.
    let adopted = match engine.state.unsettled_create(temp_key)? {
        Some(sent) => find_created(client, temp_key, &project, &doc.frontmatter.summary, sent)?,
        None => None,
    };
    if let Some((key, _)) = &adopted {
        ctx.out.warn(format!(
            "{temp_key}: an earlier push created it as {key} without hearing back; \
             finishing that one instead of creating another"
        ));
    }

    let created = match adopted {
        Some(found) => Ok(found),
        None => {
            engine.state.clear_ops(temp_key)?;
            let op_ids = engine
                .state
                .journal_ops(temp_key, &[("create_issue".into(), request.to_string())])?;
            let created = crate::api::block_on(client.create_issue(payload));
            match &created {
                Ok(_) => engine.state.mark_op(op_ids[0], OpStatus::Done, None)?,
                // Left `pending`: it may have been made, and the next push
                // looks before it creates.
                Err(e) if e.details["outcome"] == "unknown" => {
                    engine
                        .state
                        .mark_op(op_ids[0], OpStatus::Pending, Some(&e.message))?
                }
                Err(e) => engine
                    .state
                    .mark_op(op_ids[0], OpStatus::Failed, Some(&e.message))?,
            }
            created
        }
    };
    let (new_key, new_id) = match created {
        Ok(created) => created,
        Err(e) => {
            return Ok((
                IssueResult {
                    key: temp_key.to_string(),
                    ok: false,
                    new_key: None,
                    error: Some(e.message.clone()),
                    error_kind: Some(e.kind.as_str().to_string()),
                    hint: e.hint.clone(),
                    ops: vec![OpReport {
                        kind: "create_issue",
                        status: OpOutcome::Failed,
                        summary: None,
                        request: None,
                        error: Some(e.message.clone()),
                    }],
                },
                Vec::new(),
            ));
        }
    };
    engine.state.rekey_issue(temp_key, &new_key, &new_id)?;
    engine.state.forget_new_issue_project(temp_key)?;
    // From here the issue exists under its key, and a failure leaves a row
    // with that key, no base, and the `NEW-` file: what the next push finishes
    // (see [`finish_unsettled_creates`]), so the hint says to run it.
    let finished = finish_create(
        ctx,
        engine,
        client,
        temp_key,
        &new_key,
        &project,
        file,
        &doc,
        &follow_ups,
        !args.quiet,
    );
    finished.or_else(|e| {
        Ok((
            IssueResult {
                key: temp_key.to_string(),
                ok: false,
                new_key: Some(new_key.clone()),
                error: Some(format!("{new_key} was created, but: {}", e.message)),
                error_kind: Some(e.kind.as_str().to_string()),
                hint: Some(format!(
                    "the issue exists; run `jired push` again to finish {new_key} \
                     from its file"
                )),
                ops: vec![OpReport {
                    kind: "create_issue",
                    status: OpOutcome::Done,
                    summary: Some(format!("{project}: {}", doc.frontmatter.summary)),
                    request: None,
                    error: None,
                }],
            },
            Vec::new(),
        ))
    })
}

/// Bring in the issues an earlier push created and did not finish: the row
/// has the key Jira gave, no base, and its file is still the `NEW-` one,
/// because the re-read after the create, or a step after it, failed. Nothing
/// else lists such a row, so it went unreported, and a pull wrote the issue a
/// second file beside the first.
///
/// The file is rebuilt from the server keeping what the follow-ups own —
/// checklist, sprint, status, links — as the file has it: whichever of them
/// did reach the server match, and the rest are ordinary edits the push then
/// plans. Says whether any file was rewritten.
fn finish_unsettled_creates(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    files: &BTreeMap<String, crate::project::FoundFile>,
    wanted: &mut [String],
    link_types: &mut LinkTypes<'_>,
    report: &mut PushReport,
) -> Result<bool> {
    let base_url = engine.base_url().to_string();
    let sprints = engine.state.sprints()?;
    let field_map = engine.field_map()?;
    let mut any = false;
    for row in engine.state.issues()? {
        let Some(file) = crate::sync::unfinished_create(&row, files) else {
            continue;
        };
        let (path, temp_key) = (&file.relative, file.key.clone());
        if !wanted.is_empty() && !wanted.iter().any(|k| *k == temp_key || *k == row.key) {
            continue;
        }
        let finished = (|| -> Result<()> {
            let doc = engine.projector.read(path)?;
            let (follow_ups, _) = follow_ups_after_create(
                &doc,
                engine.account.deployment,
                &sprints,
                field_map.checklist_text.as_deref(),
                link_types,
            )?;
            let confirmed = crate::api::block_on(client.issue(&row.key))?;
            let confirmed = with_web_links(ctx, engine, client, confirmed);
            rewrite_keeping(
                engine,
                &confirmed,
                path,
                engine.markup(),
                &base_url,
                |rebuilt| {
                    for f in &follow_ups {
                        keep_unapplied(rebuilt, &doc, &f.action);
                    }
                },
            )
        })();
        match finished {
            Ok(()) => {
                any = true;
                ctx.out.warn(format!(
                    "{temp_key} was created as {} by an earlier push that did not finish; \
                     its file now has that key",
                    row.key
                ));
                for k in wanted.iter_mut().filter(|k| **k == temp_key) {
                    *k = row.key.clone();
                }
            }
            Err(e) => report.results.push(IssueResult::failed(&row.key, &e)),
        }
    }
    Ok(any)
}

/// Look for the issue an unanswered create may have made: in the project, by
/// this user, since the create went out, with the file's summary. More than
/// one is a question a person has to answer.
fn find_created(
    client: &dyn JiraApi,
    temp_key: &str,
    project: &str,
    summary: &str,
    sent: chrono::DateTime<chrono::Utc>,
) -> Result<Option<(String, String)>> {
    // Relative to the server's clock, so neither side's zone is involved;
    // the margin covers the two clocks disagreeing.
    let minutes = (chrono::Utc::now() - sent).num_minutes().max(0) + 10;
    let query = crate::api::client::SearchQuery {
        jql: format!(
            "project = \"{project}\" AND reporter = currentUser() AND created >= -{minutes}m \
             ORDER BY created DESC"
        ),
        fields: crate::api::client::FieldSet::Full,
        ..Default::default()
    };
    let page = crate::api::block_on(client.search(&query))?;
    let found: Vec<(String, String)> = page
        .issues
        .into_iter()
        .filter(|i| i.summary() == summary)
        .map(|i| (i.key, i.id))
        .collect();
    match found.len() {
        0 | 1 => Ok(found.into_iter().next()),
        _ => Err(JiredError::conflict(format!(
            "{temp_key}: an earlier push may have created it, and {} issues match",
            found.len()
        ))
        .with_detail("issue", temp_key)
        .with_detail(
            "candidates",
            json!(found.iter().map(|(k, _)| k).collect::<Vec<_>>()),
        )
        .with_hint(
            "delete the ones that should not exist in Jira, then push again; or delete \
             the file and `jired pull` the one to keep",
        )),
    }
}

/// Everything after the create call: the follow-ups, the re-read, and the
/// file rebuilt around the new key.
#[allow(clippy::too_many_arguments)]
fn finish_create(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    temp_key: &str,
    new_key: &str,
    project: &str,
    file: &str,
    doc: &IssueDoc,
    follow_ups: &[FollowUp],
    notify: bool,
) -> Result<(IssueResult, Vec<String>)> {
    let new_key = new_key.to_string();
    let markup = engine.markup();

    // The operations the create call could not carry, now that there is a key
    // to aim them at. One that fails does not stop the others — the issue
    // exists either way — and each is reported, so a `--dry-run` plan and what
    // actually happened line up op for op.
    //
    // The kind of each failure, beside its report: the result carries the
    // first, and the exit code is read off it.
    let mut failure_kinds: Vec<Option<&'static str>> = vec![None];
    let mut reports = vec![OpReport {
        kind: "create_issue",
        status: OpOutcome::Done,
        summary: Some(format!("{project}: {}", doc.frontmatter.summary)),
        request: None,
        error: None,
    }];
    for f in follow_ups {
        match perform(client, &new_key, &f.action, notify) {
            Ok(created) => {
                if let Some(id) = created {
                    record_upload(engine, &new_key, &f.action, &id)?;
                }
                failure_kinds.push(None);
                reports.push(OpReport {
                    kind: f.kind,
                    status: OpOutcome::Done,
                    summary: Some(f.summary.clone()),
                    request: None,
                    error: None,
                })
            }
            Err(e) => {
                ctx.out.warn(format!(
                    "{new_key} was created, but {}: {}",
                    f.summary, e.message
                ));
                failure_kinds.push(Some(e.kind.as_str()));
                reports.push(OpReport {
                    kind: f.kind,
                    status: OpOutcome::Failed,
                    summary: Some(f.summary.clone()),
                    request: Some(f.request.clone()),
                    error: Some(e.message.clone()),
                });
            }
        }
    }

    let confirmed = crate::api::block_on(client.issue(&new_key))?;
    // Only what the server accepted can still be on its way: a write refused
    // outright never arrives, and waiting for it is the whole wait for nothing.
    let sent = follow_ups
        .iter()
        .zip(reports.iter().skip(1))
        .filter(|(_, r)| r.status == OpOutcome::Done)
        .map(|(f, _)| &f.action);
    let confirmed = settle(ctx, client, &new_key, sent, confirmed)?;
    let confirmed = with_web_links(ctx, engine, client, confirmed);

    // The same silence a follow-up can meet: a sub-task created into a sprint
    // gets a 204 from the board and stays wherever its parent is, and a
    // checklist property nothing reads is taken just as quietly. The create
    // cannot be taken back, but a swallowed follow-up is a failure all the same,
    // treated below exactly like one the server refused out loud.
    for ((f, report), kind) in follow_ups
        .iter()
        .zip(reports.iter_mut().skip(1))
        .zip(failure_kinds.iter_mut().skip(1))
    {
        if report.status != OpOutcome::Done {
            continue;
        }
        let Some(why) = unapplied(&f.action, &confirmed) else {
            continue;
        };
        ctx.out
            .warn(format!("{new_key} was created, but {}: {why}", f.summary));
        report.status = OpOutcome::Failed;
        report.request = Some(f.request.clone());
        report.error = Some(why);
        *kind = Some("unsupported_server");
    }

    // The file is rebuilt around the key it now has, from what the server
    // holds — except for what a failed follow-up did not make true there,
    // which stays as the file said it. Rebuilt from the server alone, a
    // checklist the plugin refused came back empty, base advanced over it, and
    // `status` called the issue clean: the edit was gone with a success to
    // show for it. Kept, it is an ordinary edit to an issue that exists, which
    // `status` sees and the next push plans.
    let failed: Vec<&FollowUp> = follow_ups
        .iter()
        .zip(reports.iter().skip(1))
        .filter(|(_, r)| r.status == OpOutcome::Failed)
        .map(|(f, _)| f)
        .collect();
    let base_url = engine.base_url().to_string();
    rewrite_keeping(engine, &confirmed, file, markup, &base_url, |rebuilt| {
        for f in &failed {
            keep_unapplied(rebuilt, doc, &f.action);
        }
    })?;
    engine.state.clear_ops(&new_key)?;

    // The create's report lists the create first and the follow-ups after it.
    let others: Vec<Option<String>> = follow_ups.iter().map(|f| linked_issue(&f.action)).collect();
    let touched = done_links(&others, &reports[1..]);

    if failed.is_empty() {
        return Ok((
            IssueResult {
                key: temp_key.to_string(),
                ok: true,
                new_key: Some(new_key),
                error: None,
                error_kind: None,
                hint: None,
                ops: reports,
            },
            touched,
        ));
    }

    // Journaled under the real key, the way a failed update is: `pending_ops`
    // lists them and `push --resume` retries them, re-planned from the file.
    let rows: Vec<(String, String)> = failed
        .iter()
        .map(|f| (f.kind.to_string(), f.request.to_string()))
        .collect();
    let ids = engine.state.journal_ops(&new_key, &rows)?;
    let errors = reports
        .iter()
        .skip(1)
        .filter(|r| r.status == OpOutcome::Failed);
    for (id, report) in ids.iter().zip(errors) {
        engine
            .state
            .mark_op(*id, OpStatus::Failed, report.error.as_deref())?;
    }
    let reasons: Vec<String> = reports
        .iter()
        .filter(|r| r.status == OpOutcome::Failed)
        .map(|r| {
            format!(
                "{}: {}",
                r.summary.as_deref().unwrap_or(r.kind),
                r.error.as_deref().unwrap_or("failed")
            )
        })
        .collect();
    let result = IssueResult {
        key: temp_key.to_string(),
        ok: false,
        new_key: Some(new_key.clone()),
        error: Some(format!(
            "{new_key} was created, but not all of it: {}",
            reasons.join("; ")
        )),
        error_kind: failure_kinds
            .into_iter()
            .flatten()
            .next()
            .map(str::to_string),
        hint: Some(format!(
            "the issue exists, and what did not reach it is still in its file; \
             fix the cause, then `jired push --resume` (or `jired push {new_key}`)"
        )),
        ops: reports,
    };
    Ok((result, touched))
}

/// Put back into a freshly created issue's file the part of it a failed
/// follow-up did not make true on the server.
///
/// Each follow-up owns one part of the file, so the part is taken whole from
/// what the file said before the push: a link that did go out is in both, and
/// only the one that did not comes out as a difference.
fn keep_unapplied(rebuilt: &mut IssueDoc, original: &IssueDoc, action: &Action) {
    match action {
        // A follow-up's field update is only ever the checklist's.
        Action::SetChecklist { .. } | Action::UpdateFields(_) => {
            rebuilt.checklist = original.checklist.clone();
        }
        Action::MoveSprint { .. } => {
            rebuilt.frontmatter.sprint = original.frontmatter.sprint.clone();
        }
        Action::Transition { .. } => {
            rebuilt.frontmatter.status = original.frontmatter.status.clone();
        }
        Action::CreateLink { .. } | Action::CreateRemoteLink { .. } => {
            rebuilt.frontmatter.links = original.frontmatter.links.clone();
        }
        _ => {}
    }
}

/// Check a worklog's duration before it can cost an API call.
///
/// A duration Jira would reject fails the whole push otherwise, taking the
/// field edits planned alongside it down as well; reporting it here leaves the
/// rest of the issue to go out and the entry in the file to be corrected.
fn validate_duration<'a>(
    w: &'a WorklogEntry,
    key: &str,
    warnings: &mut Vec<String>,
) -> Option<&'a str> {
    if crate::doc::parse_duration(&w.time_spent).is_some() {
        return Some(&w.time_spent);
    }
    warnings.push(format!(
        "{key}: `{}` is not a length of time, so that worklog was not sent — \
         write it as `2h 30m`, in weeks, days, hours or minutes",
        w.time_spent
    ));
    None
}

fn worklog_input(
    w: &WorklogEntry,
    time_spent: &str,
    markup: Markup,
    raw: &[crate::convert::ast::RawBlock],
) -> WorklogInput {
    WorklogInput {
        time_spent: time_spent.to_string(),
        // An entry with no start time is one written just now; leaving it out
        // lets the server date it rather than guessing a time here.
        started: crate::api::model::parse_local_timestamp(&w.started),
        comment: if w.body.trim().is_empty() {
            RichText::Empty
        } else {
            convert::from_markdown(&w.body, markup, raw)
        },
    }
}

fn summarize_worklog(w: &WorklogEntry) -> String {
    match first_line(&w.body) {
        note if note.is_empty() => w.time_spent.clone(),
        note => format!("{} — {note}", w.time_spent),
    }
}

/// The sprint id to move into, `None` for the backlog, or the names this
/// workspace does know when the one asked for is not among them.
fn sprint_target(
    wanted: Option<&str>,
    sprints: &[crate::store::state::SprintRow],
) -> std::result::Result<Option<String>, Vec<String>> {
    let Some(name) = wanted.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    // An open sprint wins over a closed one of the same name: sprint names
    // repeat, and nobody means the finished one.
    let mut candidates: Vec<&crate::store::state::SprintRow> = sprints
        .iter()
        .filter(|s| s.name.eq_ignore_ascii_case(name))
        .collect();
    candidates.sort_by_key(|s| s.state.rank());
    match candidates.first() {
        Some(sprint) => Ok(Some(sprint.id.clone())),
        None => Err(sprints
            .iter()
            .filter(|s| !s.state.is_closed())
            .map(|s| s.name.clone())
            .collect()),
    }
}

/// A `sprint:` entry no board in this workspace has, refused at plan time.
///
/// Refused rather than warned about: the warning scrolled past while the push
/// reported success, and a new issue created with `--sprint 17` landed in the
/// backlog with nothing in the exit code to say so.
fn unknown_sprint(key: &str, name: &str, known: &[String]) -> JiredError {
    JiredError::usage(format!(
        "{key}: `{name}` is not a sprint this workspace knows"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("sprint", name.to_string())
    .with_detail("known", json!(known))
    .with_hint(match known.is_empty() {
        true => "run `jired fetch` to pick up the boards and their sprints".to_string(),
        false => format!("one of: {}", known.join(", ")),
    })
}

/// Plan the custom-field half of an update.
///
/// Comparison is done on the simplified form of both sides, so a file written
/// before jired started collapsing these values does not read as an edit; and
/// what goes out is rebuilt from the shape the server last sent.
#[allow(clippy::too_many_arguments)]
fn plan_custom_fields(
    bf: &crate::doc::Frontmatter,
    wf: &crate::doc::Frontmatter,
    base_raw: &Value,
    field_meta: &std::collections::BTreeMap<String, crate::api::FieldMeta>,
    field_map: &crate::api::normalize::FieldMap,
    engine: &Engine,
    fields: &mut serde_json::Map<String, Value>,
    warnings: &mut Vec<String>,
) {
    let deployment = engine.account.deployment;
    let raw_of = |id: &str| base_raw.get("fields").and_then(|f| f.get(id));

    let ignored = &field_map.ignored;
    for (id, value) in &wf.custom {
        // A field with a home of its own — a story-point field, the sprint —
        // is written from there. A copy left under `custom:` by a jired that
        // bound the other story-point field went out beside it, and clearing
        // one while setting the other emptied the board's estimate.
        if field_map.is_well_known(id) {
            warnings.push(format!(
                "{}: `{id}` is written through its own frontmatter field, not \
                 `custom:`, and was not pushed — run `jired doctor` to take it \
                 out of the file",
                bf.key
            ));
            continue;
        }
        // An ignored field is missing from base, so every push would otherwise
        // read the file's leftover copy as a new value and send it back.
        if ignored.contains(id) {
            warnings.push(format!(
                "{}: `{id}` is not kept in issue files (Jira computes it, or \
                 ignored_custom_fields names it) and was not pushed — run \
                 `jired doctor` to take it out of the file",
                bf.key
            ));
            continue;
        }
        let before = bf.custom.get(id).map(crate::api::custom::simplify);
        if before.as_ref() == Some(&crate::api::custom::simplify(value)) {
            continue;
        }
        fields.insert(
            id.clone(),
            crate::api::custom::expand(value, raw_of(id), field_meta.get(id), deployment),
        );
    }

    // Deleting the entry is how a file says "clear this field"; leaving the
    // server value in place would make the file lie about the issue.
    for id in bf.custom.keys() {
        if !wf.custom.contains_key(id) && !ignored.contains(id) && !field_map.is_well_known(id) {
            fields.insert(id.clone(), Value::Null);
        }
    }
}

/// Re-fetch the issues refused as stale and push again the ones that still
/// merge cleanly.
///
/// "Still merges" is the right test for "the staleness does not touch what I am
/// sending", and it is a test that already exists: a three-way merge conflicts
/// exactly when the incoming change and the local one touch the same field. A
/// worklog somebody logged while you were working has nothing to do with the
/// labels you are sending, and dropping the whole issue over it is stricter
/// than it needs to be — but a priority they changed under a priority you
/// changed is a real conflict and stays refused.
///
/// The recovery this replaces was three commands and a full pull of every issue
/// in the workspace to send one label.
fn retry_stale(ctx: &mut Context, report: &mut PushReport, args: &PushOptions) -> Result<()> {
    let stale = report.stale.clone();
    ctx.out.say(format!(
        "re-fetching {} issue(s) the server had moved on from",
        stale.len()
    ));

    let pull_args = crate::sync::pull::PullOptions {
        // Abort, deliberately: a conflicting issue must be left exactly as a
        // plain push would leave it, not merged with markers behind the user's
        // back in the middle of a push they did not ask to be interactive.
        strategy: crate::sync::pull::Strategy::Abort,
        ..Default::default()
    };
    let pulled = match crate::sync::pull::run_scoped(ctx, &pull_args, Some(&stale)) {
        Ok(pulled) => pulled,
        // A failed re-fetch leaves every stale issue stale, which is where they
        // already were: worth saying, not worth failing the push that worked.
        Err(e) => {
            report.warnings.push(format!(
                "could not re-fetch the stale issues: {}",
                e.message
            ));
            return Ok(());
        }
    };

    let conflicted: std::collections::BTreeSet<&str> =
        pulled.conflicts.iter().map(|c| c.key.as_str()).collect();
    let retryable: Vec<String> = stale
        .iter()
        .filter(|k| !conflicted.contains(k.as_str()))
        .cloned()
        .collect();
    for key in &stale {
        if conflicted.contains(key.as_str()) {
            report.warnings.push(format!(
                "{key}: the incoming change touches a field you changed, so it was not retried"
            ));
        }
    }
    if retryable.is_empty() {
        return Ok(());
    }

    // `refresh_stale` off, so a second round of staleness reports rather than
    // looping: an issue that goes stale twice in one push is a signal, not
    // something to keep chasing.
    // The scheme went out with the first round, if it was to go at all.
    let retry = PushOptions {
        issues: retryable.clone(),
        refresh_stale: false,
        scheme: FilePush::Skip,
        roles: FilePush::Skip,
        screens: FilePush::Skip,
        ..args.clone()
    };
    let second = run(ctx, &retry)?;

    // The retried issues replace their stale results; everything else stands.
    let retried: std::collections::BTreeSet<&str> =
        second.results.iter().map(|r| r.key.as_str()).collect();
    report.results.retain(|r| !retried.contains(r.key.as_str()));
    report.results.extend(second.results);
    report.results.sort_by(|a, b| a.key.cmp(&b.key));
    report.stale = second.stale;
    report.warnings.extend(second.warnings);
    if let (Some(found), Some(more)) = (&mut report.verify, second.verify) {
        found.extend(more);
    }
    if second.groups.is_some() {
        report.groups = second.groups;
    }
    Ok(())
}

/// Rewrite the files of parents whose sub-tasks this push created, moved,
/// renamed or resolved.
///
/// Jira does not move a parent's `updated` for any of that, so the parent is
/// not something a later incremental pull would bring back either: without
/// this, `## Children` waited for somebody to edit the parent itself. The write
/// goes through `pull`, scoped and offline, so a parent with edits of its own
/// is merged rather than overwritten — and, under `Abort` as in
/// [`retry_stale`], left alone when the merge would conflict.
fn refresh_parents(ctx: &mut Context, engine: &Engine, report: &mut PushReport) -> Result<()> {
    let parents: Vec<String> = engine
        .state
        .reconcile_subtasks()?
        .into_iter()
        .filter(|key| {
            // Only a file that already exists: one never pulled is the next
            // pull's to write, not a side effect of pushing something else.
            matches!(engine.state.issue(key), Ok(Some(row)) if row.base.is_some())
        })
        .collect();
    if parents.is_empty() {
        return Ok(());
    }
    let pull_args = crate::sync::pull::PullOptions {
        no_fetch: true,
        strategy: crate::sync::pull::Strategy::Abort,
        ..Default::default()
    };
    let mut pending = parents;
    // Twice at most: `Abort` writes nothing when anything conflicts, so the
    // second round is the parents that would have merged cleanly.
    for _ in 0..2 {
        let pulled = match crate::sync::pull::run_scoped(ctx, &pull_args, Some(&pending)) {
            Ok(pulled) => pulled,
            Err(e) => {
                report.warnings.push(format!(
                    "could not rewrite {} after its sub-tasks changed: {} — \
                     `jired pull` retries it",
                    pending.join(", "),
                    e.message
                ));
                break;
            }
        };
        if pulled.conflicts.is_empty() {
            break;
        }
        for c in &pulled.conflicts {
            report.warnings.push(format!(
                "{}: its sub-tasks changed, but the file has edits that conflict with what \
                 the server holds, so it was not rewritten — `jired pull --strategy merge` \
                 writes conflict markers",
                c.key
            ));
        }
        pending.retain(|k| !pulled.conflicts.iter().any(|c| &c.key == k));
        if pending.is_empty() {
            break;
        }
    }
    Ok(())
}

/// The other issue a link operation changes, if the action is one.
fn linked_issue(action: &Action) -> Option<String> {
    match action {
        Action::CreateLink { other_key, .. } | Action::DeleteLink { other_key, .. } => {
            Some(other_key.clone())
        }
        _ => None,
    }
}

/// The other ends of the link operations that went through, `others` lined up
/// with `reports` op for op.
fn done_links(others: &[Option<String>], reports: &[OpReport]) -> Vec<String> {
    let mut keys: Vec<String> = others
        .iter()
        .zip(reports)
        .filter(|(_, r)| r.status == OpOutcome::Done)
        .filter_map(|(other, _)| other.clone())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// What one issue's file asked of a push, for `--verify` to hold the server to.
struct Asked {
    /// The file as it was sent.
    doc: IssueDoc,
    /// Created by this push, so held only to what its file set.
    created: bool,
    /// The links the file removed: what "asked for" means of a link besides
    /// adding one.
    removed_links: Vec<(String, String)>,
}

/// `--verify`: read every issue this push changed back from the server and
/// name each field that is not what its file asked for.
///
/// Read again rather than taken from the re-read each push already makes: that
/// one is minutes old by the end of a long push, and a plugin or an automation
/// rule that undoes a write does it after the write. An issue refused as stale
/// sent nothing, and one whose every op failed is already reported as failed;
/// neither has anything to verify.
fn verify(
    ctx: &Context,
    engine: &Engine,
    client: &dyn JiraApi,
    report: &PushReport,
    planned: &BTreeMap<String, Asked>,
) -> Vec<Mismatch> {
    let mut found = Vec::new();
    let field_map = engine.field_map().unwrap_or_default();
    let ignored = field_map.ignored.clone();
    let base_url = engine.base_url().to_string();
    for result in &report.results {
        if report.stale.contains(&result.key)
            || !result.ops.iter().any(|o| o.status == OpOutcome::Done)
        {
            continue;
        }
        let key = result.new_key.as_ref().unwrap_or(&result.key);
        let Some(Asked {
            doc: asked,
            created,
            removed_links: removed,
        }) = planned.get(key)
        else {
            continue;
        };
        let issue = match crate::api::block_on(client.issue(key)) {
            Ok(issue) => with_web_links(ctx, engine, client, issue),
            Err(e) => {
                ctx.out.warn(format!(
                    "{key}: cannot read it back to verify: {}",
                    e.message
                ));
                continue;
            }
        };
        let rendered = render_issue(
            &issue,
            &RenderContext {
                markup: engine.markup(),
                base_url: &base_url,
                ignored_custom: &ignored,
            },
        );
        let server = match rendered {
            Ok(r) => r.doc,
            Err(e) => {
                ctx.out.warn(format!(
                    "{key}: cannot read it back to verify: {}",
                    e.message
                ));
                continue;
            }
        };
        for (field, expected, actual) in differences(
            asked,
            &server,
            *created,
            removed,
            &field_map,
            engine.account.deployment == crate::api::Deployment::Cloud,
        ) {
            found.push(Mismatch {
                key: key.clone(),
                field,
                expected,
                actual,
            });
        }
    }
    found
}

/// Every editable part of `asked` that `server` does not hold, as
/// `(field, expected, actual)`.
///
/// Compared the way each field means, not byte for byte: links and the list
/// fields as sets, the sprint as the one the issue is in now (the rest of the
/// list is history no write can change), a user by account id, names without
/// regard to case. A created issue is held only to what its file set: a blank
/// status or priority means "whatever the server starts it on".
///
/// Links are held to the change and not to equality: each link the file has
/// must be there and each one it removed must be gone. Anything more is a link
/// another issue made — in a chain pushed together, every issue but the last
/// gains the inverse of the next one's link — and calling that a failure made
/// a correct push exit 10.
fn differences(
    asked: &IssueDoc,
    server: &IssueDoc,
    created: bool,
    removed: &[(String, String)],
    field_map: &crate::api::normalize::FieldMap,
    cloud: bool,
) -> Vec<(String, Value, Value)> {
    let (a, s) = (&asked.frontmatter, &server.frontmatter);
    let mut out = Vec::new();
    let blank = |v: &Value| match v {
        Value::Null => true,
        Value::String(t) => t.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    };
    for name in crate::doc::frontmatter::EDITABLE {
        if *name == "custom" {
            continue;
        }
        let (Some(want), Some(have)) = (a.field(name), s.field(name)) else {
            continue;
        };
        if created && blank(&want) {
            continue;
        }
        // On Cloud the epic is read off the parent, so a parent set to an
        // epic brings one the file never named, and a parent cleared takes
        // it away; the parent itself is what was sent, and checked.
        if cloud
            && *name == "epic"
            && a.parent == s.parent
            && (s.epic.is_none() || s.epic == s.parent)
        {
            continue;
        }
        if *name == "links" {
            let have_pairs = s.link_pairs();
            let missing = a.link_pairs().iter().any(|p| !have_pairs.contains(p));
            let lingering = removed.iter().any(|p| have_pairs.contains(p));
            if missing || lingering {
                out.push((name.to_string(), want, have));
            }
            continue;
        }
        if !same_value(name, &want, &have) {
            out.push((name.to_string(), want, have));
        }
    }
    for (id, want) in &a.custom {
        if field_map.ignored.contains(id) {
            continue;
        }
        // `--set customfield_…=3` naming a story-point field: the server's
        // copy comes back as `story_points`, never under `custom:`, so that
        // is where it is looked for.
        let have = match field_map.story_points.contains(id) {
            true => json!(s.story_points),
            false => s.custom.get(id).cloned().unwrap_or(Value::Null),
        };
        let want = crate::api::custom::simplify(want);
        if created && blank(&want) {
            continue;
        }
        let have_simple = crate::api::custom::simplify(&have);
        if canonical(&want) != canonical(&have_simple) {
            out.push((format!("custom.{id}"), want, have));
        }
    }
    // Compared as documents, not as text: the file is the user's spelling and
    // the read-back is the renderer's, and Markdown has more than one for the
    // same thing — `~x~` and `~~x~~`, `_x_` and `*x*`, a wrapped line and an
    // unwrapped one. Compared as text, a description the server held exactly
    // as asked failed verify with exit 10.
    let meaning =
        |t: &str| crate::convert::markdown::parse(t, &crate::convert::ast::RawStore::new());
    if !(created && asked.description.trim().is_empty())
        && meaning(&asked.description) != meaning(&server.description)
    {
        out.push((
            "description".into(),
            json!(asked.description.trim()),
            json!(server.description.trim()),
        ));
    }
    let checklist = |d: &IssueDoc| {
        crate::api::checklist::to_text(&d.checklist, crate::api::checklist::NOTE)
            .map(|t| crate::api::checklist::normalized(&t))
            .unwrap_or_else(|_| format!("{:?}", d.checklist))
    };
    if !(created && asked.checklist.is_empty()) && checklist(asked) != checklist(server) {
        out.push((
            "checklist".into(),
            json!(checklist(asked)),
            json!(checklist(server)),
        ));
    }
    out
}

/// On Cloud an issue's epic is its parent: there is no Epic Link to write, and
/// `epic:` is read off the parent when the parent is an epic. So an edit to
/// `epic:` alone is an edit to `parent:`, which is how it is sent. Before
/// this it was warned about as something jired cannot send, with a hint to set
/// it in Jira — where it is simply the parent (live run F-017). Both edited to
/// different issues is one field asked two things; the parent wins, and says so.
fn epic_as_parent(
    deployment: crate::api::Deployment,
    base: &crate::doc::Frontmatter,
    working: &mut crate::doc::Frontmatter,
    warnings: &mut Vec<String>,
) {
    if deployment != crate::api::Deployment::Cloud || working.epic == base.epic {
        return;
    }
    // A parent that is not the epic is a sub-task's story: the epic is that
    // story's, and moving the sub-task under the epic is not what was asked.
    if base.parent.is_some() && base.parent != base.epic {
        warnings.push(format!(
            "{}: its parent {} is not an epic, so its epic is the parent's; `epic` was \
             not sent",
            base.key,
            base.parent.as_deref().unwrap_or("")
        ));
        return;
    }
    if working.parent == base.parent {
        working.parent = working.epic.clone();
    } else if working.parent != working.epic {
        warnings.push(format!(
            "{}: on Cloud the epic is the parent, and both were edited; `parent: {}` \
             was sent",
            base.key,
            working.parent.as_deref().unwrap_or("")
        ));
    }
}

/// A custom value reduced to what it says, for verify to compare.
///
/// The server's copy is the same value in another spelling, and comparing
/// spellings failed correct pushes with exit 10 (live run F-016): a datetime
/// comes back as the same instant in the profile's zone and to the
/// millisecond, an option — a cascading select's parent and child — with the
/// `self` and `id` it was given, and a number YAML read as `3` as Jira's `3.0`.
fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| !matches!(k.as_str(), "self" | "id"))
                .map(|(k, v)| (k.clone(), canonical(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        Value::String(s) if crate::value::names_a_zone(s) => crate::value::parse_timestamp(s)
            .map(|at| json!(crate::api::model::format_timestamp(&at)))
            .unwrap_or_else(|| v.clone()),
        Value::Number(n) => n.as_f64().map(|f| json!(f)).unwrap_or_else(|| v.clone()),
        other => other.clone(),
    }
}

/// Whether two values of the frontmatter field `name` say the same thing.
fn same_value(name: &str, want: &Value, have: &Value) -> bool {
    let text = |v: &Value| -> String {
        match v {
            Value::Null => String::new(),
            Value::String(s) => s.trim().to_lowercase(),
            other => other.to_string().to_lowercase(),
        }
    };
    let set = |v: &Value| -> Vec<String> {
        let mut items: Vec<String> = v
            .as_array()
            .map(|a| a.iter().map(text).collect())
            .unwrap_or_default();
        items.sort();
        items.dedup();
        items
    };
    // `@[Name](id)` names a person by the id; the display name can change.
    let user = |v: &Value| -> String {
        let t = text(v);
        match (t.rfind("]("), t.ends_with(')')) {
            (Some(at), true) => t[at + 2..t.len() - 1].to_string(),
            _ => t,
        }
    };
    match name {
        "labels" | "components" | "fix_versions" | "affects_versions" | "links" => {
            set(want) == set(have)
        }
        "sprint" => {
            let last = |v: &Value| v.as_array().and_then(|a| a.last()).map(text);
            last(want) == last(have)
        }
        "assignee" => user(want) == user(have),
        "story_points" => want.as_f64() == have.as_f64(),
        _ => text(want) == text(have),
    }
}

/// `issue`, re-read after a push, with its web links: they are not in the
/// issue payload, and a file rebuilt from it alone would lose every one and
/// call that the server's doing.
///
/// A read that fails carries the last snapshot's instead, and says so. The
/// writes have already happened; failing the push over a read of the links
/// would report as failed something that went through.
fn with_web_links(
    ctx: &Context,
    engine: &Engine,
    client: &dyn JiraApi,
    mut issue: RemoteIssue,
) -> RemoteIssue {
    match crate::api::block_on(client.remote_links(&issue.key)) {
        Ok(links) => crate::api::normalize::set_remote_links(&mut issue, links),
        Err(e) => {
            ctx.out.warn(format!(
                "{}: cannot read its web links back: {} — the last ones seen are kept",
                issue.key, e.message
            ));
            if let Ok(Some(row)) = engine.state.issue(&issue.key) {
                if let Some(previous) = row.remote.map(|r| r.raw).or(row.base.map(|b| b.raw)) {
                    crate::api::normalize::carry_remote_links(&mut issue, &previous);
                }
            }
        }
    }
    issue
}

/// Bring the other end of a link this push just made or removed level with the
/// server, merging it into its file. Reports whether anything was rewritten.
///
/// Jira records a link on both issues and moves both `updated` stamps, so the
/// other end is stale from that moment. Left alone, the next issue in the same
/// push — `B` in `A blocks B`, `B blocks C` — was refused as stale over a
/// change this push had made itself, and the pull that followed met the
/// inverse link as somebody else's edit. The merge goes through `pull`, scoped
/// and under `Abort` as in [`refresh_parents`], so a file whose own edits
/// conflict with the server is left for the user rather than merged behind
/// their back; links themselves merge as a set and never conflict.
fn refresh_linked(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    keys: &[String],
    warnings: &mut Vec<String>,
) -> Result<bool> {
    // Only an issue this workspace already has a file for: one it has never
    // pulled is the next pull's to write, not a side effect of this push.
    let mut pending = Vec::new();
    for key in keys {
        if !matches!(engine.state.issue(key), Ok(Some(row)) if row.base.is_some()) {
            continue;
        }
        match crate::api::block_on(client.issue(key)) {
            Ok(mut issue) => {
                // An issue link does not touch the other end's web links, so
                // the ones it last had are still the ones it has.
                if let Some(previous) = engine.state.issue(key)?.and_then(|row| row.remote) {
                    crate::api::normalize::carry_remote_links(&mut issue, &previous.raw);
                }
                engine.state.upsert_remote(&issue)?;
                pending.push(key.clone());
            }
            Err(e) => warnings.push(format!(
                "{key}: could not re-read it after linking it: {} — `jired pull {key}` does",
                e.message
            )),
        }
    }
    if pending.is_empty() {
        return Ok(false);
    }
    let pull_args = crate::sync::pull::PullOptions {
        no_fetch: true,
        strategy: crate::sync::pull::Strategy::Abort,
        ..Default::default()
    };
    let mut wrote = false;
    // Twice at most, as in `refresh_parents`: `Abort` writes nothing when any
    // one conflicts, so the second round is the ones that merge cleanly.
    for _ in 0..2 {
        let pulled = match crate::sync::pull::run_scoped(ctx, &pull_args, Some(&pending)) {
            Ok(pulled) => pulled,
            Err(e) => {
                warnings.push(format!(
                    "could not merge the new links into {}: {} — `jired pull` does",
                    pending.join(", "),
                    e.message
                ));
                break;
            }
        };
        wrote |= !pulled.updated.is_empty() || !pulled.renamed.is_empty();
        if pulled.conflicts.is_empty() {
            break;
        }
        for c in &pulled.conflicts {
            warnings.push(format!(
                "{}: the link reached it on the server, but the file has edits that conflict \
                 with what the server holds, so it was not rewritten — `jired pull --strategy \
                 merge` writes conflict markers",
                c.key
            ));
        }
        pending.retain(|k| !pulled.conflicts.iter().any(|c| &c.key == k));
        if pending.is_empty() {
            break;
        }
    }
    Ok(wrote)
}

/// An operation the create call cannot carry, to run once the issue has a key.
struct FollowUp {
    kind: &'static str,
    summary: String,
    request: Value,
    action: Action,
}

/// What has to happen after a create, because the create call cannot do it.
///
/// The sprint is a board move — the Sprint field is read-only on most instances
/// — and a status the workflow does not start in is a transition. Both are
/// worked out before the write rather than after it, so `--dry-run` can show
/// them: a plan listing `create_issue` alone was how the rest of a file went
/// unnoticed until it came back missing.
fn follow_ups_after_create(
    doc: &IssueDoc,
    deployment: crate::api::Deployment,
    sprints: &[crate::store::state::SprintRow],
    checklist_field: Option<&str>,
    link_types: &mut LinkTypes<'_>,
) -> Result<(Vec<FollowUp>, Vec<String>)> {
    let mut out = Vec::new();
    let mut warnings = Vec::new();

    // The checklist belongs to a plugin, and a plugin's field is not on the
    // create screen of an instance that has not put it there — which would
    // refuse the whole create rather than the checklist. An update of its own,
    // once the issue exists, is what the plugin's own UI does too.
    //
    // Nor is it on every edit screen, and there is no asking: the edit screen
    // is described per issue, and before the create there is no issue to ask
    // about. Data Center sidesteps the question — its write is the plugin's
    // property, which no screen governs — and Cloud's screens are not checked
    // at all (see `check_screen`), so nothing planned here is a field the edit
    // screen could refuse.
    if !doc.checklist.is_empty() {
        match checklist_field {
            Some(id) => {
                match crate::api::checklist::to_text(&doc.checklist, crate::api::checklist::NOTE) {
                    Ok(text) => match checklist_write(deployment, id, text) {
                        ChecklistWrite::Field(id, value) => {
                            let summary = format!(
                                "checklist ({} lines)",
                                value.as_str().unwrap_or_default().lines().count()
                            );
                            let payload = json!({ id: value });
                            out.push(FollowUp {
                                kind: "update_fields",
                                summary,
                                request: json!({"method": "PUT", "path": "/issue/{key}",
                                                "body": {"fields": payload}}),
                                action: Action::UpdateFields(payload),
                            });
                        }
                        ChecklistWrite::Property(op) => out.push(FollowUp {
                            kind: op.kind,
                            summary: op.summary,
                            request: op.request,
                            action: op.action,
                        }),
                    },
                    Err(why) => {
                        warnings.push(format!("the Checklist section was not sent because {why}"))
                    }
                }
            }
            None => warnings.push(
                "this instance exposes no checklist field jired can write, so the \
                 Checklist section was not sent — set `checklist.field` to the \
                 plugin's text field if it has one"
                    .to_string(),
            ),
        }
    }

    if let Some(name) = doc.frontmatter.sprint.last() {
        match sprint_target(Some(name), sprints) {
            Ok(target) => {
                let path = match &target {
                    Some(id) => format!("/rest/agile/1.0/sprint/{id}/issue"),
                    None => "/rest/agile/1.0/backlog/issue".to_string(),
                };
                out.push(FollowUp {
                    kind: "move_sprint",
                    summary: format!("the backlog → {name}"),
                    request: json!({"method": "POST", "path": path,
                                    "body": {"issues": ["{key}"]}}),
                    action: Action::MoveSprint {
                        // Not `name` itself: a blank `sprint:` entry resolves to
                        // the backlog, and the check has to expect what the call
                        // is actually making happen.
                        to: target.as_ref().map(|_| name.clone()),
                        sprint: target,
                        from: None,
                    },
                });
            }
            Err(known) => return Err(unknown_sprint(&doc.frontmatter.key, name, &known)),
        }
    }

    // An empty status is the usual case — `create` writes one — and means
    // "wherever the workflow starts".
    let status = doc.frontmatter.status.trim();
    if !status.is_empty() {
        out.push(FollowUp {
            kind: "transition",
            summary: format!("→ {status}"),
            request: json!({"method": "POST", "path": "/issue/{key}/transitions",
                            "body": {"to": status}}),
            action: Action::Transition {
                to_status: status.to_string(),
            },
        });
    }

    // The create call has no field for links, so each `links:` line is a call
    // of its own, aimed at the key the create hands back. Resolved here,
    // before anything is sent, so an unknown direction refuses the issue with
    // the edit still on screen rather than after the create has happened.
    for (url, title) in doc.frontmatter.web_links() {
        out.push(FollowUp {
            kind: "create_remote_link",
            summary: crate::doc::frontmatter::web_value(&url, &title),
            request: json!({"method": "POST", "path": "/issue/{key}/remotelink",
                            "body": crate::api::rest::remote_link_body(&url, &title)}),
            action: Action::CreateRemoteLink { url, title },
        });
    }
    for (direction, other) in doc.frontmatter.issue_link_pairs() {
        let (type_name, self_is_inward) =
            resolved_link(&doc.frontmatter.key, &direction, link_types.get()?)?;
        let (inward, outward) = link_ends("{key}", &other, self_is_inward);
        out.push(FollowUp {
            kind: "create_link",
            summary: format!("{direction} {other}"),
            request: json!({"method": "POST", "path": "/issueLink",
                            "body": {"type": {"name": type_name},
                                     "inwardIssue": {"key": inward},
                                     "outwardIssue": {"key": outward}}}),
            action: Action::CreateLink {
                type_name,
                other_key: other,
                self_is_inward,
            },
        });
    }
    Ok((out, warnings))
}

/// The instance's link types, fetched once per push and only when a `links:`
/// line actually changed. Most pushes carry none, and a request on every one
/// would be paid by everybody for a field few touch.
struct LinkTypes<'a> {
    client: &'a dyn JiraApi,
    cached: Option<Vec<crate::api::IssueLinkType>>,
}

impl LinkTypes<'_> {
    fn get(&mut self) -> Result<&[crate::api::IssueLinkType]> {
        if self.cached.is_none() {
            self.cached = Some(crate::api::block_on(self.client.link_types())?);
        }
        Ok(self.cached.as_deref().expect("just filled"))
    }
}

/// Resolve the direction a `links:` line spells — `is blocked by` — into the
/// type's registered name and which side this issue is on, or refuse with the
/// directions this Jira does offer (exit 2, at plan time, so `--dry-run` shows
/// it and nothing has been sent).
fn resolved_link(
    key: &str,
    direction: &str,
    types: &[crate::api::IssueLinkType],
) -> Result<(String, bool)> {
    // The outward reading first; when both match the type is symmetric —
    // `relates to` both ways — and the sides are interchangeable anyway.
    for t in types {
        if t.outward.eq_ignore_ascii_case(direction) {
            return Ok((t.name.clone(), true));
        }
    }
    for t in types {
        if t.inward.eq_ignore_ascii_case(direction) {
            return Ok((t.name.clone(), false));
        }
    }
    let mut known: Vec<String> = types
        .iter()
        .flat_map(|t| [t.outward.clone(), t.inward.clone()])
        .collect();
    known.sort();
    known.dedup();
    Err(JiredError::usage(format!(
        "{key}: `{direction}` is not a link direction this Jira knows"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("direction", direction.to_string())
    .with_detail("known", json!(known))
    .with_hint(match known.is_empty() {
        true => "the server offered no link types; check the credential can read them".to_string(),
        false => format!("one of: {}", known.join(", ")),
    }))
}

/// Refuse a version name the project does not have, before anything is sent.
///
/// Jira answers an unknown name in `fixVersions` with a 400 — after the issues
/// ahead of it in the push have already gone out — so it is checked here, at
/// plan time, the way an undefined link direction is: exit 2, the known names
/// listed, and visible under `--dry-run`. Only names the edit *adds* are
/// checked. The ones already on the issue came from the server, and refusing
/// them over a cache that has not caught up would block an unrelated edit.
///
/// Checked only against a complete listing. A workspace that has never listed
/// the project's versions has no grounds to call a name unknown.
fn check_versions(
    state: &crate::store::state::StateStore,
    key: &str,
    project: &str,
    field: &str,
    before: &[String],
    after: &[String],
) -> Result<()> {
    if before == after || !state.versions_complete(project)? {
        return Ok(());
    }
    unknown_versions(
        key,
        project,
        field,
        before,
        after,
        &state.versions(project)?,
    )
}

fn unknown_versions(
    key: &str,
    project: &str,
    field: &str,
    before: &[String],
    after: &[String],
    known: &[crate::api::Version],
) -> Result<()> {
    // Case-blind on purpose: the server matches a version name without regard
    // to case, so a refusal over `RC1` against `rc1` would be jired's alone.
    let has =
        |list: &[String], name: &str| list.iter().any(|n| n.trim().eq_ignore_ascii_case(name));
    let unknown: Vec<&str> = after
        .iter()
        .map(|n| n.trim())
        .filter(|n| !has(before, n))
        .filter(|n| !known.iter().any(|v| v.name.eq_ignore_ascii_case(n)))
        .collect();
    let Some(first) = unknown.first() else {
        return Ok(());
    };
    // Archived versions are left out of the suggestions: Jira hides them from
    // every picker, and offering one would be offering what the web UI won't.
    let names: Vec<&str> = known
        .iter()
        .filter(|v| !v.archived)
        .map(|v| v.name.as_str())
        .collect();
    Err(JiredError::usage(match unknown.len() {
        1 => format!("{key}: `{first}` is not a version of {project}"),
        n => format!(
            "{key}: {n} names in `{field}` are not versions of {project}: {}",
            unknown.join(", ")
        ),
    })
    .with_detail("issue", key.to_string())
    .with_detail("field", field.to_string())
    .with_detail("versions", json!(unknown))
    .with_detail("known", json!(names))
    .with_hint(match names.is_empty() {
        true => format!(
            "{project} has no versions yet — create one with `jired release create \"{first}\"`"
        ),
        false => format!(
            "one of: {} — or create it with `jired release create \"{first}\"`",
            names.join(", ")
        ),
    }))
}

/// Refuse a file that an earlier jired cut a description or a comment short in.
///
/// Before the file reader knew a description's own `## ` headings from the
/// file's sections, every command that rewrote a file to stage a field moved
/// them out: the text from the first heading on went below `## Attachments` as
/// sections of their own, leaving the description cut short — empty, when it
/// opened with a heading — and a push then sent that. The reader is fixed, but
/// a file it already rewrote still says so, and pushing it would empty the
/// description in Jira. The sign is a section of the file named after a `## `
/// heading the snapshot's rich text has.
/// A line added under `## Children` without a key is a sub-task the file
/// asks for, and push has no call that makes one. It went nowhere: nothing
/// was sent, nothing was said, and the rewritten file no longer had the line,
/// so the text was lost (live run F-019). Refused, the issue is left alone
/// and the line stays where it was written.
fn refuse_new_children(key: &str, base: &IssueDoc, working: &IssueDoc) -> Result<()> {
    let added: Vec<&str> = working
        .children
        .iter()
        .filter(|c| c.key.is_none() && !c.title.trim().is_empty())
        .filter(|c| {
            !base
                .children
                .iter()
                .any(|b| b.key.is_none() && b.title == c.title)
        })
        .map(|c| c.title.as_str())
        .collect();
    let Some(first) = added.first() else {
        return Ok(());
    };
    Err(JiredError::usage(format!(
        "{key}: `{first}` under `## Children` would be a new sub-task, which push cannot \
         create yet"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("lines", json!(added))
    .with_hint(format!(
        "create it with `jired create --parent {key} --summary \"{first}\"`, then take the \
         line out of `## Children`"
    )))
}

fn refuse_displaced_headings(key: &str, base: &IssueDoc, working: &IssueDoc) -> Result<()> {
    let bodies = std::iter::once(base.description.as_str())
        .chain(base.comments.iter().map(|c| c.body.as_str()))
        .chain(base.worklogs.iter().map(|w| w.body.as_str()));
    let headings: std::collections::BTreeSet<&str> = bodies
        .flat_map(str::lines)
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::trim)
        .collect();
    let displaced: Vec<&str> = working
        .extra_sections
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| headings.contains(name))
        .collect();
    let Some(first) = displaced.first() else {
        return Ok(());
    };
    Err(JiredError::usage(format!(
        "{key}: `## {first}` belongs inside the description or a comment, but the file \
         has it as a section of its own — an earlier jired moved it there when it \
         rewrote the file, and pushing would cut that text short in Jira"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("sections", json!(displaced))
    .with_hint(format!(
        "`jired reset {key}` puts the file back as the server has it; then stage the \
         change again"
    )))
}

/// The project an issue belongs to: the one its snapshot names, else the one its
/// key starts with.
fn project_of(key: &str, base_raw: &Value) -> String {
    base_raw
        .pointer("/fields/project/key")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| key.split('-').next().unwrap_or(key).to_string())
}

/// The `(inwardIssue, outwardIssue)` of the create call, given which side this
/// issue is on. `{key}` stands for an issue not yet created.
fn link_ends(self_key: &str, other: &str, self_is_inward: bool) -> (String, String) {
    match self_is_inward {
        true => (self_key.to_string(), other.to_string()),
        false => (other.to_string(), self_key.to_string()),
    }
}

/// The id of the link the base snapshot shows as `(direction, key)`.
///
/// Read the way `normalize` reads the pair — the entry's `outwardIssue` under
/// the type's outward name, else its `inwardIssue` under the inward one — so
/// what was rendered into the file is exactly what is found here.
fn link_id_in(base_raw: &Value, direction: &str, other_key: &str) -> Option<String> {
    base_raw
        .pointer("/fields/issuelinks")?
        .as_array()?
        .iter()
        .find_map(|l| {
            let t = l.get("type")?;
            let (desc, other) = match l.get("outwardIssue") {
                Some(o) => (t.get("outward")?.as_str()?, o.get("key")?.as_str()?),
                None => {
                    let i = l.get("inwardIssue")?;
                    (t.get("inward")?.as_str()?, i.get("key")?.as_str()?)
                }
            };
            if desc != direction || other != other_key {
                return None;
            }
            // Jira is inconsistent about whether ids are numbers or strings.
            match l.get("id")? {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        })
}

/// Plan the `links:` half of an update: a create per added line, a delete per
/// removed one.
///
/// A removed link is deleted without the opt-in a comment or a worklog takes:
/// those are unrecoverable content someone else may have written, while a link
/// is exactly the pair on the line that was deleted, and an ordinary revert
/// puts it back.
fn plan_links(
    bf: &crate::doc::Frontmatter,
    wf: &crate::doc::Frontmatter,
    base_raw: &Value,
    link_types: &mut LinkTypes<'_>,
    ops: &mut Vec<Op>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    if bf.link_pairs() == wf.link_pairs() {
        return Ok(());
    }
    plan_web_links(bf, wf, base_raw, ops, warnings);
    let before = bf.issue_link_pairs();
    let after = wf.issue_link_pairs();

    for (direction, other) in after.iter().filter(|p| !before.contains(p)) {
        let (type_name, self_is_inward) = resolved_link(&bf.key, direction, link_types.get()?)?;
        let (inward, outward) = link_ends(&bf.key, other, self_is_inward);
        ops.push(Op {
            kind: "create_link",
            summary: format!("{direction} {other}"),
            request: json!({"method": "POST", "path": "/issueLink",
                            "body": {"type": {"name": type_name},
                                     "inwardIssue": {"key": inward},
                                     "outwardIssue": {"key": outward}}}),
            action: Action::CreateLink {
                type_name,
                other_key: other.clone(),
                self_is_inward,
            },
        });
    }

    for (direction, other) in before.iter().filter(|p| !after.contains(p)) {
        match link_id_in(base_raw, direction, other) {
            Some(id) => ops.push(Op {
                kind: "delete_link",
                summary: format!("{direction} {other}"),
                request: json!({"method": "DELETE", "path": format!("/issueLink/{id}")}),
                action: Action::DeleteLink {
                    id,
                    other_key: other.clone(),
                },
            }),
            // A snapshot too old to carry the id: nothing to aim a DELETE at,
            // and guessing would delete somebody's other link.
            None => warnings.push(format!(
                "{}: the last-synced snapshot carries no id for `{direction}: {other}`, so \
                 that link was not deleted — run `jired pull`, then remove it again",
                bf.key
            )),
        }
    }
    Ok(())
}

/// The web-link half of [`plan_links`]: a create per added `web:` line, a
/// delete per removed one. A changed title is both, since a line is the link.
fn plan_web_links(
    bf: &crate::doc::Frontmatter,
    wf: &crate::doc::Frontmatter,
    base_raw: &Value,
    ops: &mut Vec<Op>,
    warnings: &mut Vec<String>,
) {
    let before = bf.web_links();
    let after = wf.web_links();
    for (url, title) in after.iter().filter(|l| !before.contains(l)) {
        ops.push(Op {
            kind: "create_remote_link",
            summary: crate::doc::frontmatter::web_value(url, title),
            request: json!({"method": "POST", "path": "/issue/{key}/remotelink",
                            "body": crate::api::rest::remote_link_body(url, title)}),
            action: Action::CreateRemoteLink {
                url: url.clone(),
                title: title.clone(),
            },
        });
    }
    for (url, title) in before.iter().filter(|l| !after.contains(l)) {
        match remote_link_id_in(base_raw, url, title) {
            Some(id) => ops.push(Op {
                kind: "delete_remote_link",
                summary: crate::doc::frontmatter::web_value(url, title),
                request: json!({"method": "DELETE",
                                "path": format!("/issue/{{key}}/remotelink/{id}")}),
                action: Action::DeleteRemoteLink { id },
            }),
            None => warnings.push(format!(
                "{}: the last-synced snapshot carries no id for the web link {url}, so it \
                 was not deleted — run `jired pull`, then remove it again",
                bf.key
            )),
        }
    }
}

/// The id of the web link the base snapshot holds for `(url, title)`, read the
/// way the file was rendered from it.
fn remote_link_id_in(base_raw: &Value, url: &str, title: &str) -> Option<String> {
    let wanted = crate::doc::frontmatter::web_value(url, title);
    base_raw
        .get(crate::api::normalize::REMOTE_LINKS)?
        .as_array()?
        .iter()
        .find_map(|l| {
            let object = l.get("object")?;
            let spelled = crate::doc::frontmatter::web_value(
                object.get("url")?.as_str()?,
                object.get("title").and_then(Value::as_str).unwrap_or(""),
            );
            if spelled != wanted {
                return None;
            }
            match l.get("id")? {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        })
}

/// What an editable frontmatter field becomes on the wire.
pub enum Mapped {
    /// The Jira field id, and the value for the frontmatter as it now stands.
    Send(String, Value),
    /// Not a field update: another operation carries this one — a transition, a
    /// board move, a request of its own.
    Elsewhere,
    /// Nothing can send it, and this is why. Said out loud rather than dropped.
    Refused(String),
}

/// The Jira field an editable frontmatter field maps to.
///
/// One mapping, read by both paths: `plan` sends the fields that differ from
/// base, `create_issue` sends the ones a new file arrives with. Keeping two
/// lists is what let `assignee` reach an update and never a create — a field
/// handled in one was simply absent from the other, and nothing said so, which
/// is the failure mode a silent success is made of.
///
/// Every name in [`crate::doc::frontmatter::EDITABLE`] is answered here; the test below
/// proves it, so a field added to the format cannot quietly go nowhere.
pub fn issue_field(
    name: &str,
    fm: &crate::doc::Frontmatter,
    deployment: crate::api::Deployment,
    story_points_field: Option<&str>,
) -> Mapped {
    let named = |values: &[String]| {
        json!(values
            .iter()
            .map(|v| json!({ "name": v }))
            .collect::<Vec<_>>())
    };
    match name {
        "summary" => Mapped::Send("summary".into(), json!(fm.summary)),
        "labels" => Mapped::Send("labels".into(), json!(fm.labels)),
        "components" => Mapped::Send("components".into(), named(&fm.components)),
        "fix_versions" => Mapped::Send("fixVersions".into(), named(&fm.fix_versions)),
        "affects_versions" => Mapped::Send("versions".into(), named(&fm.affects_versions)),
        "type" => Mapped::Send("issuetype".into(), json!({ "name": fm.issue_type })),
        "due_date" => Mapped::Send("duedate".into(), json!(fm.due_date)),
        "priority" => Mapped::Send(
            "priority".into(),
            fm.priority
                .as_ref()
                .map(|p| json!({ "name": p }))
                .unwrap_or(Value::Null),
        ),
        "parent" => Mapped::Send(
            "parent".into(),
            fm.parent
                .as_ref()
                .map(|p| json!({ "key": p }))
                .unwrap_or(Value::Null),
        ),
        "assignee" => {
            let id = fm
                .assignee
                .as_deref()
                .and_then(crate::doc::frontmatter::parse_user);
            Mapped::Send(
                "assignee".into(),
                crate::api::user_field_value(deployment, id.as_deref()),
            )
        }
        // Story points live in a custom field whose id differs per instance,
        // which is why it is set through the field map rather than by name.
        "story_points" => match story_points_field {
            Some(id) => Mapped::Send(id.to_string(), json!(fm.story_points)),
            None => Mapped::Refused("this instance has no Story Points field".to_string()),
        },
        // Carried by an operation of their own further down.
        "status" | "sprint" | "custom" | "links" => Mapped::Elsewhere,
        // On Cloud an epic is the parent, and an edit to it was folded into
        // `parent` before this was asked (see `epic_as_parent`).
        "epic" if deployment == crate::api::Deployment::Cloud => Mapped::Elsewhere,
        // Known to the format, not yet to push on Data Center, where it is
        // the Epic Link field. Warned about rather than dropped: `diff` calls
        // it sendable, and a push that reported clean success without it
        // would be lying about what it did.
        "epic" => Mapped::Refused(
            "jired cannot send `epic` yet; set the epic in Jira and pull".to_string(),
        ),
        other => Mapped::Refused(format!("`{other}` is not a field jired knows how to send")),
    }
}

/// Whether a mapped value is worth putting in a *create* payload.
///
/// An update sends `null` and `[]` to clear a field; a create has nothing to
/// clear, and sending empties would only ask the server to unset what it never
/// set — and can be refused outright on a field the create screen does not
/// offer.
fn worth_creating(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    }
}

/// Plan the checklist half of an update [M5.4].
///
/// `## Checklist` is a rendering of a plugin's field, and the plugin is the one
/// that has to read back what goes into it. So the edit is sent only once jired
/// has proved, on this issue's own data, that it speaks the dialect: rendering
/// the *unedited* checklist has to reproduce the text the server holds, line for
/// line. When it does not — an item marked mandatory, a status the instance
/// configured itself, a syntax this plugin version spells differently — there is
/// something in the field jired does not model, and writing the field would drop
/// it. That refusal is said out loud, with the checklist left alone.
///
/// What comes back is the text to write, empty for a checklist that was
/// cleared; where it goes is [`checklist_write`]'s business.
fn plan_checklist(
    key: &str,
    base: &IssueDoc,
    working: &IssueDoc,
    base_raw: &Value,
    field: Option<&str>,
    warnings: &mut Vec<String>,
) -> Option<String> {
    use crate::api::checklist;

    if working.checklist == base.checklist {
        return None;
    }
    let refuse = |warnings: &mut Vec<String>, why: String| {
        warnings.push(format!(
            "{key}: the Checklist section was not pushed because {why}; \
             the next pull restores what the server holds"
        ));
        None
    };
    let Some(id) = field else {
        return refuse(
            warnings,
            "this instance exposes no checklist field jired can write — set \
             `checklist.field` to the plugin's text field if it has one"
                .to_string(),
        );
    };

    // Null is what a server holds for an issue whose checklist is empty, and
    // an empty string is what jired renders one as; they mean the same thing.
    let stored = base_raw
        .get("fields")
        .and_then(|f| f.get(id))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let note = checklist::note_marker(stored);

    match checklist::to_text(&base.checklist, note) {
        Ok(text) if checklist::normalized(&text) == checklist::normalized(stored) => {}
        Ok(_) => {
            return refuse(
                warnings,
                "jired's reading of it does not reproduce the text the server holds, \
                 so something in the checklist is not modelled here"
                    .to_string(),
            )
        }
        Err(why) => return refuse(warnings, why),
    }

    match checklist::to_text(&working.checklist, note) {
        Ok(text) => Some(text),
        Err(why) => refuse(warnings, why),
    }
}

/// How a checklist's text reaches the server.
enum ChecklistWrite {
    /// A field in a `PUT /issue`: the text, or `null` for a cleared checklist —
    /// what the server itself holds for an issue that has none.
    Field(String, Value),
    /// An operation of its own, through the plugin's issue property.
    Property(Op),
}

/// Cloud writes the text field; Data Center the plugin's issue property,
/// because the field is refused wherever the edit screen does not carry it and
/// the property is not a field at all. See [`crate::api::checklist::PROPERTY`].
fn checklist_write(
    deployment: crate::api::Deployment,
    field: &str,
    text: String,
) -> ChecklistWrite {
    if deployment == crate::api::Deployment::Cloud {
        let value = match text.is_empty() {
            true => Value::Null,
            false => json!(text),
        };
        return ChecklistWrite::Field(field.to_string(), value);
    }
    let summary = match text.lines().count() {
        0 => "checklist (cleared)".to_string(),
        n => format!("checklist ({n} lines)"),
    };
    ChecklistWrite::Property(Op {
        kind: "update_checklist",
        summary,
        request: json!({"method": "PUT",
                        "path": format!("/issue/{{key}}/properties/{}",
                                        crate::api::checklist::PROPERTY),
                        "body": text}),
        action: Action::SetChecklist { text },
    })
}

/// Build the ordered operation list for one issue (decision D23).
/// What planning needs that is the same for every issue in a push.
///
/// Its own struct rather than ten more parameters on [`plan`], which had
/// eighteen, so a call could pass two of the same type in the wrong order
/// and still compile.
struct PlanContext<'a> {
    field_meta: &'a std::collections::BTreeMap<String, crate::api::FieldMeta>,
    fields: &'a crate::api::normalize::FieldMap,
    story_points_field: Option<&'a str>,
    checklist_field: Option<&'a str>,
    sprints: &'a [crate::store::state::SprintRow],
    markup: Markup,
    engine: &'a Engine,
    args: &'a PushOptions,
    max_upload: u64,
    done_transition: Option<&'a str>,
}

#[allow(clippy::too_many_arguments)]
fn plan(
    ctx: &PlanContext<'_>,
    base: &IssueDoc,
    working: &IssueDoc,
    // The snapshot the base document was rendered from: the only place the
    // original shape of each custom field still exists.
    base_raw: &Value,
    raw: &[crate::convert::ast::RawBlock],
    attachment_dir: &std::path::Path,
    board_move: Option<&str>,
    link_types: &mut LinkTypes<'_>,
    warnings: &mut Vec<String>,
) -> Result<Vec<Op>> {
    let PlanContext {
        field_meta,
        fields: field_map,
        story_points_field,
        checklist_field,
        sprints,
        markup,
        engine,
        args,
        max_upload,
        done_transition,
    } = *ctx;
    let mut ops = Vec::new();
    let mut fields = serde_json::Map::new();

    let bf = &base.frontmatter;
    let wf = &working.frontmatter;

    refuse_displaced_headings(&bf.key, base, working)?;
    refuse_new_children(&bf.key, base, working)?;

    let project = project_of(&bf.key, base_raw);
    for (field, before, after) in [
        ("fix_versions", &bf.fix_versions, &wf.fix_versions),
        (
            "affects_versions",
            &bf.affects_versions,
            &wf.affects_versions,
        ),
    ] {
        check_versions(&engine.state, &bf.key, &project, field, before, after)?;
    }

    // Every editable field, compared the way `diff` compares it and mapped the
    // way `create` maps it. A field jired cannot send says so here rather than
    // going quietly missing from a push that then reports success.
    for name in crate::doc::frontmatter::EDITABLE {
        if bf.field(name) == wf.field(name) {
            continue;
        }
        match issue_field(name, wf, engine.account.deployment, story_points_field) {
            Mapped::Send(id, value) => {
                fields.insert(id, value);
            }
            Mapped::Elsewhere => {}
            Mapped::Refused(why) => {
                warnings.push(format!("{}: {why}; the change was not sent", bf.key))
            }
        }
    }
    // Jira re-parents a sub-task through its Move operation, and on Data Center
    // that is a web action rather than a REST endpoint: `PUT /issue` takes the
    // payload, answers success and leaves the parent exactly where it was. The
    // change leaves the field payload here and becomes a call of its own, so
    // what goes out is the operation that works rather than the one that is
    // quietly discarded.
    // Assigning is not editing. Jira gives the assignee a route of its own
    // because it is its own permission, and an instance whose edit screen does
    // not carry `assignee` — a normal configuration — refuses the field update
    // while accepting the route. Taken out here on both deployments: push plans
    // one operation for both, and the client knows which spelling the body
    // wants.
    let assign = fields.remove("assignee").map(|payload| {
        payload
            .get("accountId")
            .or_else(|| payload.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });

    let mut move_parent = None;
    if is_subtask(base_raw) && engine.account.deployment == crate::api::Deployment::DataCenter {
        if let Some(payload) = fields.remove("parent") {
            let to = subtask_parent(&bf.key, &payload)?;
            web_session(&bf.key, engine.account.auth_kind)?;
            move_parent = Some(to);
        }
    }

    plan_custom_fields(
        bf,
        wf,
        base_raw,
        field_meta,
        field_map,
        engine,
        &mut fields,
        warnings,
    );

    let mut checklist_op = None;
    if let (Some(text), Some(id)) = (
        plan_checklist(&bf.key, base, working, base_raw, checklist_field, warnings),
        checklist_field,
    ) {
        match checklist_write(engine.account.deployment, id, text) {
            ChecklistWrite::Field(id, value) => {
                fields.insert(id, value);
            }
            ChecklistWrite::Property(op) => checklist_op = Some(op),
        }
    }

    if !fields.is_empty() {
        let payload = Value::Object(fields);
        ops.push(Op {
            kind: "update_fields",
            summary: field_names(&payload),
            request: json!({"method": "PUT", "path": "/issue/{key}", "body": {"fields": payload}}),
            action: Action::UpdateFields(payload),
        });
    }
    ops.extend(checklist_op);

    if let Some(to) = assign {
        let body = crate::api::assignee_body(engine.account.deployment, to.as_deref());
        ops.push(Op {
            kind: "assign",
            summary: match &to {
                Some(id) => id.clone(),
                None => "nobody".to_string(),
            },
            request: json!({"method": "PUT", "path": "/issue/{key}/assignee", "body": body}),
            action: Action::Assign { to },
        });
    }

    // After the field update rather than before it: the wizard walks away from
    // the REST API and is the one operation here that can leave a step
    // half-finished, so everything an ordinary call can do is already done when
    // it starts.
    if let Some(to) = move_parent {
        ops.push(Op {
            kind: "move_parent",
            summary: match &bf.parent {
                Some(from) => format!("{from} → {to}"),
                None => to.clone(),
            },
            request: json!({"method": "POST", "path": "/secure/MoveSubTaskParent.jspa",
                            "body": {"id": "{id}", "parentIssue": to}}),
            action: Action::MoveParent { to },
        });
    }

    if base.description != working.description {
        let rich = convert::from_markdown(&working.description, markup, raw);
        ops.push(Op {
            kind: "update_description",
            summary: format!("{} bytes", working.description.len()),
            request: json!({"method": "PUT", "path": "/issue/{key}",
                            "body": {"fields": {"description": rich.to_field_value()}}}),
            action: Action::UpdateDescription(rich),
        });
    }

    // A sprint is not a field on most instances — the Sprint custom field is
    // read-only — so moving between sprints is its own board call.
    //
    // The list is a history: the sprints an issue has been through, the last of
    // them being where it is now. A board move can only change that last one,
    // which is the only part of the list a person can act on anyway.
    if bf.sprint != wf.sprint {
        let (before, after) = (bf.sprint.last(), wf.sprint.last());
        if !crate::doc::frontmatter::sprint_history_only(&bf.sprint, &wf.sprint) {
            // A sub-task is not a board item: it takes its sprint from its
            // parent, and the board call for one is accepted and ignored. There
            // is no request that could carry this, so nothing is planned and the
            // issue stops here — reverting the line from the server afterwards
            // would throw the edit away with nothing but a success to show.
            if is_subtask(base_raw) {
                return Err(JiredError::usage(format!(
                    "{}: a sub-task takes its sprint from its parent and cannot be \
                     moved into one of its own",
                    bf.key
                ))
                .with_detail("issue", bf.key.clone())
                .with_detail("parent", json!(bf.parent))
                .with_detail("sprint", json!(after))
                .with_hint(match &bf.parent {
                    Some(parent) => format!("move {parent} instead"),
                    None => "move the parent issue instead".to_string(),
                }));
            }
            match sprint_target(after.map(String::as_str), sprints) {
                Ok(target) => {
                    let (path, label) = match &target {
                        Some(id) => (
                            format!("/rest/agile/1.0/sprint/{id}/issue"),
                            after.cloned().unwrap_or_default(),
                        ),
                        None => (
                            "/rest/agile/1.0/backlog/issue".to_string(),
                            "the backlog".to_string(),
                        ),
                    };
                    ops.push(Op {
                        kind: "move_sprint",
                        summary: format!(
                            "{} → {label}",
                            before.map(String::as_str).unwrap_or("the backlog")
                        ),
                        request: json!({"method": "POST", "path": path,
                                        "body": {"issues": ["{key}"]}}),
                        action: Action::MoveSprint {
                            to: target.as_ref().map(|_| label),
                            sprint: target,
                            from: before.cloned(),
                        },
                    });
                }
                Err(known) => {
                    return Err(unknown_sprint(
                        &bf.key,
                        after.map(String::as_str).unwrap_or(""),
                        &known,
                    ))
                }
            }
        } else {
            // Only the earlier entries moved. Which sprints an issue has been
            // through is the server's record of what happened, and no API lets
            // it be rewritten.
            warnings.push(format!(
                "{}: sprint history cannot be changed; only the sprint it is in now",
                bf.key
            ));
        }
    }

    // A board move and a frontmatter edit are the same intent expressed two
    // ways; the file wins, since it is the more explicit of the two.
    let target_status = if bf.status != wf.status {
        Some(wf.status.clone())
    } else {
        board_move.map(str::to_string)
    };

    // Status is a transition, not a field, so it is planned after the fields
    // that its screen may require.
    if let Some(to) = target_status {
        ops.push(Op {
            kind: "transition",
            summary: format!("{} → {to}", bf.status),
            request: json!({"method": "POST", "path": "/issue/{key}/transitions",
                            "body": {"to": to}}),
            action: Action::Transition { to_status: to },
        });
    }

    plan_links(bf, wf, base_raw, link_types, &mut ops, warnings)?;

    let mut new_entries = 0..;
    for c in &working.comments {
        match &c.id {
            CommentId::New => {
                let entry = new_entries.next().unwrap_or_default();
                if c.body.trim().is_empty() {
                    continue;
                }
                let rich = convert::from_markdown(&c.body, markup, &[]);
                ops.push(Op {
                    kind: "create_comment",
                    summary: first_line(&c.body),
                    request: json!({"method": "POST", "path": "/issue/{key}/comment",
                                    "body": {"body": rich.to_field_value()}}),
                    action: Action::CreateComment { body: rich, entry },
                });
            }
            CommentId::Existing(id) => {
                let Some(before) = base.comment(id) else {
                    continue;
                };
                if before.body == c.body {
                    continue;
                }
                let container = format!("comment:{id}");
                let craw = engine.state.raw_blocks(&base.frontmatter.key, &container)?;
                let rich = convert::from_markdown(&c.body, markup, &craw);
                ops.push(Op {
                    kind: "update_comment",
                    summary: format!("c-{id}"),
                    request: json!({"method": "PUT", "path": format!("/issue/{{key}}/comment/{id}"),
                                    "body": {"body": rich.to_field_value()}}),
                    action: Action::UpdateComment {
                        id: id.clone(),
                        body: rich,
                    },
                });
            }
        }
    }

    let mut new_entries = 0..;
    for w in &working.worklogs {
        let entry = match w.id {
            WorklogId::New => new_entries.next().unwrap_or_default(),
            WorklogId::Existing(_) => 0,
        };
        let duration = validate_duration(w, &base.frontmatter.key, warnings);
        match (&w.id, duration) {
            (_, None) => continue,
            (WorklogId::New, Some(time_spent)) => {
                let input = worklog_input(w, time_spent, markup, &[]);
                ops.push(Op {
                    kind: "create_worklog",
                    summary: summarize_worklog(w),
                    request: json!({"method": "POST", "path": "/issue/{key}/worklog",
                                    "body": input.to_body()}),
                    action: Action::CreateWorklog {
                        worklog: input,
                        entry,
                    },
                });
            }
            (WorklogId::Existing(id), Some(time_spent)) => {
                let Some(before) = base.worklog(id) else {
                    continue;
                };
                if (&before.time_spent, &before.started, &before.body)
                    == (&w.time_spent, &w.started, &w.body)
                {
                    continue;
                }
                let container = format!("worklog:{id}");
                let wraw = engine.state.raw_blocks(&base.frontmatter.key, &container)?;
                let input = worklog_input(w, time_spent, markup, &wraw);
                ops.push(Op {
                    kind: "update_worklog",
                    summary: format!("w-{id} {}", summarize_worklog(w)),
                    request: json!({"method": "PUT",
                                    "path": format!("/issue/{{key}}/worklog/{id}"),
                                    "body": input.to_body()}),
                    action: Action::UpdateWorklog {
                        id: id.clone(),
                        worklog: input,
                    },
                });
            }
        }
    }

    for w in &base.worklogs {
        let WorklogId::Existing(id) = &w.id else {
            continue;
        };
        if working.worklog(id).is_some() {
            continue;
        }
        if !args.allow_worklog_delete {
            // Deleting time somebody booked is not recoverable from the working
            // copy, so it takes the same explicit opt-in a comment does.
            warnings.push(format!(
                "{}: worklog w-{id} was removed from the file; pass \
                 --allow-worklog-delete to delete it on the server",
                base.frontmatter.key
            ));
            continue;
        }
        ops.push(Op {
            kind: "delete_worklog",
            summary: format!("w-{id} ({})", w.time_spent),
            request: json!({"method": "DELETE",
                            "path": format!("/issue/{{key}}/worklog/{id}")}),
            action: Action::DeleteWorklog { id: id.clone() },
        });
    }

    // A ticked child box means "this subtask is done". Acting on it is off
    // until `children.done_transition` is configured (decision D12): silently
    // transitioning an issue because a box was ticked is too surprising to be
    // the default.
    for item in &working.children {
        let Some(key) = &item.key else {
            continue;
        };
        let was_checked = base
            .children
            .iter()
            .find(|b| b.key.as_deref() == Some(key.as_str()))
            .map(|b| b.checked);
        if was_checked != Some(false) || !item.checked {
            continue;
        }
        let Some(to_status) = done_transition else {
            warnings.push(format!(
                "{key} is ticked in {} but children.done_transition is not set, \
                 so nothing was transitioned",
                base.frontmatter.key
            ));
            continue;
        };
        ops.push(Op {
            kind: "transition",
            summary: format!("{key} → {to_status} (children)"),
            request: json!({
                "method": "POST",
                "path": format!("/issue/{key}/transitions"),
                "body": {"to": to_status}
            }),
            action: Action::TransitionOther {
                key: key.clone(),
                to_status: to_status.to_string(),
            },
        });
    }

    // Files the user dropped into the attachment folder. Planned last so an
    // upload cannot be what fails an otherwise-good field edit.
    for path in crate::sync::attachments::pending_uploads(
        &engine.state,
        &base.frontmatter.key,
        attachment_dir,
    )? {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let bytes = crate::sync::attachments::check_upload_size(&path, max_upload)?;
        ops.push(Op {
            kind: "upload_attachment",
            summary: format!(
                "{filename} ({})",
                crate::sync::render::human_size(bytes.len() as u64)
            ),
            request: json!({
                "method": "POST",
                "path": "/issue/{key}/attachments",
                "body": {"filename": filename, "size": bytes.len()}
            }),
            action: Action::UploadAttachment {
                filename: filename.clone(),
                bytes,
            },
        });
    }

    for c in &base.comments {
        let CommentId::Existing(id) = &c.id else {
            continue;
        };
        if working.comment(id).is_some() {
            continue;
        }
        if !args.allow_comment_delete {
            // Silently deleting on the server is the one mistake that cannot be
            // undone from the working copy, so it needs an explicit opt-in.
            //
            // Reported as a push warning rather than a log line: at the default
            // verbosity `tracing::warn!` is easy to miss, and the JSON report
            // never carried it at all.
            warnings.push(format!(
                "{}: comment c-{id} was removed from the file but left on the \
                 server; pass --allow-comment-delete to delete it too",
                base.frontmatter.key
            ));
            continue;
        }
        ops.push(Op {
            kind: "delete_comment",
            summary: format!("c-{id}"),
            request: json!({"method": "DELETE", "path": format!("/issue/{{key}}/comment/{id}")}),
            action: Action::DeleteComment { id: id.clone() },
        });
    }

    Ok(ops)
}

/// The key a sub-task's new `parent:` names, or why it cannot be one.
///
/// Two things Jira's Move wizard will not do, refused here rather than in the
/// HTML it would answer with. A sub-task has to have a parent — the operation
/// that leaves it without one is a conversion to a standard issue, which is a
/// different wizard — and it cannot cross projects, because its key would have
/// to change with it ([JRASERVER-15259]).
///
/// [JRASERVER-15259]: https://jira.atlassian.com/browse/JRASERVER-15259
fn subtask_parent(key: &str, payload: &Value) -> Result<String> {
    let to = payload.get("key").and_then(Value::as_str).unwrap_or("");
    if to.is_empty() {
        return Err(JiredError::usage(format!(
            "{key}: a sub-task cannot be left without a parent"
        ))
        .with_detail("issue", key.to_string())
        .with_hint(
            "put `parent:` back, or convert the sub-task to a standard issue in \
             Jira and pull",
        ));
    }
    let project = |k: &str| k.rsplit_once('-').map(|(p, _)| p.to_uppercase());
    if project(to) != project(key) {
        return Err(JiredError::usage(format!(
            "{key}: a sub-task cannot be moved to a parent in another project"
        ))
        .with_detail("issue", key.to_string())
        .with_detail("parent", to.to_string())
        .with_hint("move the parent issue's project in Jira, which moves its sub-tasks with it"));
    }
    Ok(to.to_string())
}

/// Refuse the move when the credential cannot open a web session.
///
/// Data Center's Move wizard is a servlet page, and Seraph authenticates those
/// from basic auth or a session cookie — never from a bearer token. A personal
/// access token that reads and writes issues all day is redirected to
/// `SessionTimeoutMessage.jspa` the moment it asks for one, and Jira serves
/// that page as HTTP 200: nothing in the reply says the credential was
/// refused. 0.4.0 walked into it and only the re-read afterwards caught it,
/// which is a push that fails after doing everything else in the plan.
///
/// So it is decided here, where a `--dry-run` can show it. Exit 2 rather than
/// 10: this is a credential the user chose and can change, not a server that
/// cannot do the thing.
fn web_session(key: &str, auth: crate::api::AuthKind) -> Result<()> {
    if auth.opens_web_session() {
        return Ok(());
    }
    Err(JiredError::usage(format!(
        "{key}: a sub-task's parent is changed through a Jira web page, which \
         a {} credential cannot open a session for",
        auth.as_str()
    ))
    .with_detail("issue", key.to_string())
    .with_detail("auth_kind", auth.as_str())
    .with_hint(
        "re-authenticate with `jired init --force --auth basic` if the instance \
         allows it, or move the sub-task in Jira and run `jired pull`",
    ))
}

/// Whether the issue's type is one of Jira's sub-tasks.
///
/// Read off the flag Jira itself goes by rather than off the type's name:
/// `Sub-task` is only the default spelling, and an instance is free to add types
/// of its own — the one this was reported against is called `Analytics
/// sub-task`. A snapshot too old to carry the flag answers "no", which leaves
/// the change to be caught by [`unapplied`] after the fact instead.
fn is_subtask(raw: &Value) -> bool {
    raw.pointer("/fields/issuetype/subtask")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Re-read an issue until every checklist written through the plugin's
/// property shows in it, or `checklist.apply_wait` runs out.
///
/// Smart Checklist takes the property up on its own schedule: on the instance
/// this was reported against the checklist changed about a minute after the
/// write. A re-read made at once saw the old checklist, the operation was
/// failed, base stayed behind, and the pull that came after met the plugin's
/// copy as a change on both sides. Only the checklist is waited for — the
/// writes [`unapplied`] otherwise catches, a sub-task's sprint or parent, are
/// swallowed rather than delayed, and waiting on them would only make the
/// failure slower.
fn settle<'a>(
    ctx: &mut Context,
    client: &dyn JiraApi,
    key: &str,
    actions: impl Iterator<Item = &'a Action>,
    mut confirmed: RemoteIssue,
) -> Result<RemoteIssue> {
    let checklists: Vec<&Action> = actions
        .filter(|a| matches!(a, Action::SetChecklist { .. }))
        .collect();
    let late = |issue: &RemoteIssue| checklists.iter().any(|a| unapplied(a, issue).is_some());
    if !late(&confirmed) {
        return Ok(confirmed);
    }
    let wait = std::time::Duration::from_secs(
        ctx.resolver
            .resolve_u64("checklist.apply_wait")?
            .unwrap_or(DEFAULT_APPLY_WAIT),
    );
    let deadline = std::time::Instant::now() + wait;
    let progress = crate::sync::progress::Progress::spinner(
        ctx.out,
        &format!("{key}: waiting for Smart Checklist to apply the checklist"),
    );
    // Quick at first, for a plugin that is only a moment behind, then backing
    // off: a minute's wait is a dozen reads rather than hundreds.
    let mut pause = std::time::Duration::from_millis(250);
    while late(&confirmed) {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        std::thread::sleep(pause.min(left));
        pause = (pause * 2).min(std::time::Duration::from_secs(10));
        confirmed = crate::api::block_on(client.issue(key))?;
    }
    progress.finish();
    Ok(confirmed)
}

/// Seconds [`settle`] waits when `checklist.apply_wait` is not set. Longer
/// than the minute the plugin was seen to take, so that case passes with room.
const DEFAULT_APPLY_WAIT: u64 = 90;

/// Why an operation the server said it had applied is not in what the server now
/// holds, or `None` when it is.
///
/// A 2xx is not evidence. Jira takes a payload it has no intention of acting on
/// and says nothing about it: `PUT /issue` with a sub-task's `parent` on Data
/// Center, `POST …/sprint/{id}/issue` with a sub-task in the list. The push
/// already re-reads the issue to rebuild the file from it, so asking that same
/// answer whether the change is in it costs nothing.
///
/// Only what can be compared without guessing is checked. A field's payload and
/// the server's rendering of it are different shapes — `{"name": "High"}` comes
/// back as an object with an id, a self link and an icon — and a comparison that
/// had to guess would invent failures, which is this same silence pointing the
/// other way. `parent` and the sprint are the two whose answer is unambiguous,
/// and the two Jira is known to swallow.
fn unapplied(action: &Action, confirmed: &RemoteIssue) -> Option<String> {
    let same = |a: Option<&str>, b: Option<&str>| match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    };
    match action {
        Action::UpdateFields(payload) => {
            let wanted = payload.get("parent")?.get("key").and_then(Value::as_str);
            let now = confirmed.fields.parent.as_deref();
            (wanted != now).then(|| match (wanted, now) {
                (Some(wanted), Some(now)) => format!("the parent is still {now}, not {wanted}"),
                (Some(wanted), None) => format!("the parent is still unset, not {wanted}"),
                (None, Some(now)) => format!("the parent is still {now}"),
                (None, None) => unreachable!("equal parents are not a difference"),
            })
        }
        // Checked like the parent, and for the same reason: assigning can be
        // refused for a permission the account turns out not to have, and Jira
        // does not always say so in the status line.
        Action::Assign { to } => {
            let now = confirmed.fields.assignee.as_ref().map(|u| u.id.as_str());
            (!same(now, to.as_deref())).then(|| match (now, to) {
                (Some(now), Some(to)) => format!("the assignee is still {now}, not {to}"),
                (Some(now), None) => format!("the assignee is still {now}, not nobody"),
                (None, Some(to)) => format!("the assignee is still unset, not {to}"),
                (None, None) => unreachable!("equal assignees are not a difference"),
            })
        }
        // The wizard answers in HTML, and a page that renders is not a move
        // that happened — an upgrade that moves the form, a permission the
        // account turns out not to have, a step that quietly re-renders. This
        // is the only evidence there is.
        Action::MoveParent { to } => {
            let now = confirmed.fields.parent.as_deref();
            (!same(now, Some(to))).then(|| match now {
                Some(now) => format!("the parent is still {now}, not {to}"),
                None => format!("the parent is still unset, not {to}"),
            })
        }
        // A property takes any document it is given whether or not anything
        // reads it — another checklist app behind the same field name, Smart
        // Checklist switched off for the project — so the checklist the issue
        // now reads as is the only proof the plugin took it up. Compared as
        // text, the way the plan proved jired speaks this plugin's dialect.
        Action::SetChecklist { text } => {
            use crate::api::checklist;
            let now = checklist::to_text(&confirmed.fields.checklist, checklist::note_marker(text));
            match now {
                Ok(now) if checklist::normalized(&now) == checklist::normalized(text) => None,
                _ => Some(format!(
                    "the `{}` property was written, but the checklist has not changed: \
                     Smart Checklist had not applied it by the end of the wait \
                     (`checklist.apply_wait`), or nothing on the server reads it",
                    checklist::PROPERTY
                )),
            }
        }
        // Read through the workspace's field map, so an instance whose `/field`
        // does not name a Sprint field would report every move as unapplied.
        // That workspace cannot render `sprint:` at all and is already broken
        // for sprints; a loud failure that leaves the edit alone is the right
        // side to be wrong on.
        Action::MoveSprint { to, from, .. } => {
            let now = confirmed.fields.sprint.last().map(String::as_str);
            match to {
                Some(to) if !same(now, Some(to)) => Some(match now {
                    Some(now) => format!("the issue is still in {now}, not {to}"),
                    None => format!("the issue is in no sprint, not {to}"),
                }),
                // Out of every sprint: Jira keeps the ones that closed while the
                // issue was in them, so what proves the move is that the one it
                // was in is no longer the one it is in.
                None if same(now, from.as_deref()) && from.is_some() => Some(format!(
                    "the issue is still in {}",
                    from.as_deref().unwrap_or_default()
                )),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether the server has moved on from the snapshot this push was planned
/// against.
///
/// The two values do not arrive at the same precision. Jira reports `updated`
/// to the millisecond, but the snapshot in `state.db` keeps it in jired's own
/// timestamp format, which stops at the second — so an issue last written at
/// `08:42:10.123` is remembered as `08:42:10.000`, and a plain `live > base`
/// calls it stale against its own unchanged self, for ever, on every issue
/// whose `updated` has a non-zero millisecond. `pull` cannot clear that: it
/// compares snapshot to snapshot and correctly finds nothing to do.
///
/// Comparing whole seconds is what makes the two comparable. It costs the
/// ability to notice a change landing inside the same second as the snapshot,
/// which is a narrower window than the one between this check and the write it
/// guards — already the residual risk this check accepts (decision D8).
fn moved_on(live: chrono::DateTime<chrono::Utc>, base: chrono::DateTime<chrono::Utc>) -> bool {
    use chrono::Timelike;
    live.with_nanosecond(0).unwrap_or(live) > base
}

#[allow(clippy::too_many_arguments)]
fn execute(
    ctx: &mut Context,
    engine: &Engine,
    client: &dyn JiraApi,
    key: &str,
    base_updated: &chrono::DateTime<chrono::Utc>,
    ops: Vec<Op>,
    args: &PushOptions,
    file: &str,
    markup: Markup,
    base_url: &str,
) -> Result<IssueResult> {
    let journal: Vec<(String, String)> = ops
        .iter()
        .map(|o| (o.kind.to_string(), o.request.to_string()))
        .collect();
    // This plan supersedes whatever journal a failed attempt left: base never
    // advanced for a failure, so the same work was re-planned from the same
    // working copy, and keeping the old rows gave every retry a growing pile
    // of identical `failed` entries for `status` to report.
    engine.state.clear_ops(key)?;
    let op_ids = engine.state.journal_ops(key, &journal)?;

    // Optimistic concurrency: Jira offers no compare-and-set, so the window
    // between this read and the write below is the residual risk (decision D8).
    if !args.force {
        let live = crate::api::block_on(client.issue_updated(key))?;
        if moved_on(live, *base_updated) {
            for id in &op_ids {
                engine.state.mark_op(*id, OpStatus::Failed, Some("stale"))?;
            }
            return Ok(IssueResult {
                key: key.to_string(),
                ok: false,
                new_key: None,
                // Spelled with the offset, not as bare local time: this is a
                // value to check against `jired.base_updated` in the file,
                // which is UTC, so it has to name one instant rather than
                // leave the reader subtracting.
                error: Some(format!(
                    "the server changed at {} but this workspace last synced {}",
                    crate::api::model::format_local_iso(&live),
                    crate::api::model::format_local_iso(base_updated)
                )),
                error_kind: Some("conflict".into()),
                hint: Some(
                    "run `jired pull` to take the server's changes, or `jired push --force`".into(),
                ),
                ops: ops
                    .iter()
                    .map(|o| OpReport {
                        kind: o.kind,
                        status: OpOutcome::Skipped,
                        summary: Some(o.summary.clone()),
                        request: None,
                        error: None,
                    })
                    .collect(),
            });
        }
    }

    let mut reports = Vec::new();
    let mut failure: Option<JiredError> = None;
    let mut marked = Marked::default();

    for (op, op_id) in ops.iter().zip(op_ids.iter()) {
        if failure.is_some() {
            engine.state.mark_op(*op_id, OpStatus::Pending, None)?;
            reports.push(OpReport {
                kind: op.kind,
                status: OpOutcome::Skipped,
                summary: Some(op.summary.clone()),
                request: None,
                error: None,
            });
            continue;
        }
        match perform(client, key, &op.action, !args.quiet) {
            Ok(created) => {
                if let Some(id) = created {
                    record_upload(engine, key, &op.action, &id)?;
                    record_created(ctx, engine, file, &op.action, &id, &mut marked);
                }
                engine.state.mark_op(*op_id, OpStatus::Done, None)?;
                reports.push(OpReport {
                    kind: op.kind,
                    status: OpOutcome::Done,
                    summary: Some(op.summary.clone()),
                    request: None,
                    error: None,
                });
            }
            Err(e) => {
                engine
                    .state
                    .mark_op(*op_id, OpStatus::Failed, Some(&e.message))?;
                reports.push(OpReport {
                    kind: op.kind,
                    status: OpOutcome::Failed,
                    summary: Some(op.summary.clone()),
                    // Carried on a failure, where a plain push otherwise left
                    // nothing to say what had been sent: the error names the
                    // status the server answered with, and this names the call
                    // it answered.
                    request: Some(op.request.clone()),
                    error: Some(e.message.clone()),
                });
                failure = Some(e);
            }
        }
    }

    if let Some(e) = failure {
        // Base stays where it was: the issue is still dirty, and `status` and
        // `push --resume` will both say so.
        return Ok(IssueResult {
            key: key.to_string(),
            ok: false,
            new_key: None,
            error: Some(e.message.clone()),
            error_kind: Some(e.kind.as_str().to_string()),
            hint: e.hint.clone(),
            ops: reports,
        });
    }

    // Re-read what the server now holds and make that the new base.
    let confirmed = crate::api::block_on(client.issue(key))?;
    let confirmed = settle(ctx, client, key, ops.iter().map(|o| &o.action), confirmed)?;
    let confirmed = with_web_links(ctx, engine, client, confirmed);

    // Before the file is rewritten from it, not after: the rewrite is what would
    // replace the user's edit with the server's answer, and an operation the
    // server only pretended to apply must not be what triggers it. Base stays
    // where it was, the edit stays in the file, and `push --resume` still has
    // something to resume.
    let mut swallowed = Vec::new();
    for ((op, op_id), report) in ops.iter().zip(op_ids.iter()).zip(reports.iter_mut()) {
        let Some(why) = unapplied(&op.action, &confirmed) else {
            continue;
        };
        engine.state.mark_op(*op_id, OpStatus::Failed, Some(&why))?;
        report.status = OpOutcome::Failed;
        report.request = Some(op.request.clone());
        report.error = Some(why.clone());
        swallowed.push(why);
    }
    if !swallowed.is_empty() {
        return Ok(IssueResult {
            key: key.to_string(),
            ok: false,
            new_key: None,
            error: Some(format!(
                "the server accepted the change and did not apply it: {}",
                swallowed.join("; ")
            )),
            error_kind: Some("unsupported_server".into()),
            hint: Some(
                if ops
                    .iter()
                    .any(|o| matches!(o.action, Action::SetChecklist { .. }))
                {
                    "the edit is still in the file and nothing was overwritten; once \
                     Smart Checklist has applied it, `jired pull` takes it in and clears \
                     the operation"
                } else {
                    "the edit is still in the file and nothing was overwritten; \
                     make the change in Jira and run `jired pull`"
                }
                .into(),
            ),
            ops: reports,
        });
    }

    rewrite_after_push(engine, &confirmed, file, markup, base_url)?;
    engine.state.clear_ops(key)?;

    Ok(IssueResult {
        key: key.to_string(),
        ok: true,
        new_key: None,
        error: None,
        error_kind: None,
        hint: None,
        ops: reports,
    })
}

/// How many `[new]` entries this push has given an id, per section.
#[derive(Default)]
struct Marked {
    comments: usize,
    worklogs: usize,
}

/// Give a comment or a worklog the push just made its id in the file.
///
/// Base advances only when the whole issue has gone out, and until then the
/// file is what the next push plans from: left `[new]`, an entry the server
/// already holds was posted again by the push after a later operation failed,
/// after the re-read failed, or after an interrupt. A file that cannot be
/// marked is warned about rather than failing an operation that succeeded.
/// Record an uploaded file as content the server has, by the hash of the
/// bytes sent. Without it the copy left in the folder was nobody's: once Jira
/// dropped the attachment, the next push sent the copy back.
fn record_upload(engine: &Engine, key: &str, action: &Action, id: &str) -> Result<()> {
    if let Action::UploadAttachment { filename, bytes } = action {
        engine.state.record_upload(
            key,
            id,
            filename,
            bytes.len() as u64,
            &crate::sync::attachments::sha256(bytes),
        )?;
    }
    Ok(())
}

fn record_created(
    ctx: &mut Context,
    engine: &Engine,
    file: &str,
    action: &Action,
    id: &str,
    marked: &mut Marked,
) {
    // Entries are made in file order, so each one marked before this one in
    // its section is a `[new]` fewer ahead of it.
    let (section, entry, marker) = match action {
        Action::CreateComment { entry, .. } => (
            crate::doc::SECTION_COMMENTS,
            entry - marked.comments,
            format!("c-{id}"),
        ),
        Action::CreateWorklog { entry, .. } => (
            crate::doc::SECTION_WORKLOGS,
            entry - marked.worklogs,
            format!("w-{id}"),
        ),
        _ => return,
    };
    let path = engine.projector.path_of(file);
    let written = engine
        .projector
        .read_raw(file)
        .ok()
        .and_then(|text| crate::doc::assign_entry_id(&text, section, entry, &marker))
        .map(|text| crate::workspace::write_atomic(&path, text));
    if matches!(written, Some(Ok(()))) {
        match action {
            Action::CreateComment { .. } => marked.comments += 1,
            _ => marked.worklogs += 1,
        }
    } else {
        ctx.out.warn(format!(
            "{file}: {marker} was created, but its `[new]` heading could not be given \
             the id; change it to `[{marker}]` before pushing again, or it is sent twice"
        ));
    }
}

/// Whether `action` goes out as `PUT /issue`: the one call that takes
/// `notifyUsers`.
fn edits_issue(action: &Action) -> bool {
    matches!(
        action,
        Action::UpdateFields(_) | Action::UpdateDescription(_)
    )
}

/// Put `notifyUsers=false` on a planned `PUT /issue`, so the plan shows the
/// call [`perform`] will make.
fn quieten(action: &Action, request: &mut Value) {
    if edits_issue(action) {
        if let Some(path) = request.get("path").and_then(Value::as_str) {
            request["path"] = json!(format!("{path}?notifyUsers=false"));
        }
    }
}

/// Which projects the account may edit quietly, asked once per project in a
/// push.
#[derive(Default)]
struct QuietEdits {
    asked: BTreeMap<String, bool>,
}

impl QuietEdits {
    /// Refuse `key`'s quiet edit unless the account may make it. Refused here,
    /// before the issue's first call, so nothing of it is sent: a server that
    /// ignored the parameter would mail everybody, and one that refused it
    /// would do so after the operations planned ahead of the edit had gone.
    fn require(&mut self, client: &dyn JiraApi, key: &str) -> Result<()> {
        let project = key.rsplit_once('-').map_or(key, |(p, _)| p).to_string();
        self.require_project(client, key, &project)
    }

    fn require_project(&mut self, client: &dyn JiraApi, key: &str, project: &str) -> Result<()> {
        let may = match self.asked.get(project) {
            Some(may) => *may,
            None => {
                let may = crate::api::block_on(client.may_edit_quietly(project))?;
                self.asked.insert(project.to_string(), may);
                may
            }
        };
        if may {
            return Ok(());
        }
        Err(JiredError::auth(format!(
            "{key}: editing without notifying needs Administer Projects in {project} \
             or Administer Jira, and this account has neither"
        ))
        .with_detail("issue", key.to_string())
        .with_detail("project", project.to_string())
        .with_hint(
            "push without --no-notify (and with push.notify unset) to send the edit \
             with notifications, or ask a project administrator to push it",
        ))
    }
}

/// Carry out one operation; for one that makes a comment, a worklog or an
/// attachment, the id the server gave it.
fn perform(
    client: &dyn JiraApi,
    key: &str,
    action: &Action,
    notify: bool,
) -> Result<Option<String>> {
    crate::api::block_on(async {
        let done: Result<()> = match action {
            Action::UpdateFields(fields) => client.update_fields(key, fields.clone(), notify).await,
            Action::UpdateDescription(rich) => {
                client
                    .update_fields(key, json!({ "description": rich.to_field_value() }), notify)
                    .await
            }
            Action::SetChecklist { text } => {
                client
                    .set_issue_property(key, crate::api::checklist::PROPERTY, json!(text))
                    .await
            }
            Action::TransitionOther {
                key: other,
                to_status,
            } => {
                let available = client.transitions(other).await?;
                let target = available
                    .iter()
                    .find(|t| t.to_status.eq_ignore_ascii_case(to_status))
                    .or_else(|| {
                        available
                            .iter()
                            .find(|t| t.name.eq_ignore_ascii_case(to_status))
                    })
                    .ok_or_else(|| {
                        JiredError::usage(format!(
                            "{other} cannot move to `{to_status}` from its current status"
                        ))
                        .with_detail("issue", other.clone())
                        .with_detail(
                            "available",
                            json!(available.iter().map(|t| &t.to_status).collect::<Vec<_>>()),
                        )
                        .with_hint("check children.done_transition against the workflow")
                    })?;
                client.do_transition(other, &target.id, None).await
            }
            Action::Transition { to_status } => {
                let available = client.transitions(key).await?;
                let target = available
                    .iter()
                    .find(|t| t.to_status.eq_ignore_ascii_case(to_status))
                    .or_else(|| {
                        available
                            .iter()
                            .find(|t| t.name.eq_ignore_ascii_case(to_status))
                    })
                    .ok_or_else(|| {
                        JiredError::usage(format!(
                            "no transition from the current status leads to `{to_status}`"
                        ))
                        .with_detail("issue", key.to_string())
                        .with_detail(
                            "available",
                            json!(available.iter().map(|t| &t.to_status).collect::<Vec<_>>()),
                        )
                    })?;
                if !target.required_fields.is_empty() {
                    return Err(JiredError::usage(format!(
                        "the transition to `{to_status}` requires fields jired cannot supply"
                    ))
                    .with_detail("issue", key.to_string())
                    .with_detail("required", json!(target.required_fields))
                    .with_hint("run `jired transition` with --field key=value"));
                }
                client.do_transition(key, &target.id, None).await
            }
            Action::MoveSprint { sprint, .. } => {
                client
                    .move_to_sprint(sprint.as_deref(), &[key.to_string()])
                    .await
            }
            Action::Assign { to } => client.assign(key, to.as_deref()).await,
            Action::MoveParent { to } => client.move_subtask_parent(key, to).await,
            Action::CreateLink {
                type_name,
                other_key,
                self_is_inward,
            } => {
                let (inward, outward) = link_ends(key, other_key, *self_is_inward);
                client.create_link(type_name, &inward, &outward).await
            }
            Action::DeleteLink { id, .. } => client.delete_link(id).await,
            Action::CreateRemoteLink { url, title } => {
                client.create_remote_link(key, url, title).await
            }
            Action::DeleteRemoteLink { id } => client.delete_remote_link(key, id).await,
            Action::CreateComment { body, .. } => {
                return client.add_comment(key, body).await.map(|c| Some(c.id));
            }
            Action::UpdateComment { id, body } => {
                client.update_comment(key, id, body).await.map(|_| ())
            }
            Action::DeleteComment { id } => client.delete_comment(key, id).await,
            Action::CreateWorklog { worklog, .. } => {
                return client.add_worklog(key, worklog).await.map(|w| Some(w.id));
            }
            Action::UpdateWorklog { id, worklog } => {
                client.update_worklog(key, id, worklog).await.map(|_| ())
            }
            Action::DeleteWorklog { id } => client.delete_worklog(key, id).await,
            Action::UploadAttachment { filename, bytes } => {
                return client
                    .upload_attachment(key, filename, bytes.clone())
                    .await
                    .map(|a| Some(a.id));
            }
        };
        done.map(|()| None)
    })
}

/// Rewrite the file from the server's confirmed state and advance base.
fn rewrite_after_push(
    engine: &Engine,
    issue: &RemoteIssue,
    file: &str,
    markup: Markup,
    base_url: &str,
) -> Result<()> {
    rewrite_keeping(engine, issue, file, markup, base_url, |_| {})
}

/// [`rewrite_after_push`], with `keep` given the rebuilt file to put local
/// edits back into before it is written.
///
/// Base is the server's rendering either way, and its hash is that
/// rendering's, not the written file's — the same split a merging pull makes —
/// so whatever `keep` puts back is a difference `status` and `push` see.
fn rewrite_keeping(
    engine: &Engine,
    issue: &RemoteIssue,
    file: &str,
    markup: Markup,
    base_url: &str,
    keep: impl FnOnce(&mut IssueDoc),
) -> Result<()> {
    // The issue just came back from the client, whose field map knows nothing
    // about this workspace's config, so the ignore list is applied here.
    let ignored = engine.field_map()?.ignored;
    let rendered = render_issue(
        issue,
        &RenderContext {
            markup,
            base_url,
            ignored_custom: &ignored,
        },
    )?;
    // The hash in the frontmatter describes the file that contains it, so each
    // rendering is hashed in two passes: render, hash, render again.
    let mut base_doc = rendered.doc;
    let base_hash = crate::sync::render::seal(&mut base_doc)?;
    let mut doc = base_doc.clone();
    keep(&mut doc);
    // Sealed with the base's hash, not its own: a file that kept a local
    // edit has to read as edited by its own frontmatter too, which is all a
    // rebuilt `state.db` has to go on.
    doc.frontmatter.jired.content_hash = base_doc.frontmatter.jired.content_hash.clone();

    let outcome = engine.projector.write(&doc, Some(file))?;
    engine
        .state
        .replace_raw_blocks(&issue.key, "description", &rendered.description_raw)?;
    for (container, blocks) in &rendered.body_raw {
        engine
            .state
            .replace_raw_blocks(&issue.key, container, blocks)?;
    }
    engine.state.set_base_from_remote(
        issue,
        &rendered.description_storage,
        &base_hash,
        &outcome.relative,
    )
}

fn field_names(payload: &Value) -> String {
    payload
        .as_object()
        .map(|o| o.keys().cloned().collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > 60 {
        format!("{}…", line.chars().take(59).collect::<String>())
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> chrono::DateTime<chrono::Utc> {
        crate::api::model::parse_timestamp(text).expect("a timestamp")
    }

    /// On Cloud the epic is read off the parent. A parent set to an epic
    /// brought an `epic` the file never named, and verify failed a correct
    /// push with exit 10 over it (live run F-017).
    #[test]
    fn on_cloud_an_epic_that_follows_the_parent_is_not_a_mismatch() {
        let doc = |extra: &str| {
            crate::doc::IssueDoc::parse(&format!(
                "---\nkey: PROJ-2\nid: '2'\nsummary: s\n{extra}jired: {{}}\n---\n\n# s\n"
            ))
            .unwrap()
        };
        let asked = doc("parent: PROJ-1\n");
        let server = doc("parent: PROJ-1\nepic: PROJ-1\n");
        let map = crate::api::normalize::FieldMap::default();
        assert!(differences(&asked, &server, false, &[], &map, true).is_empty());
        // Data Center's epic is a field of its own, and still checked.
        assert_eq!(
            differences(&asked, &server, false, &[], &map, false).len(),
            1
        );
    }

    /// Verify held the server to the file's spelling of a custom value, and
    /// the server spells it its own way: a datetime in the profile's zone, a
    /// cascading select with `self` and `id` on both levels (live run F-016).
    #[test]
    fn verify_compares_custom_values_by_what_they_say() {
        let doc = |custom: &str| {
            crate::doc::IssueDoc::parse(&format!(
                "---\nkey: PROJ-1\nid: '1'\nsummary: s\ncustom:\n{custom}jired: {{}}\n---\n\n# s\n"
            ))
            .unwrap()
        };
        let asked = doc(
            "  customfield_1: 2026-12-24T10:00:00Z\n  customfield_2: {value: EU, child: {value: Paris}}\n",
        );
        let server = doc(concat!(
            "  customfield_1: 2026-12-24T11:00:00.000+0100\n",
            "  customfield_2: {self: 'https://x/1', id: '1', value: EU,",
            " child: {self: 'https://x/2', id: '2', value: Paris}}\n",
        ));
        let found = differences(
            &asked,
            &server,
            false,
            &[],
            &crate::api::normalize::FieldMap::default(),
            true,
        );
        assert!(found.is_empty(), "{found:?}");

        let moved = doc("  customfield_1: 2026-12-24T12:00:00.000+0100\n");
        let found = differences(
            &asked,
            &moved,
            false,
            &[],
            &crate::api::normalize::FieldMap::default(),
            true,
        );
        assert_eq!(
            found.len(),
            2,
            "a different instant still differs: {found:?}"
        );
    }

    /// Cloud's Forge app reads the field and no longer the property; Data
    /// Center's field is refused wherever the edit screen does not carry it,
    /// and the property is not a field. The Cloud fixture has no checklist to
    /// show the first half end to end, so it is pinned here.
    #[test]
    fn a_checklist_goes_to_the_field_on_cloud_and_the_property_on_data_center() {
        use crate::api::Deployment;
        let ChecklistWrite::Field(id, value) =
            checklist_write(Deployment::Cloud, "customfield_10206", "- a\n".into())
        else {
            panic!("Cloud writes the field");
        };
        assert_eq!((id.as_str(), value), ("customfield_10206", json!("- a\n")));
        let ChecklistWrite::Field(_, value) =
            checklist_write(Deployment::Cloud, "customfield_10206", String::new())
        else {
            panic!("Cloud writes the field");
        };
        assert_eq!(value, Value::Null, "a cleared checklist is `null` there");

        let ChecklistWrite::Property(op) =
            checklist_write(Deployment::DataCenter, "customfield_10206", "- a\n".into())
        else {
            panic!("Data Center writes the property");
        };
        assert_eq!(op.kind, "update_checklist");
        assert_eq!(
            op.request["path"],
            "/issue/{key}/properties/com.railsware.SmartChecklist.checklist"
        );
        assert!(matches!(op.action, Action::SetChecklist { ref text } if text == "- a\n"));
    }

    /// The drift this mapping exists to prevent: `assignee` was handled for an
    /// update and absent from a create, so the value went nowhere and the push
    /// reported success. Every editable field must be answered here — sent,
    /// carried by another operation, or refused out loud.
    #[test]
    fn every_editable_field_is_answered_by_the_mapping() {
        let fm = crate::doc::Frontmatter::default();
        for name in crate::doc::frontmatter::EDITABLE {
            let mapped = issue_field(name, &fm, crate::api::Deployment::Cloud, Some("cf_1"));
            if let Mapped::Refused(why) = &mapped {
                // A refusal is a promise to say something useful about it.
                assert!(
                    why.contains(name) || why.contains("Story Points"),
                    "`{name}` is refused without naming itself: {why}"
                );
            }
            // The catch-all arm means a field nobody mapped; it names the field
            // rather than describing it, which is how this test tells them apart.
            assert!(
                !matches!(&mapped, Mapped::Refused(why) if why.ends_with("is not a field jired knows how to send")),
                "`{name}` fell through to the catch-all: add it to `issue_field`"
            );
        }
    }

    /// The snapshot keeps `updated` to the second and the server reports it to
    /// the millisecond, so the same instant reaches this check spelled two
    /// ways. Reading that as "the server changed" refused every push against an
    /// untouched issue, and no amount of pulling cleared it.
    #[test]
    fn an_issue_the_server_has_not_touched_is_not_stale() {
        // The reported case: the snapshot's own timestamp, to the second.
        let base = at("2026-08-28T06:42:10Z");
        assert!(!moved_on(base, base), "equal timestamps are not a change");
        assert!(
            !moved_on(at("2026-08-28T06:42:10.123Z"), base),
            "the same second, reported with the milliseconds the snapshot dropped"
        );
        assert!(
            !moved_on(at("2026-08-28T06:42:10.999Z"), base),
            "still the same second"
        );
        // A snapshot that did keep its milliseconds must not read as behind the
        // truncation of its own value.
        let exact = at("2026-08-28T06:42:10.123Z");
        assert!(!moved_on(exact, exact));
        assert!(!moved_on(at("2026-08-28T06:42:09.500Z"), exact));
    }

    #[test]
    fn a_server_write_after_the_snapshot_is_still_caught() {
        let base = at("2026-08-28T06:42:10Z");
        assert!(moved_on(at("2026-08-28T06:42:11Z"), base));
        assert!(moved_on(at("2026-08-28T06:42:11.001Z"), base));
        assert!(moved_on(at("2026-08-28T09:15:00.480Z"), base));
        // Across the second boundary, which is the tightest a snapshot holding
        // milliseconds can still be told apart from a later write.
        assert!(moved_on(
            at("2026-08-28T06:42:11.001Z"),
            at("2026-08-28T06:42:10.999Z")
        ));
    }

    /// Jira's own flag, not the type's name: an instance names its sub-task
    /// types whatever it likes — the one this was reported against is called
    /// `Analytics sub-task` — and a snapshot too old to carry the flag has to
    /// fall through to the check that runs after the write instead.
    #[test]
    fn a_sub_task_is_recognized_by_the_flag_and_not_by_its_name() {
        assert!(is_subtask(
            &json!({"fields": {"issuetype": {"name": "Analytics sub-task", "subtask": true}}})
        ));
        assert!(!is_subtask(
            &json!({"fields": {"issuetype": {"name": "Task", "subtask": false}}})
        ));
        // Named like one, and not one.
        assert!(!is_subtask(
            &json!({"fields": {"issuetype": {"name": "Sub-task"}}})
        ));
        assert!(!is_subtask(&json!({})));
    }

    fn confirmed(parent: Option<&str>, sprint: &[&str]) -> RemoteIssue {
        RemoteIssue {
            key: "PROJ-142".into(),
            id: "10023".into(),
            updated: at("2026-08-28T06:42:10Z"),
            description: RichText::Empty,
            fields: crate::api::IssueFields {
                parent: parent.map(str::to_string),
                sprint: sprint.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            comments: vec![],
            comment_total: 0,
            worklogs: vec![],
            worklog_total: 0,
            attachments: vec![],
            raw: json!({}),
        }
    }

    /// The reported case, from the side the push can see it from: both calls
    /// answered success and neither changed anything.
    #[test]
    fn a_change_the_server_did_not_make_is_not_applied() {
        let parent = Action::UpdateFields(json!({"parent": {"key": "TSK-301"}}));
        let unchanged = confirmed(Some("TSK-203"), &["TSK Спринт 6"]);
        assert!(unapplied(&parent, &unchanged)
            .expect("the parent did not move")
            .contains("TSK-203"));
        assert!(unapplied(&parent, &confirmed(Some("TSK-301"), &[])).is_none());

        let move_sprint = Action::MoveSprint {
            sprint: Some("9".into()),
            to: Some("TSK Спринт 7".into()),
            from: Some("TSK Спринт 6".into()),
        };
        assert!(unapplied(&move_sprint, &unchanged).is_some());
        assert!(
            unapplied(
                &move_sprint,
                &confirmed(None, &["TSK Спринт 6", "TSK Спринт 7"])
            )
            .is_none(),
            "the sprint it rolled over from is still in the list"
        );
    }

    /// The wizard answers in HTML: a page rendered without complaint is not
    /// evidence, so the move is judged by where the issue then is.
    #[test]
    fn a_re_parenting_is_believed_only_when_the_parent_moved() {
        let moved = Action::MoveParent {
            to: "TSK-301".into(),
        };
        assert!(unapplied(&moved, &confirmed(Some("TSK-301"), &[])).is_none());
        assert!(unapplied(&moved, &confirmed(Some("tsk-301"), &[])).is_none());
        assert!(unapplied(&moved, &confirmed(Some("TSK-203"), &[]))
            .expect("the parent did not move")
            .contains("TSK-203"));
        assert!(unapplied(&moved, &confirmed(None, &[]))
            .expect("the parent did not move")
            .contains("still unset"));
    }

    /// The two moves Jira's wizard has no page for, refused while the edit is
    /// still on screen rather than as the HTML it would answer with.
    #[test]
    fn a_sub_task_needs_a_parent_and_cannot_leave_its_project() {
        assert_eq!(
            subtask_parent("DC-79", &json!({"key": "DC-78"})).unwrap(),
            "DC-78"
        );
        let none = subtask_parent("DC-79", &Value::Null).unwrap_err();
        assert!(
            none.message.contains("without a parent"),
            "{}",
            none.message
        );

        let across = subtask_parent("DC-79", &json!({"key": "OPS-12"})).unwrap_err();
        assert!(
            across.message.contains("another project"),
            "{}",
            across.message
        );
    }

    /// Clearing a field is a change like any other, and "still set" is how the
    /// server says it did not make it.
    #[test]
    fn clearing_a_parent_is_verified_too() {
        let clear = Action::UpdateFields(json!({ "parent": Value::Null }));
        assert!(unapplied(&clear, &confirmed(Some("PROJ-1"), &[])).is_some());
        assert!(unapplied(&clear, &confirmed(None, &[])).is_none());
    }

    /// Jira keeps the sprints an issue was in when they closed, so an issue in
    /// no sprint at all is not what leaving one looks like — what proves the
    /// move is that the sprint it was in is no longer the one it is in.
    #[test]
    fn a_move_to_the_backlog_is_checked_against_where_it_was() {
        let backlog = |from: Option<&str>| Action::MoveSprint {
            sprint: None,
            to: None,
            from: from.map(str::to_string),
        };
        assert!(unapplied(
            &backlog(Some("Sprint 42")),
            &confirmed(None, &["Sprint 42"])
        )
        .is_some());
        assert!(unapplied(&backlog(Some("Sprint 42")), &confirmed(None, &[])).is_none());
        assert!(
            unapplied(
                &backlog(Some("Sprint 42")),
                &confirmed(None, &["Sprint 41"])
            )
            .is_none(),
            "a closed sprint it never left is not the sprint it was moved out of"
        );
    }

    /// A field whose payload and whose rendering are different shapes is not
    /// checked at all: guessing at `{"name": "High"}` against the object with an
    /// id, a self link and an icon that comes back would invent failures, which
    /// is the same silence pointing the other way.
    #[test]
    fn only_what_can_be_compared_without_guessing_is_checked() {
        let priority = Action::UpdateFields(json!({"priority": {"name": "High"}}));
        assert!(unapplied(&priority, &confirmed(None, &[])).is_none());
        assert!(unapplied(
            &Action::Transition {
                to_status: "Done".into()
            },
            &confirmed(None, &[])
        )
        .is_none());
    }

    fn link_types() -> Vec<crate::api::IssueLinkType> {
        let t = |name: &str, inward: &str, outward: &str| crate::api::IssueLinkType {
            id: "1".into(),
            name: name.into(),
            inward: inward.into(),
            outward: outward.into(),
        };
        vec![
            t("Blocks", "is blocked by", "blocks"),
            t("Relates", "relates to", "relates to"),
        ]
    }

    /// The reported case, spelled from the file's side: `TSK-303 is blocked by
    /// TSK-266` must put the *blocker* at the inward end, because Jira's inward
    /// issue is the one that bears the type's outward description.
    #[test]
    fn a_link_direction_resolves_to_the_sides_jira_expects() {
        let types = link_types();

        let (name, self_is_inward) = resolved_link("TSK-303", "is blocked by", &types).unwrap();
        assert_eq!(name, "Blocks");
        assert!(!self_is_inward);
        assert_eq!(
            link_ends("TSK-303", "TSK-266", self_is_inward),
            ("TSK-266".to_string(), "TSK-303".to_string())
        );

        let (name, self_is_inward) = resolved_link("TSK-303", "Blocks", &types).unwrap();
        assert_eq!(name, "Blocks");
        assert!(self_is_inward, "`blocks` reads outward from this issue");
        assert_eq!(
            link_ends("TSK-303", "TSK-310", self_is_inward),
            ("TSK-303".to_string(), "TSK-310".to_string())
        );

        // A symmetric type matches both ways; either side is the same link.
        assert!(resolved_link("TSK-303", "relates to", &types).is_ok());
    }

    /// The refusal is exit 2 at plan time, and it names what the server does
    /// offer — the file's spelling is per instance, not a fixed vocabulary.
    #[test]
    fn an_unknown_link_direction_is_refused_naming_the_known_ones() {
        let err = resolved_link("TSK-303", "depends on", &link_types()).unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 2);
        assert!(err.message.contains("depends on"), "{}", err.message);
        let hint = err.hint.as_deref().unwrap();
        assert!(hint.contains("is blocked by"), "{hint}");
        assert!(hint.contains("blocks"), "{hint}");
    }

    /// An unknown version is exit 2 naming the ones there are; a name the issue
    /// already had is never checked, and neither is the case of a name.
    #[test]
    fn an_unknown_version_is_refused_naming_the_known_ones() {
        let v = |name: &str, archived: bool| crate::api::Version {
            id: name.to_string(),
            name: name.to_string(),
            project_id: None,
            description: None,
            released: false,
            archived,
            start_date: None,
            release_date: None,
        };
        let known = [v("0.4.0", false), v("0.5.0", false), v("0.1.0", true)];
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        let err = unknown_versions(
            "TSK-487",
            "TSK",
            "fix_versions",
            &names(&["0.4.0"]),
            &names(&["0.4.0", "0.9.0"]),
            &known,
        )
        .unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 2);
        assert!(err.message.contains("`0.9.0` is not a version of TSK"));
        // Archived versions are out of every picker, so out of the hint too.
        let hint = err.hint.as_deref().unwrap();
        assert!(hint.starts_with("one of: 0.4.0, 0.5.0 —"), "{hint}");

        // Already on the issue: the server put it there.
        let gone = names(&["0.0.1"]);
        assert!(unknown_versions("TSK-487", "TSK", "fix_versions", &gone, &gone, &known).is_ok());
        assert!(unknown_versions(
            "TSK-487",
            "TSK",
            "fix_versions",
            &[],
            &names(&["0.5.0", "0.1.0"]),
            &known
        )
        .is_ok());
        assert!(unknown_versions(
            "TSK-487",
            "TSK",
            "fix_versions",
            &[],
            &names(&["RC"]),
            &[v("rc", false)]
        )
        .is_ok());
    }

    /// A deletion aims at the link's own id, which only the base snapshot
    /// holds; the pair is matched exactly the way the file was rendered.
    #[test]
    fn a_removed_link_is_found_in_the_snapshot_by_direction_and_key() {
        let raw = json!({"fields": {"issuelinks": [
            {"id": "10500",
             "type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
             "outwardIssue": {"key": "PROJ-150"}},
            {"id": 10501,
             "type": {"name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
             "inwardIssue": {"key": "PROJ-99"}}
        ]}});
        assert_eq!(
            link_id_in(&raw, "blocks", "PROJ-150").as_deref(),
            Some("10500")
        );
        // A numeric id still reads, and the inward side matches its own name.
        assert_eq!(
            link_id_in(&raw, "is blocked by", "PROJ-99").as_deref(),
            Some("10501")
        );
        // The same key under the wrong direction is a different link.
        assert_eq!(link_id_in(&raw, "is blocked by", "PROJ-150"), None);
        assert_eq!(link_id_in(&json!({}), "blocks", "PROJ-150"), None);
    }

    #[test]
    fn exit_code_reflects_the_worst_outcome() {
        let ok = PushReport {
            summary: PushSummary::default(),
            dry_run: false,
            results: vec![],
            stale: vec![],
            groups: None,
            warnings: vec![],
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        };
        assert_eq!(ok.exit_code(), ExitCode::Success);

        let stale = PushReport {
            summary: PushSummary::default(),
            dry_run: false,
            results: vec![],
            stale: vec!["PROJ-1".into()],
            groups: None,
            warnings: vec![],
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        };
        assert_eq!(stale.exit_code(), ExitCode::Conflict);

        let failed = PushReport {
            summary: PushSummary::default(),
            dry_run: false,
            results: vec![IssueResult::failed("PROJ-1", &JiredError::generic("boom"))],
            stale: vec![],
            groups: None,
            warnings: vec![],
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        };
        assert_eq!(failed.exit_code(), ExitCode::Generic);

        // A single kind of failure keeps its own exit code, so a script can
        // tell "the token expired" from "the conversion was lossy".
        let auth = PushReport {
            summary: PushSummary::default(),
            dry_run: false,
            results: vec![IssueResult::failed("PROJ-1", &JiredError::auth("no"))],
            stale: vec![],
            groups: None,
            warnings: vec![],
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        };
        assert_eq!(auth.exit_code(), ExitCode::Auth);

        // Mixed causes have no single right answer, so they stay generic.
        let mixed = PushReport {
            summary: PushSummary::default(),
            dry_run: false,
            results: vec![
                IssueResult::failed("PROJ-1", &JiredError::auth("no")),
                IssueResult::failed("PROJ-2", &JiredError::lossy("no")),
            ],
            stale: vec![],
            groups: None,
            warnings: vec![],
            verify: None,
            permission_scheme: None,
            project_roles: None,
            project_screens: Vec::new(),
        };
        assert_eq!(mixed.exit_code(), ExitCode::Generic);

        // The scheme's failure is a failure of the push like an issue's.
        let mut scheme = PushReport::empty(false);
        scheme.permission_scheme = Some(IssueResult::failed(
            "permission-scheme.toml",
            &JiredError::usage("no such group"),
        ));
        assert_eq!(scheme.exit_code(), ExitCode::Usage);
        scheme.summarize();
        assert_eq!((scheme.summary.ok, scheme.summary.failed), (0, 1));
    }

    #[test]
    fn field_summary_lists_what_changes() {
        let payload = json!({"summary": "x", "labels": ["a"]});
        let names = field_names(&payload);
        assert!(names.contains("summary"));
        assert!(names.contains("labels"));
    }

    #[test]
    fn comment_summaries_are_truncated() {
        assert_eq!(first_line("short"), "short");
        assert_eq!(first_line("a\nb"), "a");
        let long = "x".repeat(100);
        let s = first_line(&long);
        assert_eq!(s.chars().count(), 60);
        assert!(s.ends_with('…'));
    }
}
