//! The flags that say what a binary is and do nothing else: `--changelog`,
//! `--full-changelog` and `--agents-help`. `jired` and `jired-record` both
//! take them.

use crate::cli::cmd::version::{self, VersionArgs};
use crate::error::{ExitCode, Result};
use crate::json::Out;
use clap::Args;
use std::fmt::Write as _;

/// The width the help is laid out for, whatever terminal it is printed on.
const WIDTH: usize = 100;

#[derive(Args, Debug, Clone, Default)]
#[group(multiple = false)]
pub struct AboutArgs {
    /// Print what changed in this version
    #[arg(long)]
    pub changelog: bool,

    /// Print the changelog of every version
    #[arg(long)]
    pub full_changelog: bool,

    /// Print the full specification for agents: how to work with this tool,
    /// and the help of every command
    #[arg(long)]
    pub agents_help: bool,
}

impl AboutArgs {
    /// Whether one of the flags was given, so that no command has to be.
    pub fn is_asked(&self) -> bool {
        self.changelog || self.full_changelog || self.agents_help
    }

    /// Prints what the flags ask for; `spec` is the text of `--agents-help`.
    pub fn print(&self, spec: impl FnOnce() -> String, out: Out) -> Result<ExitCode> {
        if self.agents_help {
            let text = spec();
            out.say(text.trim_end());
            out.emit(
                "agents-help",
                &serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "text": text }),
            );
            return Ok(ExitCode::Success);
        }
        let args = VersionArgs {
            changelog: self.changelog,
            full_changelog: self.full_changelog,
            since: None,
        };
        version::run(&args, out)
    }
}

/// The help of `root` and of every command under it, as Markdown.
///
/// The global options are listed once, under `root`.
pub fn render_reference(root: clap::Command) -> String {
    let mut root = root.term_width(WIDTH);
    let mut text = String::new();
    write_help(&mut root.clone(), &mut text);
    root = root.mut_args(|a| {
        let is_global = a.is_global_set();
        a.hide(is_global)
    });
    root.build();
    write_commands(&mut root, &mut text);
    text
}

fn write_commands(parent: &mut clap::Command, text: &mut String) {
    for cmd in parent.get_subcommands_mut() {
        if cmd.get_name() != "help" {
            write_help(cmd, text);
            write_commands(cmd, text);
        }
    }
}

fn write_help(cmd: &mut clap::Command, text: &mut String) {
    let name = cmd.get_bin_name().unwrap_or(cmd.get_name()).to_string();
    let help = cmd.render_long_help().to_string();
    let _ = write!(text, "## `{name}`\n\n```text\n{}\n```\n\n", help.trim_end());
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// The paths of every command below `cmd`.
    fn paths(cmd: &clap::Command, path: &str, out: &mut Vec<String>) {
        for sub in cmd.get_subcommands() {
            let path = format!("{path} {}", sub.get_name());
            paths(sub, &path, out);
            out.push(path);
        }
    }

    #[test]
    fn the_reference_has_every_command_and_each_global_flag_once() {
        let text = render_reference(crate::cli::Cli::command());
        let mut expected = Vec::new();
        paths(&crate::cli::Cli::command(), "jired", &mut expected);
        assert!(expected.len() > 60, "{expected:?}");
        for path in expected {
            assert!(text.contains(&format!("## `{path}`\n")), "no `{path}`");
        }
        assert_eq!(text.matches("--json-compact\n").count(), 1);
    }
}
