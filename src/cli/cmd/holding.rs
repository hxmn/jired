//! The directory that holds a workspace per project.
//!
//! `init` reads its neighbours there, the instance commands borrow a
//! credential there, and `--all-workspaces` runs a command in each workspace
//! there. It is found, never stored: its workspaces are the directories
//! directly under it that hold a `.jired/config.toml`, listed again on every
//! run, so a workspace made or removed by hand is seen at once and there is
//! no root file to drift from the directories it describes.

use crate::cli::cmd::session;
use crate::cli::GlobalArgs;
use crate::config::file::ConfigFile;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use crate::style::{self, BOLD, GREEN, RED};
use crate::workspace::Workspace;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The commands that take `--all-workspaces`, for the root agent docs. `push`
/// is deliberately not one: a push is reviewed one workspace at a time.
pub(crate) const FAN_OUT: &[&str] = &["status", "fetch", "pull", "doctor", "init-agents"];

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

/// The holding directory `--all-workspaces` was asked for in, and its
/// workspaces; or exit 2 saying where the flag works.
pub(crate) fn require(g: &GlobalArgs) -> Result<(PathBuf, Vec<Member>)> {
    // A project named on the command line outranks every workspace's own, and
    // would point all of them at one project.
    if g.project.is_some() {
        return Err(JiredError::usage(
            "`--project` cannot be combined with `--all-workspaces`: each workspace keeps \
             its own project",
        ));
    }
    let root = session::root(g)?;
    if session::in_workspace(g, &root) {
        return Err(JiredError::usage(format!(
            "`--all-workspaces` runs from the directory that holds the workspaces, and {} \
             is inside one",
            root.display()
        ))
        .with_detail("dir", root.display().to_string())
        .with_hint("run it from the directory above the workspace"));
    }
    let members = workspaces_under(&root);
    if members.is_empty() {
        return Err(JiredError::usage(format!(
            "`--all-workspaces` found no workspace in the directories under {}",
            root.display()
        ))
        .with_detail("dir", root.display().to_string())
        .with_hint(
            "run it from the directory that holds one workspace per project; \
             `jired init --dir KEY --project KEY` makes one",
        ));
    }
    Ok((root, members))
}

/// `err`, unless it is [`Workspace::discover`] failing in a directory that
/// holds workspaces. Its hint there, `jired init`, would make a workspace on
/// top of the others, when what was meant is one of them — or all of them,
/// which is never guessed. `command` is the subcommand path, `["sprint",
/// "add"]`, asked for only when the error is that one.
pub(crate) fn not_one_itself(
    g: &GlobalArgs,
    command: impl FnOnce() -> Vec<String>,
    err: JiredError,
) -> JiredError {
    if g.dir.is_some() {
        return err;
    }
    let Ok(here) = std::env::current_dir() else {
        return err;
    };
    if err.message != Workspace::not_found(&here).message {
        return err;
    }
    let members = workspaces_under(&here);
    let command = command().join(" ");
    if members.is_empty() || command.is_empty() {
        return err;
    }
    let names: Vec<String> = members.into_iter().map(|m| m.name).collect();
    let mut listed = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > 3 {
        listed.push_str(", ...");
    }
    // `--dir` after the subcommand, as the root agent docs write it, so the
    // command still matches a `jired push:*` permission pattern.
    let mut hint = format!("pick one with `jired {command} --dir KEY` ({listed})");
    if FAN_OUT.contains(&command.as_str()) {
        hint.push_str(&format!(
            ", or run it on all of them with `jired {command} --all-workspaces`"
        ));
    }
    JiredError::usage(format!(
        "{} holds {} but is not one itself",
        here.display(),
        match names.len() {
            1 => "1 jired workspace".to_string(),
            n => format!("{n} jired workspaces"),
        }
    ))
    .with_detail("dir", here.display().to_string())
    .with_detail("workspaces", names)
    .with_hint(hint)
}

/// What one workspace's run came to, as `workspaces-run` reports it.
#[derive(Debug, Serialize)]
pub(crate) struct Ran {
    pub(crate) dir: String,
    pub(crate) project: Option<String>,
    pub(crate) exit: i32,
    /// The command's own document, or the error document when it failed.
    /// `null` outside `--json`, where nothing is kept.
    pub(crate) document: serde_json::Value,
}

