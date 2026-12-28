//! `jired attach` and `jired attachments …` [M3.3, M8].

use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::sync::attachments::{self, STUB_SUFFIX};
use crate::sync::Engine;
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Args, Debug, Clone)]
pub struct AttachArgs {
    /// Issue to attach to: a key, or the path to its file
    pub issue: String,
    /// Files to stage for upload
    #[arg(required = true, value_hint = clap::ValueHint::FilePath)]
    pub files: Vec<PathBuf>,
    /// Upload immediately instead of leaving the files staged
    #[arg(long)]
    pub push: bool,
    #[command(flatten)]
    pub notify: crate::cli::cmd::edit::NotifyArg,
    /// Show the API calls a push would make, send nothing, and leave the
    /// files as they were
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum AttachmentsCmd {
    /// Download attachment contents: every missing file of the issues named,
    /// or one with --name
    Pull(AttachmentsPullArgs),
    /// List known attachments and whether their content is present
    List(AttachmentsListArgs),
    /// Remove downloaded content the server certainly has, to free space
    Prune(AttachmentsPruneArgs),
}

#[derive(Args, Debug, Clone)]
pub struct AttachmentsPullArgs {
    /// Issues to download for: keys or file paths (in an attachless
    /// workspace, these or --all)
    #[arg(value_delimiter = ',')]
    pub issues: Vec<String>,
    /// Only this attachment, by file name or id; repeatable, and needs exactly
    /// one issue
    #[arg(long = "name", value_name = "FILE")]
    pub names: Vec<String>,
    /// Every issue in the workspace
    #[arg(long, conflicts_with = "issues")]
    pub all: bool,
    /// Skip attachments larger than this many bytes (default: no limit)
    #[arg(long)]
    pub max_size: Option<u64>,
    /// Say what would be downloaded and how much, and download nothing
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

#[derive(Args, Debug, Clone)]
pub struct AttachmentsListArgs {
    /// Issues to list for: keys or file paths (default: all)
    #[arg(value_delimiter = ',')]
    pub issues: Vec<String>,
}

#[derive(Args, Debug, Clone)]
pub struct AttachmentsPruneArgs {
    /// Issues to free content for: keys or file paths (these or --all)
    #[arg(value_delimiter = ',')]
    pub issues: Vec<String>,
    /// Every issue in the workspace
    #[arg(long, conflicts_with = "issues")]
    pub all: bool,
    /// List what would be removed, and remove nothing
    #[arg(long, short = 'n')]
    pub dry_run: bool,
}

pub fn run(g: &GlobalArgs, args: &AttachArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    ctx.lock()?;
    let key = crate::project::naming::key_from_input(&args.issue)?;

    let engine = Engine::open(&mut ctx)?;
    let max_upload = ctx
        .resolver
        .resolve_u64("attachments.max_upload")?
        .unwrap_or(50 * 1024 * 1024);

    let files = engine.projector.scan()?;
    let found = files.get(&key).ok_or_else(|| {
        JiredError::usage(format!("{key} is not in this workspace"))
            .with_detail("issue", key.clone())
            .with_hint("run `jired pull` first, or check the key")
    })?;
    let dir = engine.projector.attachment_dir(&found.relative);
    std::fs::create_dir_all(&dir)?;

    let mut staged = Vec::new();
    // What each name held before, for a dry run to put back.
    let mut replaced: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    for source in &args.files {
        // Read through the size check first: copying a file the server will
        // reject just leaves rubbish in the folder.
        let bytes = attachments::check_upload_size(source, max_upload)?;
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| JiredError::usage(format!("{} has no filename", source.display())))?;
        replaced.push((name.to_string(), std::fs::read(dir.join(name)).ok()));
        crate::workspace::write_atomic(&dir.join(name), &bytes)?;
        staged.push(name.to_string());
        out.say(format!(
            "staged {name} ({})",
            crate::sync::render::human_size(bytes.len() as u64)
        ));
    }

