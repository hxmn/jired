//! Attachment files [M3.3, M8].
//!
//! Downloads are lazy by default (decision D5): a workspace of ten thousand
//! issues would otherwise pull gigabytes nobody asked for. Anything above the
//! threshold is represented by a small stub file recording what it is and how
//! to fetch it, so the folder still shows the truth about what the issue has.
//!
//! An attachless workspace (D28) goes further and has a pull write nothing
//! here at all: the metadata every issue payload carries is in `state.db` and
//! in the file's `## Attachments`, and content comes only from
//! `jired attachments pull`. The issue file does not depend on which, so the
//! mode can change without an issue reading as edited.

use crate::api::{JiraApi, RemoteAttachment};
use crate::error::{JiredError, Result};
use crate::store::state::{StateStore, Tombstone};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What a pull keeps of attachment content: `attachments.mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Small files downloaded, the rest stubbed (D5).
    Lazy,
    /// Nothing downloaded, no folder or stub written (D28).
    Attachless,
}

impl Mode {
    /// The one reader of the setting, so that no second call site spells it.
    pub fn from_resolver(resolver: &mut crate::config::Resolver) -> Result<Self> {
        let value = resolver
            .resolve_value("attachments.mode")?
            .unwrap_or_else(|| "lazy".into());
        // Checked here too, not only by `config set`: an environment variable
        // or a hand-edited file never went through it, and an unknown mode
        // read as lazy would download what the user meant to keep out.
        Ok(
            match crate::config::keys::canonicalize("attachments.mode", &value)?.as_str() {
                "attachless" => Mode::Attachless,
                _ => Mode::Lazy,
            },
        )
    }
}

/// What a workspace's attachment folders hold, counted from the disk alone.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub stubs: usize,
    /// Everything else: downloads, uploads and files staged for upload.
    pub files: usize,
    pub bytes: u64,
}

impl Held {
    /// Walk the dot-folders beside the issue files. Offline, and cheap enough
    /// for `config set` to report what a change of mode leaves behind.
    pub fn survey(root: &Path) -> Self {
        let mut held = Held::default();
        let Ok(entries) = std::fs::read_dir(root) else {
            return held;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_folder = name
                .strip_prefix('.')
                .and_then(crate::project::naming::key_from_file_name)
                .is_some();
            if !is_folder || !entry.path().is_dir() {
                continue;
            }
            for file in std::fs::read_dir(entry.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let name = file.file_name().to_string_lossy().into_owned();
                let Ok(meta) = file.metadata() else { continue };
                if !meta.is_file() || name.starts_with('.') {
                    continue;
                }
                if name.ends_with(STUB_SUFFIX) {
                    held.stubs += 1;
                } else {
                    held.files += 1;
                    held.bytes += meta.len();
                }
            }
        }
        held
    }
}

/// Suffix marking a placeholder for content that has not been downloaded.
pub const STUB_SUFFIX: &str = ".jiredstub";

/// What a stub file records, so `attachments pull` needs no other state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stub {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub mime: Option<String>,
    pub author: Option<String>,
    pub note: String,
}

impl Stub {
    fn of(a: &RemoteAttachment) -> Self {
        Self {
            id: a.id.clone(),
            filename: a.filename.clone(),
            size: a.size,
            mime: a.mime.clone(),
            author: a.author.clone(),
            note: "content not downloaded — run `jired attachments pull`".into(),
        }
    }
}

pub fn stub_path(dir: &Path, filename: &str) -> PathBuf {
    dir.join(format!("{filename}{STUB_SUFFIX}"))
}

/// Write the stub that stands for `a` until its content is fetched.
pub fn write_stub(dir: &Path, a: &RemoteAttachment) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(crate::error::io_ctx("create", dir))?;
    crate::workspace::write_atomic(
        &stub_path(dir, &a.filename),
        format!("{}\n", serde_json::to_string_pretty(&Stub::of(a))?),
    )?;
    Ok(())
}

/// Materialise an issue's attachment folder.
///
/// Small files are fetched eagerly because they are cheap and usually the ones
/// an agent wants; everything else becomes a stub.
pub fn sync_folder(
    state: &StateStore,
    client: &dyn JiraApi,
    issue_key: &str,
    dir: &Path,
    auto_download_max: u64,
    warnings: &mut Vec<String>,
) -> Result<usize> {
    let attachments = state.attachments(issue_key)?;
    if attachments.is_empty() {
        return Ok(0);
    }
    std::fs::create_dir_all(dir).map_err(crate::error::io_ctx("create", dir))?;

    let mut downloaded = 0;
    for a in &attachments {
        let real = dir.join(&a.filename);
        let stub = stub_path(dir, &a.filename);

        if real.exists() {
            continue;
        }
        if a.size <= auto_download_max {
            match download_one(state, client, issue_key, a, dir) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&stub);
                    downloaded += 1;
                    continue;
                }
                // A failed download must not lose the record of the file — and
                // must not be a log line either: the user asked for this
                // attachment and needs to know it is not there.
                Err(e) => warnings.push(format!(
                    "{issue_key}: cannot download {}: {}",
                    a.filename, e.message
                )),
            }
        }
        if !stub.exists() {
            write_stub(dir, a)?;
        }
    }
    Ok(downloaded)
}

/// Fetch one attachment's content, verifying and recording its hash.
pub fn download_one(
    state: &StateStore,
    client: &dyn JiraApi,
    issue_key: &str,
    attachment: &RemoteAttachment,
    dir: &Path,
) -> Result<()> {
    let bytes = crate::api::block_on(client.download_attachment(attachment))?;
    if attachment.size > 0 && bytes.len() as u64 != attachment.size {
        return Err(JiredError::network(format!(
            "{}: the download was truncated (expected {} bytes, got {})",
            attachment.filename,
            attachment.size,
            bytes.len()
        ))
        .with_detail("filename", attachment.filename.clone())
        .with_hint("re-run `jired attachments pull` — a truncated download is usually transient"));
    }
    std::fs::create_dir_all(dir).map_err(crate::error::io_ctx("create", dir))?;
    crate::workspace::write_atomic(&dir.join(&attachment.filename), &bytes)?;
    state.mark_attachment_downloaded(issue_key, &attachment.id, &sha256(&bytes))?;
    Ok(())
}

/// Files in the folder that the server does not have yet.
///
/// Anything the user drops in is an upload candidate; stubs and the files they
/// stand for are not. Neither is jired's own copy of an attachment the server
/// has since dropped: the pull that follows removes it, and until then it is
/// told from a file of the user's by its hash, so an edited copy is still
/// offered.
pub fn pending_uploads(state: &StateStore, issue_key: &str, dir: &Path) -> Result<Vec<PathBuf>> {
    let known: std::collections::HashSet<String> = state
        .attachments(issue_key)?
        .into_iter()
        .map(|a| a.filename)
        .collect();
    let tombstones = state.attachment_tombstones(issue_key)?;

    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                return false;
            };
            !name.ends_with(STUB_SUFFIX) && !known.contains(name) && !name.starts_with('.')
        })
        // Hashed only when the name matches, so a status over a large folder
        // reads nothing it did not already.
        .filter(|p| !is_jireds_copy(p, &tombstones))
        .collect();
    out.sort();
    Ok(out)
}

/// Whether `path` is, byte for byte, content jired wrote for an attachment the
/// server no longer lists.
fn is_jireds_copy(path: &Path, tombstones: &[Tombstone]) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let mut matching = tombstones.iter().filter(|t| t.filename == name).peekable();
    if matching.peek().is_none() {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let hash = sha256(&bytes);
    matching.any(|t| t.sha256 == hash)
}

/// Bring an issue's folder level with what the server lists, after a pull has
/// written the issue. Offline: it only removes what jired itself put there.
///
/// jired's own copy of an attachment the server dropped goes, and so does the
/// stub of one; a copy the user changed stays, and from here on is the upload
/// it looks like. A folder this leaves empty goes too, as `pull` would not
/// have made it.
pub fn settle(state: &StateStore, issue_key: &str, dir: &Path) -> Result<()> {
    let live: std::collections::HashSet<String> = state
        .attachments(issue_key)?
        .into_iter()
        .map(|a| a.filename)
        .collect();
    for t in state.attachment_tombstones(issue_key)? {
        let path = dir.join(&t.filename);
        // A live attachment of the same name owns the file now.
        if !live.contains(&t.filename) && is_jireds_copy(&path, std::slice::from_ref(&t)) {
            std::fs::remove_file(&path).map_err(crate::error::io_ctx("remove", &path))?;
        }
        state.forget_attachment(issue_key, &t.id)?;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(stood_for) = name.to_str().and_then(|n| n.strip_suffix(STUB_SUFFIX)) else {
            continue;
        };
        if !live.contains(stood_for) {
            let path = entry.path();
            std::fs::remove_file(&path).map_err(crate::error::io_ctx("remove", &path))?;
        }
    }
    // Fails, as it should, on a folder with anything left in it.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// Refuse an upload that the server would reject anyway, with a clearer message.
pub fn check_upload_size(path: &Path, max: u64) -> Result<Vec<u8>> {
    let bytes = std::fs::read(path)
        .map_err(|e| JiredError::generic(format!("cannot read {}: {e}", path.display())))?;
    if bytes.len() as u64 > max {
        return Err(JiredError::usage(format!(
            "{} is {} but the limit is {}",
            path.display(),
            crate::sync::render::human_size(bytes.len() as u64),
            crate::sync::render::human_size(max)
        ))
        .with_detail("file", path.display().to_string())
        .with_detail("size", bytes.len() as u64)
        .with_detail("limit", max)
        .with_hint("raise attachments.max_upload if the server allows it"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(name: &str, size: u64) -> RemoteAttachment {
        RemoteAttachment {
            id: format!("id-{name}"),
            filename: name.to_string(),
            size,
            mime: Some("text/plain".into()),
            created: None,
            author: None,
            content_url: format!("https://fixture.invalid/{name}"),
        }
    }

    #[test]
    fn a_stub_records_enough_to_fetch_later() {
        let stub = Stub::of(&attachment("trace.har", 2_200_000));
        let text = serde_json::to_string(&stub).unwrap();
        let back: Stub = serde_json::from_str(&text).unwrap();
        assert_eq!(back.filename, "trace.har");
        assert_eq!(back.size, 2_200_000);
        assert!(back.note.contains("attachments pull"));
    }

    #[test]
    fn stub_paths_sit_beside_the_file_they_stand_for() {
        let dir = Path::new("/tmp/.PROJ-1. x");
        assert_eq!(
            stub_path(dir, "trace.har"),
            Path::new("/tmp/.PROJ-1. x/trace.har.jiredstub")
        );
    }

    #[test]
    fn pending_uploads_ignores_stubs_and_known_files() {
        let state = StateStore::in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();

        std::fs::write(dir.path().join("known.txt"), b"x").unwrap();
        std::fs::write(dir.path().join("new-file.txt"), b"y").unwrap();
        std::fs::write(dir.path().join("big.bin.jiredstub"), b"{}").unwrap();
        std::fs::write(dir.path().join(".DS_Store"), b"junk").unwrap();

        // Record `known.txt` as already on the server.
        let issue = crate::api::RemoteIssue {
            key: "P-1".into(),
            id: "1".into(),
            updated: crate::api::model::parse_timestamp("2026-01-01T00:00:00Z").unwrap(),
            description: crate::api::RichText::Empty,
            fields: Default::default(),
            comments: vec![],
            comment_total: 0,
            worklogs: Vec::new(),
            worklog_total: 0,
            attachments: vec![attachment("known.txt", 1)],
            raw: serde_json::json!({
                "key": "P-1", "id": "1",
                "fields": {"updated": "2026-01-01T00:00:00Z"}
            }),
        };
        state.upsert_remote(&issue).unwrap();

        let pending = pending_uploads(&state, "P-1", dir.path()).unwrap();
        let names: Vec<String> = pending
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["new-file.txt"]);
    }

    /// The state of a workspace that downloaded `gone.txt`, whose attachment
    /// the server has since dropped.
    fn with_a_tombstone(dir: &Path, local: &[u8]) -> StateStore {
        let state = StateStore::in_memory().unwrap();
        let mut issue = crate::api::RemoteIssue {
            key: "P-1".into(),
            id: "1".into(),
            updated: crate::api::model::parse_timestamp("2026-01-01T00:00:00Z").unwrap(),
            description: crate::api::RichText::Empty,
            fields: Default::default(),
            comments: vec![],
            comment_total: 0,
            worklogs: Vec::new(),
            worklog_total: 0,
            attachments: vec![attachment("gone.txt", 5)],
            raw: serde_json::json!({
                "key": "P-1", "id": "1",
                "fields": {"updated": "2026-01-01T00:00:00Z", "attachment": [1]}
            }),
        };
        state.upsert_remote(&issue).unwrap();
        state
            .mark_attachment_downloaded("P-1", "id-gone.txt", &sha256(b"bytes"))
            .unwrap();
        issue.attachments.clear();
        issue.raw["fields"]["attachment"] = serde_json::json!([]);
        state.upsert_remote(&issue).unwrap();
        std::fs::write(dir.join("gone.txt"), local).unwrap();
        state
    }

    #[test]
    fn jireds_copy_of_a_dropped_attachment_is_not_an_upload() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_a_tombstone(dir.path(), b"bytes");
        assert!(pending_uploads(&state, "P-1", dir.path())
            .unwrap()
            .is_empty());

        settle(&state, "P-1", dir.path()).unwrap();
        assert!(!dir.path().exists(), "the copy and then the folder go");
        assert!(state.attachment_tombstones("P-1").unwrap().is_empty());
    }

    #[test]
    fn a_changed_copy_of_a_dropped_attachment_is_still_offered() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_a_tombstone(dir.path(), b"edited");
        assert_eq!(pending_uploads(&state, "P-1", dir.path()).unwrap().len(), 1);

        settle(&state, "P-1", dir.path()).unwrap();
        assert!(dir.path().join("gone.txt").is_file());
        assert_eq!(pending_uploads(&state, "P-1", dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn settle_removes_only_stubs_of_what_the_server_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_a_tombstone(dir.path(), b"bytes");
        std::fs::write(stub_path(dir.path(), "old.bin"), b"{}").unwrap();
        std::fs::write(dir.path().join("mine.txt"), b"keep").unwrap();

        settle(&state, "P-1", dir.path()).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["mine.txt"]);
    }

    #[test]
    fn a_missing_folder_has_nothing_to_upload() {
        let state = StateStore::in_memory().unwrap();
        assert!(pending_uploads(&state, "P-1", Path::new("/nope/nowhere"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn an_oversized_upload_is_refused_before_the_request() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.bin");
        std::fs::write(&path, vec![0u8; 2048]).unwrap();

        let err = check_upload_size(&path, 1024).unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 2);
        assert_eq!(err.details["size"], 2048);
        assert_eq!(err.details["limit"], 1024);

        assert_eq!(check_upload_size(&path, 4096).unwrap().len(), 2048);
    }

    #[test]
    fn hashing_is_stable() {
        assert_eq!(sha256(b"abc"), sha256(b"abc"));
        assert_ne!(sha256(b"abc"), sha256(b"abd"));
        assert_eq!(sha256(b"").len(), 64);
    }
}