/// Run `run` once per workspace under the holding directory and report each,
/// as one `workspaces-run` document under `--json`.
pub(crate) fn fan_out(
    g: &GlobalArgs,
    out: Out,
    command: &'static str,
    run: impl Fn(&GlobalArgs, Out) -> Result<ExitCode>,
) -> Result<ExitCode> {
    let (_, members) = require(g)?;
    let (ran, worst) = run_each(g, out, &members, run);
    finish(out, command, &ran, None);
    Ok(worst)
}

/// Run `run` in each of `members`, one after another, in their own section
/// of the human output. A workspace that fails does not stop the rest.
/// Returns what each came to and the highest exit code among them: exit codes
/// have no order of severity, and the highest is one the docs can state.
pub(crate) fn run_each(
    g: &GlobalArgs,
    out: Out,
    members: &[Member],
    run: impl Fn(&GlobalArgs, Out) -> Result<ExitCode>,
) -> (Vec<Ran>, ExitCode) {
    // The variable outranks a workspace's config in the resolver, so it
    // quietly points every workspace at one project; it cannot be refused,
    // having other uses, but it can be said.
    if let Ok(env) = std::env::var("JIRED_PROJECT") {
        for m in members {
            if let Some(own) = m.project.as_deref().filter(|p| *p != env) {
                out.warn(format!(
                    "JIRED_PROJECT={env} overrides {}'s own project {own}",
                    m.name
                ));
            }
        }
    }

    let mut ran = Vec::new();
    let mut worst = ExitCode::Success;
    for m in members {
        let mut inner = g.clone();
        inner.dir = Some(m.dir.clone());
        let (code, document) = if out.json {
            let (result, doc) = crate::json::capture(|| run(&inner, out));
            match result {
                Ok(code) => (code, doc.unwrap_or(serde_json::Value::Null)),
                Err(e) => (e.exit_code(), crate::json::error_document(&e)),
            }
        } else {
            out.say(style::out(
                BOLD,
                format!("==> {} ({})", m.name, m.project.as_deref().unwrap_or("—")),
            ));
            let code = match run(&inner, out) {
                Ok(code) => code,
                Err(e) => {
                    out.report_error(&e);
                    e.exit_code()
                }
            };
            out.say("");
            (code, serde_json::Value::Null)
        };
        if code.as_i32() > worst.as_i32() {
            worst = code;
        }
        ran.push(Ran {
            dir: m.name.clone(),
            project: m.project.clone(),
            exit: code.as_i32(),
            document,
        });
    }
    (ran, worst)
}

/// The closing summary, a line per workspace, and the `workspaces-run`
/// document. `checks` are `doctor`'s checks across the workspaces.
pub(crate) fn finish(
    out: Out,
    command: &'static str,
    ran: &[Ran],
    checks: Option<serde_json::Value>,
) {
    let width = ran.iter().map(|r| r.dir.chars().count()).max().unwrap_or(0);
    for r in ran {
        let verdict = match r.exit {
            0 => style::out(GREEN, "ok"),
            n => {
                let kind = ExitCode::ALL
                    .iter()
                    .find(|(c, _, _)| c.as_i32() == n)
                    .and_then(|(_, kind, _)| *kind)
                    .unwrap_or("error");
                style::out(RED, format!("exit {n} ({kind})"))
            }
        };
        out.say(format!("{:<width$}  {verdict}", r.dir));
    }
    let failed = ran.iter().filter(|r| r.exit != 0).count();
    out.say(match failed {
        0 => format!("{} workspace(s)", ran.len()),
        f => format!("{} workspace(s), {f} failed", ran.len()),
    });

    let mut doc = serde_json::json!({ "command": command, "results": ran });
    if let Some(checks) = checks {
        doc["checks"] = checks;
    }
    out.emit("workspaces-run", &doc);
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

    /// The root docs name these; each has to take the flag they promise.
    #[test]
    fn every_fan_out_command_takes_the_flag() {
        use clap::CommandFactory;
        let cli = crate::cli::Cli::command();
        for name in FAN_OUT {
            let sub = cli.find_subcommand(name).expect("a subcommand");
            assert!(
                sub.get_arguments()
                    .any(|a| a.get_long() == Some("all-workspaces")),
                "`jired {name}` has no --all-workspaces"
            );
        }
    }

    #[test]
    fn an_unreadable_directory_holds_nothing() {
        assert!(workspaces_under(Path::new("/nonexistent/jired-holding")).is_empty());
    }
}