    let pushed = if args.push || args.dry_run {
        let report =
            crate::cli::cmd::edit::push_one(&mut ctx, &key, args.dry_run, args.notify.no_notify);
        // The copies existed only for the dry run to plan the uploads from;
        // left in the folder, the next plain `push` uploaded them.
        if args.dry_run {
            for (name, previous) in replaced.iter().rev() {
                let path = dir.join(name);
                match previous {
                    Some(bytes) => crate::workspace::write_atomic(&path, bytes)?,
                    None => std::fs::remove_file(&path)?,
                }
            }
        }
        let report = report?;
        crate::cli::cmd::edit::report_push(&report, out);
        Some(report)
    } else {
        out.say("run `jired push` to upload");
        None
    };

    out.emit(
        "attach",
        &serde_json::json!({
            "key": key,
            "staged": staged,
            "pushed": pushed.is_some(),
            "push": pushed,
        }),
    );
    Ok(match pushed {
        Some(report) => report.exit_code(),
        None => ExitCode::Success,
    })
}

pub fn run_attachments(g: &GlobalArgs, cmd: &AttachmentsCmd, out: Out) -> Result<ExitCode> {
    match cmd {
        AttachmentsCmd::List(args) => list(g, args, out),
        AttachmentsCmd::Pull(args) => pull(g, args, out),
        AttachmentsCmd::Prune(args) => prune(g, args, out),
    }
}

/// Keys from the command line, each one checked against the workspace: a key
/// it does not have is a typo, and skipping it said nothing was there.
fn wanted_keys(
    issues: &[String],
    files: &std::collections::BTreeMap<String, crate::project::FoundFile>,
) -> Result<Vec<String>> {
    let wanted: Vec<String> = issues
        .iter()
        .map(|k| crate::project::naming::key_from_input(k))
        .collect::<Result<_>>()?;
    if let Some(missing) = wanted.iter().find(|k| !files.contains_key(*k)) {
        return Err(
            JiredError::usage(format!("{missing} is not in this workspace"))
                .with_detail("issue", missing.clone())
                .with_hint("run `jired pull` first, or check the key"),
        );
    }
    Ok(wanted)
}

/// Where a file sits, relative to the workspace, as `list` and `pull` report
/// it: the path an agent reads, without rebuilding the folder's name.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn list(g: &GlobalArgs, args: &AttachmentsListArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    let engine = Engine::open(&mut ctx)?;
    let files = engine.projector.scan()?;
    let wanted: Vec<String> = args
        .issues
        .iter()
        .map(|k| crate::project::naming::key_from_input(k))
        .collect::<crate::error::Result<_>>()?;
    let root = engine.projector.root();

    let mut rows = Vec::new();
    let (mut absent, mut absent_bytes) = (0usize, 0u64);
    for row in engine.state.issues()? {
        if !wanted.is_empty() && !wanted.contains(&row.key) {
            continue;
        }
        let Some(file) = files.get(&row.key) else {
            continue;
        };
        let dir = engine.projector.attachment_dir(&file.relative);
        for a in engine.state.attachments(&row.key)? {
            let path = dir.join(&a.filename);
            let present = path.is_file();
            // Three answers, not two: in an attachless workspace there is no
            // stub, and calling the absence one told the reader to look for a
            // file that was never written.
            let held = if present {
                "downloaded"
            } else if attachments::stub_path(&dir, &a.filename).is_file() {
                "stub"
            } else {
                "not downloaded"
            };
            if !present {
                absent += 1;
                absent_bytes += a.size;
            }
            out.say(format!(
                "{:<14} {:<28} {:>10}  {}",
                row.key,
                a.filename,
                crate::sync::render::human_size(a.size),
                held
            ));
            rows.push(serde_json::json!({
                "key": row.key,
                "id": a.id,
                "filename": a.filename,
                "size": a.size,
                "mime": a.mime,
                "author": a.author,
                "created": a.created.as_ref().map(crate::api::model::format_timestamp),
                "downloaded": present,
                "file": present.then(|| relative(root, &path)),
            }));
        }
    }
    if absent > 0 {
        out.say(format!(
            "{absent} not here ({}) — `jired attachments pull ISSUE [--name FILE]` fetches them",
            crate::sync::render::human_size(absent_bytes)
        ));
    }
    out.emit("attachments", &serde_json::json!({ "attachments": rows }));
    Ok(ExitCode::Success)
}

