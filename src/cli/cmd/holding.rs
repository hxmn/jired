//! The directory that holds a workspace per project.
//!
//! `init` reads its neighbours there, the instance commands borrow a
//! credential there, and `--all-workspaces` runs a command in each workspace
//! there. It is found, never stored: its workspaces are the directories
//! directly under it that hold a `.jired/config.toml`, listed again on every
//! run, so a workspace made or removed by hand is seen at once and there is
//! no root file to drift from the directories it describes.

use crate::config::file::ConfigFile;
use crate::workspace::Workspace;
use std::path::{Path, PathBuf};

/// A workspace directly under the holding directory, with what its config
/// file says. Every value is `None` when the file does not parse: such a
/// workspace is still listed, because `doctor` is how it gets mended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    /// The directory's own name: what `--dir` takes from the holding directory.
    pub(crate) name: String,
    /// `root.join(name)`, as given.
    pub(crate) dir: PathBuf,
    /// `server.url`, as written.
    pub(crate) url: Option<String>,
    pub(crate) deployment: Option<String>,
    pub(crate) auth_kind: Option<String>,
    pub(crate) email: Option<String>,
    pub(crate) project: Option<String>,
}

/// The workspaces directly under `root`, sorted by path. An unreadable `root`
/// has none.
pub(crate) fn workspaces_under(root: &Path) -> Vec<Member> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();
    dirs.into_iter()
        .filter(|dir| Workspace::at(dir).config_path().is_file())
        .map(|dir| {
            let cfg = ConfigFile::load(&Workspace::at(&dir).config_path()).ok();
            let get = |key: &str| cfg.as_ref().and_then(|c| c.get(key));
            Member {
                name: dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                url: get("server.url"),
                deployment: get("server.deployment"),
                auth_kind: get("auth.kind"),
                email: get("auth.email"),
                project: get("workspace.project"),
                dir,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_under_lists_only_direct_children_with_a_config() {
        let root = tempfile::tempdir().unwrap();
        let config = |dir: &str, body: &str| {
            let state = root.path().join(dir).join(".jired");
            std::fs::create_dir_all(&state).unwrap();
            std::fs::write(state.join("config.toml"), body).unwrap();
        };
        config(
            "ALPHA",
            "[server]\nurl = \"https://jira.corp.example\"\n[workspace]\nproject = \"DC\"\n",
        );
        config("BETA", "not = [valid");
        config("deep/x", "[server]\nurl = \"https://jira.corp.example\"\n");
        std::fs::create_dir_all(root.path().join("notes")).unwrap();

        let found = workspaces_under(root.path());
        let names: Vec<&str> = found.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ALPHA", "BETA"], "{found:?}");
        assert_eq!(found[0].url.as_deref(), Some("https://jira.corp.example"));
        assert_eq!(found[0].project.as_deref(), Some("DC"));
        assert_eq!(found[0].dir, root.path().join("ALPHA"));
        assert_eq!(found[1].url, None, "a config that does not parse");
        assert_eq!(found[1].project, None);
    }

    #[test]
    fn an_unreadable_directory_holds_nothing() {
        assert!(workspaces_under(Path::new("/nonexistent/jired-holding")).is_empty());
    }
}
