//! Workspace layout, the run lock, and `.gitignore` upkeep [M1.4].
//!
//! All machine state lives in `.jired/` at the workspace root (decision D1):
//! one gitignore entry, one 0700 boundary, and nothing scattered among the
//! user's issue files.

use crate::error::{JiredError, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const STATE_DIR: &str = ".jired";
pub const CONFIG_FILE: &str = "config.toml";
pub const SESSION_DB: &str = "session.db";
pub const STATE_DB: &str = "state.db";
pub const LOCK_FILE: &str = "lock";
/// Certificate the user chose to trust for this workspace during `init`.
pub const TRUSTED_CA: &str = "trusted-ca.pem";
pub const LOGS_DIR: &str = "logs";
pub const TEMPLATES_DIR: &str = "templates";

const GITIGNORE_BEGIN: &str = "# BEGIN jired";
const GITIGNORE_END: &str = "# END jired";

#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    /// A workspace rooted at `root`, whether or not it is initialized yet.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Find the workspace containing `start` by walking up to the first
    /// directory holding `.jired/`, mirroring how git discovers a repository.
    pub fn discover(start: &Path) -> Result<Self> {
        let start = if start.is_absolute() {
            start.to_path_buf()
        } else {
            std::env::current_dir()?.join(start)
        };
        let mut dir = start.as_path();
        loop {
            if dir.join(STATE_DIR).is_dir() {
                return Ok(Self::at(dir));
            }
            match dir.parent() {
                Some(p) => dir = p,
                None => return Err(Self::not_found(&start)),
            }
        }
    }

    /// The error [`Workspace::discover`] fails with from `start`. The CLI
    /// compares against it to tell this failure from the other usage errors,
    /// and says something better in a directory that holds workspaces.
    pub fn not_found(start: &Path) -> JiredError {
        JiredError::usage(format!(
            "no jired workspace found in {} or any parent directory",
            start.display()
        ))
        .with_detail("dir", start.display().to_string())
        .with_hint("run `jired init` to create one")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn state_dir(&self) -> PathBuf {
        self.root.join(STATE_DIR)
    }
    pub fn config_path(&self) -> PathBuf {
        self.state_dir().join(CONFIG_FILE)
    }
    pub fn session_db_path(&self) -> PathBuf {
        self.state_dir().join(SESSION_DB)
    }
    pub fn state_db_path(&self) -> PathBuf {
        self.state_dir().join(STATE_DB)
    }
    pub fn lock_path(&self) -> PathBuf {
        self.state_dir().join(LOCK_FILE)
    }
    pub fn trusted_ca_path(&self) -> PathBuf {
        self.state_dir().join(TRUSTED_CA)
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.state_dir().join(LOGS_DIR)
    }
    pub fn templates_dir(&self) -> PathBuf {
        self.state_dir().join(TEMPLATES_DIR)
    }

    pub fn is_initialized(&self) -> bool {
        self.state_dir().is_dir()
    }

    /// Create `.jired/` and its subdirectories, restricting the directory mode
    /// on unix because it holds credentials.
    pub fn create(&self) -> Result<()> {
        let dir = self.state_dir();
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(self.logs_dir())?;
        fs::create_dir_all(self.templates_dir())?;
        restrict_dir_mode(&dir)?;
        Ok(())
    }

    /// Take the exclusive run lock; only one jired may mutate a workspace.
    pub fn lock(&self) -> Result<WorkspaceLock> {
        WorkspaceLock::acquire(&self.lock_path())
    }

    /// Ensure `.gitignore` ignores `.jired/`, editing only our sentinel block.
    ///
    /// Returns true when the file was changed, so `init` can report it.
    pub fn ensure_gitignore(&self) -> Result<bool> {
        let path = self.root.join(".gitignore");
        let existing = fs::read_to_string(&path).unwrap_or_default();
        let block = format!(
            "{GITIGNORE_BEGIN}\n\
             # jired machine state: credentials, sync database, logs.\n\
             /{STATE_DIR}/\n\
             {GITIGNORE_END}\n"
        );

        let updated = match (existing.find(GITIGNORE_BEGIN), existing.find(GITIGNORE_END)) {
            (Some(start), Some(end)) if end > start => {
                let end = end + GITIGNORE_END.len();
                let end = existing[end..]
                    .find('\n')
                    .map(|n| end + n + 1)
                    .unwrap_or(existing.len());
                let mut s = String::with_capacity(existing.len());
                s.push_str(&existing[..start]);
                s.push_str(&block);
                s.push_str(&existing[end..]);
                s
            }
            _ => {
                let mut s = existing.clone();
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(&block);
                s
            }
        };

        if updated == existing {
            return Ok(false);
        }
        write_atomic(&path, updated)?;
        Ok(true)
    }
}

/// Advisory exclusive lock over a workspace, released on drop.
#[derive(Debug)]
pub struct WorkspaceLock {
    file: File,
}

impl WorkspaceLock {
    fn acquire(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)?;

        if let Err(reason) = file.try_lock() {
            // The holder records its pid; a dead pid means a crashed run, and
            // the OS has already released the advisory lock for us, so a stale
            // lock *file* never blocks anyone.
            // The pid and start time go in the *message*: they used to be
            // details only, which the human renderer never prints, so the hint
            // told people to go and check something they could not see.
            let holder = read_holder(path);
            let who = match &holder {
                Some((pid, since)) if since.is_empty() => format!(" (pid {pid})"),
                Some((pid, since)) => format!(" (pid {pid}, started {since})"),
                None => String::new(),
            };
            let mut err = JiredError::locked(format!(
                "another jired process{who} is using this workspace"
            ))
            // Not "delete the lock file": the OS releases an advisory lock when
            // its holder dies, so being blocked means that process is genuinely
            // still running, and deleting the file would only lose the record of
            // who holds it.
            .with_hint("wait for it to finish — the lock is released automatically")
            .with_detail("reason", reason.to_string());
            if let Some((pid, since)) = holder {
                err = err.with_detail("pid", pid).with_detail("since", since);
            }
            return Err(err);
        }

        let mut f = &file;
        f.set_len(0)?;
        let _ = write!(
            f,
            "{}\n{}\n",
            std::process::id(),
            chrono::Utc::now().to_rfc3339()
        );
        let _ = f.flush();

        Ok(Self { file })
    }
}