/// One file `pull` is to fetch.
struct Wanted {
    key: String,
    dir: PathBuf,
    attachment: crate::api::RemoteAttachment,
}

fn pull(g: &GlobalArgs, args: &AttachmentsPullArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    let mode = attachments::Mode::from_resolver(&mut ctx.resolver)?;
    if !args.names.is_empty() && args.issues.len() != 1 {
        return Err(
            JiredError::usage("--name picks files of one issue; name exactly one")
                .with_hint("jired attachments pull PROJ-142 --name trace.har"),
        );
    }
    // A workspace that asked to hold no content should not be filled by a
    // bare command that used to mean "everything": the whole workspace has to
    // be asked for in so many words.
    if args.issues.is_empty() && !args.all && mode == attachments::Mode::Attachless {
        return Err(JiredError::usage(
            "this workspace is attachless: name the issues to download for, or pass --all",
        )
        .with_hint(
            "`jired attachments list ISSUE` shows what an issue has; \
             `jired attachments pull ISSUE --name FILE` fetches one file",
        ));
    }
    if !args.dry_run {
        ctx.lock()?;
    }

    let engine = Engine::open(&mut ctx)?;
    let files = engine.projector.scan()?;
    // A key the workspace does not have has always downloaded nothing, and
    // still does; `--name` is new, and a typo there is answered.
    let wanted = if args.names.is_empty() {
        args.issues
            .iter()
            .map(|k| crate::project::naming::key_from_input(k))
            .collect::<Result<Vec<_>>>()?
    } else {
        wanted_keys(&args.issues, &files)?
    };
    // No ceiling by default. `attachments.auto_download_max` governs what a
    // *pull* grabs eagerly; asking for attachments by name is an explicit
    // request, and silently skipping the big ones is the opposite of the answer.
    let max = args.max_size.unwrap_or(u64::MAX);
    let root = engine.projector.root().to_path_buf();

    let mut plan: Vec<Wanted> = Vec::new();
    let mut skipped = Vec::new();
    for row in engine.state.issues()? {
        if !wanted.is_empty() && !wanted.contains(&row.key) {
            continue;
        }
        let Some(file) = files.get(&row.key) else {
            continue;
        };
        let dir = engine.projector.attachment_dir(&file.relative);
        let known = engine.state.attachments(&row.key)?;
        let chosen = if args.names.is_empty() {
            known
        } else {
            pick_by_name(&row.key, &known, &args.names)?
        };

        for a in chosen {
            if dir.join(&a.filename).is_file() {
                continue;
            }
            if a.size > max {
                skipped.push(serde_json::json!({
                    "key": row.key, "filename": a.filename, "size": a.size
                }));
                continue;
            }
            plan.push(Wanted {
                key: row.key.clone(),
                dir: dir.clone(),
                attachment: a,
            });
        }
    }

    let row_of = |w: &Wanted| {
        serde_json::json!({
            "key": w.key,
            "filename": w.attachment.filename,
            "size": w.attachment.size,
            "file": relative(&root, &w.dir.join(&w.attachment.filename)),
        })
    };
    let total: u64 = plan.iter().map(|w| w.attachment.size).sum();
    let skipped_note = if skipped.is_empty() {
        String::new()
    } else {
        format!(", skipped {} over --max-size", skipped.len())
    };

    if args.dry_run {
        for w in &plan {
            out.say(format!(
                "{:<14} {:<28} {:>10}",
                w.key,
                w.attachment.filename,
                crate::sync::render::human_size(w.attachment.size)
            ));
        }
        out.say(format!(
            "would download {} attachment(s), {}{skipped_note}",
            plan.len(),
            crate::sync::render::human_size(total)
        ));
        out.emit(
            "attachments-pull",
            &serde_json::json!({
                "downloaded": plan.iter().map(row_of).collect::<Vec<_>>(),
                "skipped": skipped,
                "dry_run": true,
            }),
        );
        return Ok(ExitCode::Success);
    }

    let mut downloaded = Vec::new();
    // Only now, and only with something to fetch: a run with nothing missing
    // needs no server at all.
    if !plan.is_empty() {
        let client = engine.client(&mut ctx)?;
        for w in &plan {
            // The folder is made by the download that fills it, so a failure
            // leaves no empty one behind.
            attachments::download_one(
                &engine.state,
                client.as_ref(),
                &w.key,
                &w.attachment,
                &w.dir,
            )?;
            // The stub has served its purpose once the content is there.
            let _ = std::fs::remove_file(attachments::stub_path(&w.dir, &w.attachment.filename));
            out.say(format!("{:<14} {}", w.key, w.attachment.filename));
            downloaded.push(row_of(w));
        }
    }

    out.say(format!(
        "downloaded {} attachment(s){skipped_note}",
        downloaded.len(),
    ));
    out.emit(
        "attachments-pull",
        &serde_json::json!({ "downloaded": downloaded, "skipped": skipped, "dry_run": false }),
    );
    Ok(ExitCode::Success)
}

/// The attachments `--name` asked for, by file name or by id: an id is the
/// one way to tell apart two attachments Jira let share a name.
fn pick_by_name(
    key: &str,
    known: &[crate::api::RemoteAttachment],
    names: &[String],
) -> Result<Vec<crate::api::RemoteAttachment>> {
    let mut out: Vec<crate::api::RemoteAttachment> = Vec::new();
    for name in names {
        let Some(a) = known
            .iter()
            .find(|a| &a.filename == name)
            .or_else(|| known.iter().find(|a| &a.id == name))
        else {
            let have: Vec<&str> = known.iter().map(|a| a.filename.as_str()).collect();
            return Err(
                JiredError::usage(format!("{key} has no attachment `{name}`"))
                    .with_detail("issue", key.to_string())
                    .with_detail("attachments", serde_json::json!(have))
                    .with_hint(if have.is_empty() {
                        format!("{key} has no attachments")
                    } else {
                        format!("{key} has: {}", have.join(", "))
                    }),
            );
        };
        if !out.iter().any(|o| o.id == a.id) {
            out.push(a.clone());
        }
    }
    Ok(out)
}

/// A file `prune` removes, or would.
struct Freed {
    key: String,
    dir: PathBuf,
    path: PathBuf,
    size: u64,
    attachment: crate::api::RemoteAttachment,
}