impl Drop for WorkspaceLock {
    /// Unlocks and leaves the file. Removing it let two processes hold the
    /// lock at once: one that had opened the file before it went locked the
    /// unlinked copy, and the next made a new file and locked that. A file
    /// left behind blocks nobody, as a crashed run's does.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn read_holder(path: &Path) -> Option<(u32, String)> {
    let mut buf = String::new();
    File::open(path).ok()?.read_to_string(&mut buf).ok()?;
    let mut lines = buf.lines();
    let pid = lines.next()?.trim().parse().ok()?;
    let since = lines.next().unwrap_or("").trim().to_string();
    Some((pid, since))
}

#[cfg(unix)]
pub fn restrict_dir_mode(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o700);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
pub fn restrict_dir_mode(_path: &Path) -> Result<()> {
    Ok(())
}

/// Force 0600 on a file holding secrets, reporting whether it had to be fixed.
#[cfg(unix)]
pub fn restrict_file_mode(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    let mode = perms.mode() & 0o777;
    if mode == 0o600 {
        return Ok(false);
    }
    perms.set_mode(0o600);
    fs::set_permissions(path, perms)?;
    Ok(true)
}

#[cfg(not(unix))]
pub fn restrict_file_mode(_path: &Path) -> Result<bool> {
    Ok(false)
}

/// Replace `path` with `bytes` so that it is either the old file or the new
/// one, never a part of either.
///
/// A plain `fs::write` truncates the file first, and a crash, a full disk or
/// a killed process after that left an issue file holding unpushed edits
/// half written, or an attachment cut short that then read as downloaded.
/// The bytes go to a hidden file beside the target — the same filesystem,
/// so the rename is atomic — are flushed, and are renamed over it. A file
/// that exists keeps its permissions.
pub fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write_replacing(path, bytes.as_ref(), None)
}

/// [`write_atomic`] for a file only its owner may read, created that way: a
/// credential written first and restricted afterwards was readable in
/// between.
pub fn write_private(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write_replacing(path, bytes.as_ref(), Some(0o600))
}