fn prune(g: &GlobalArgs, args: &AttachmentsPruneArgs, out: Out) -> Result<ExitCode> {
    let mut ctx = Context::open(g, out)?;
    if args.issues.is_empty() && !args.all {
        return Err(JiredError::usage(
            "name the issues to free attachment content for, or pass --all",
        )
        .with_hint("jired attachments prune --all --dry-run lists what would go"));
    }
    let mode = attachments::Mode::from_resolver(&mut ctx.resolver)?;
    if !args.dry_run {
        ctx.lock()?;
    }
    let engine = Engine::open(&mut ctx)?;
    let files = engine.projector.scan()?;
    let wanted = wanted_keys(&args.issues, &files)?;

    let mut freed: Vec<Freed> = Vec::new();
    let mut kept = Vec::new();
    let mut unverified = 0usize;
    for row in engine.state.issues()? {
        if !wanted.is_empty() && !wanted.contains(&row.key) {
            continue;
        }
        let Some(file) = files.get(&row.key) else {
            continue;
        };
        let dir = engine.projector.attachment_dir(&file.relative);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let live = engine.state.attachments(&row.key)?;
        let hashes = engine.state.attachment_hashes(&row.key)?;
        let tombstones = engine.state.attachment_tombstones(&row.key)?;
        let staged = attachments::pending_uploads(&engine.state, &row.key, &dir)?;

        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || is_stub(name) {
                continue;
            }
            let mut keep = |reason: &str| {
                kept.push(serde_json::json!({
                    "key": row.key, "filename": name, "reason": reason
                }))
            };
            if staged.contains(&path) {
                keep("staged");
                continue;
            }
            let Some(a) = live.iter().find(|a| a.filename == name) else {
                // Not staged and not live: jired's own copy of an attachment
                // the server dropped, which the next pull removes.
                if tombstones.iter().any(|t| t.filename == name) {
                    keep("deleted in Jira");
                } else {
                    keep("staged");
                }
                continue;
            };
            // Removed only on a hash match with what jired fetched or sent:
            // the size alone cannot tell an edit that kept the length.
            let Some(expected) = hashes.get(&a.id) else {
                unverified += 1;
                keep("unverified");
                continue;
            };
            let bytes = std::fs::read(&path).map_err(crate::error::io_ctx("read", &path))?;
            if &attachments::sha256(&bytes) != expected {
                keep("changed locally");
                continue;
            }
            freed.push(Freed {
                key: row.key.clone(),
                dir: dir.clone(),
                path: path.clone(),
                size: bytes.len() as u64,
                attachment: a.clone(),
            });
        }
    }

    let total: u64 = freed.iter().map(|f| f.size).sum();
    let removed: Vec<serde_json::Value> = freed
        .iter()
        .map(|f| {
            serde_json::json!({
                "key": f.key, "filename": f.attachment.filename, "size": f.size
            })
        })
        .collect();
    // Listed before the question, so what is agreed to is on screen.
    for f in &freed {
        out.say(format!(
            "  remove  {:<14} {:<28} {:>10}",
            f.key,
            f.attachment.filename,
            crate::sync::render::human_size(f.size)
        ));
    }
    for k in &kept {
        out.say(format!(
            "  keep    {:<14} {:<28} ({})",
            k["key"].as_str().unwrap_or_default(),
            k["filename"].as_str().unwrap_or_default(),
            k["reason"].as_str().unwrap_or_default()
        ));
    }
    if unverified > 0 {
        out.hint(format!(
            "jired holds no hash of the server's bytes for {unverified} file(s), so cannot \
             tell them from an edit; remove one by hand and `jired attachments pull ISSUE \
             --name FILE` fetches the server's copy"
        ));
    }
    let report = |dry_run: bool| {
        serde_json::json!({
            "removed": removed, "kept": kept, "freed": total, "dry_run": dry_run
        })
    };

    if freed.is_empty() {
        out.say("nothing to prune");
        out.emit("attachments-prune", &report(args.dry_run));
        return Ok(ExitCode::Success);
    }
    let size = crate::sync::render::human_size(total);
    if args.dry_run {
        out.say(format!("would free {size} in {} file(s)", freed.len()));
        out.emit("attachments-prune", &report(true));
        return Ok(ExitCode::Success);
    }
    let question = format!("remove {} downloaded file(s), {size}?", freed.len());
    if !crate::cli::cmd::prompt::confirm(&question, ctx.yes, ctx.resolver.interactive())? {
        out.say("cancelled — nothing was removed");
        let mut doc = report(false);
        doc["removed"] = serde_json::json!([]);
        doc["freed"] = 0.into();
        doc["cancelled"] = true.into();
        out.emit("attachments-prune", &doc);
        return Ok(ExitCode::Success);
    }

    for f in &freed {
        std::fs::remove_file(&f.path).map_err(crate::error::io_ctx("remove", &f.path))?;
        match mode {
            // The folder goes on telling the truth about what the issue has.
            attachments::Mode::Lazy => attachments::write_stub(&f.dir, &f.attachment)?,
            // Fails, as it should, while anything else is left in it.
            attachments::Mode::Attachless => {
                let _ = std::fs::remove_dir(&f.dir);
            }
        }
    }
    out.say(format!("freed {size} in {} file(s)", freed.len()));
    out.emit("attachments-prune", &report(false));
    Ok(ExitCode::Success)
}

/// True for a placeholder file rather than real content.
pub fn is_stub(name: &str) -> bool {
    name.ends_with(STUB_SUFFIX)
}