fn write_replacing(path: &Path, bytes: &[u8], mode: Option<u32>) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(
        ".{name}.jired-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(mode) = mode {
            options.mode(mode);
        }
    }
    let written = (|| {
        let mut file = options.open(&temp)?;
        if mode.is_none() {
            if let Ok(meta) = fs::metadata(path) {
                file.set_permissions(meta.permissions())?;
            }
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
        return written;
    }
    // The rename is durable only once the directory entry is; a directory
    // that cannot be opened for this (Windows) has nothing to sync.
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The new bytes replace the old whole, an existing file keeps its mode,
    /// a private one is created private, and nothing is left beside it.
    #[test]
    fn an_atomic_write_replaces_the_file_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PROJ-1. A.md");
        fs::write(&path, "old text that is longer").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        write_atomic(&path, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let secret = dir.path().join("credentials.toml");
        write_private(&secret, "s").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
            assert_eq!(
                fs::metadata(&secret).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    /// A write that cannot finish leaves the old file as it was.
    #[test]
    fn a_write_that_fails_leaves_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "kept").unwrap();
        // A directory where the file is cannot be renamed over.
        let blocked = dir.path().join("sub");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("x"), "x").unwrap();
        assert!(write_atomic(&blocked, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "kept");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn create_makes_layout_and_restricts_mode() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        assert!(ws.state_dir().is_dir());
        assert!(ws.logs_dir().is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(ws.state_dir()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn discover_walks_up_to_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        let nested = dir.path().join("sprints").join("Sprint 42");
        fs::create_dir_all(&nested).unwrap();
        let found = Workspace::discover(&nested).unwrap();
        assert_eq!(
            found.root().canonicalize().unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn discover_without_workspace_is_a_usage_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = Workspace::discover(dir.path()).unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 2);
    }

    #[test]
    fn second_lock_holder_is_rejected_with_exit_8() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        let _held = ws.lock().unwrap();
        let err = ws.lock().unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 8);
        // Windows does not let another handle read a file locked this way,
        // so there the holder's pid cannot be told.
        #[cfg(not(windows))]
        assert_eq!(err.details["pid"], std::process::id());
    }

    #[test]
    fn lock_is_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        drop(ws.lock().unwrap());
        let _second = ws.lock().expect("lock should be free after drop");
    }

    /// The file a waiting process already has open is the one the next
    /// holder locks: it stays where it is when a holder lets go.
    #[test]
    fn a_process_that_opened_the_lock_file_contends_for_the_same_lock() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        let first = ws.lock().unwrap();
        let waiting = File::open(ws.lock_path()).unwrap();
        drop(first);
        assert!(ws.lock_path().exists());
        let second = ws.lock().unwrap();
        assert!(waiting.try_lock().is_err(), "two holders of one workspace");
        drop(second);
    }

    #[test]
    fn stale_lock_file_from_a_dead_process_is_reusable() {
        // A crashed run leaves the file behind but not the advisory lock.
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        fs::write(ws.lock_path(), "999999\n2020-01-01T00:00:00Z\n").unwrap();
        let _lock = ws.lock().expect("stale lock file must not block");
    }

    #[test]
    fn gitignore_block_is_idempotent_and_preserves_user_lines() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        fs::write(dir.path().join(".gitignore"), "target/\n").unwrap();

        assert!(ws.ensure_gitignore().unwrap());
        let first = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(first.starts_with("target/\n"));
        assert!(first.contains("/.jired/"));

        assert!(
            !ws.ensure_gitignore().unwrap(),
            "second run must be a no-op"
        );
        assert_eq!(
            first,
            fs::read_to_string(dir.path().join(".gitignore")).unwrap()
        );
        assert_eq!(first.matches(GITIGNORE_BEGIN).count(), 1);
    }

    #[test]
    fn gitignore_block_is_rewritten_in_place_when_stale() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::at(dir.path());
        ws.create().unwrap();
        fs::write(
            dir.path().join(".gitignore"),
            format!("a/\n{GITIGNORE_BEGIN}\nold-entry\n{GITIGNORE_END}\nb/\n"),
        )
        .unwrap();
        assert!(ws.ensure_gitignore().unwrap());
        let text = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(text.contains("a/\n"));
        assert!(text.contains("b/\n"));
        assert!(!text.contains("old-entry"));
        assert_eq!(text.matches(GITIGNORE_BEGIN).count(), 1);
    }
}
