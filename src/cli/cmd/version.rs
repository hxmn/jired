//! `jired version` — which binary this is, and what changed to make it.
//!
//! `--version` already names the exact source a binary came from. What it could
//! not answer is the question that follows it: *and what is different about
//! this one*. The changelog is compiled in rather than read from disk, because
//! the copy that matters is the one describing the binary in your hand — a
//! `CHANGELOG.md` next to it belongs to whatever the checkout has moved on to,
//! and an installed binary has no checkout at all.

use crate::error::{ExitCode, Result};
use crate::json::Out;
use clap::Args;

/// The changelog as it stood when this binary was built.
pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

#[derive(Args, Debug, Clone, Default)]
pub struct VersionArgs {
    /// Print what changed in this version
    #[arg(long)]
    pub changelog: bool,

    /// Print the changelog of every version, as this binary was built with it
    #[arg(long, conflicts_with = "changelog")]
    pub full_changelog: bool,

    /// With --changelog, every version after this one: `--since 0.18.2`
    ///
    /// What a workspace whose agent docs were written by an older jired needs
    /// to read, and nothing it already knows.
    #[arg(long, value_name = "VERSION", requires = "changelog")]
    pub since: Option<String>,
}

pub fn run(args: &VersionArgs, out: Out) -> Result<ExitCode> {
    let changelog = if args.full_changelog {
        Some(CHANGELOG.to_string())
    } else if let Some(since) = &args.since {
        let since = parse_version(since)?;
        Some(sections(CHANGELOG, |v| v > since.as_slice()))
    } else if args.changelog {
        let current = parse_version(env!("CARGO_PKG_VERSION"))?;
        Some(sections(CHANGELOG, |v| v == current.as_slice()))
    } else {
        None
    };
    match (&changelog, &args.since) {
        (Some(text), Some(since)) if text.trim().is_empty() => {
            out.say(format!("nothing has changed since {since}"));
        }
        (Some(text), _) => out.say(text.trim_end()),
        (None, _) => {
            out.say(format!("jired {}", crate::cli::LONG_VERSION));
            out.hint("`jired version --changelog` for what changed");
        }
    }

    out.emit(
        "version",
        &serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "commit": env!("JIRED_COMMIT"),
            "built": env!("JIRED_BUILD_TIME"),
            "rustc": env!("JIRED_RUSTC"),
            "target": env!("JIRED_TARGET"),
            "changelog": changelog,
        }),
    );
    Ok(ExitCode::Success)
}

/// `0.18.2` as numbers, so `0.9.0` sorts before `0.10.0`.
fn parse_version(text: &str) -> Result<Vec<u64>> {
    text.trim()
        .trim_start_matches('v')
        .split('.')
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| {
            crate::error::JiredError::usage(format!("`{text}` is not a version"))
                .with_hint("a release number, as `jired version` prints it: `0.18.2`")
        })
}

/// The release sections of `changelog` whose version is `wanted`, newest first
/// as the file has them. The preamble about what the file is is left out.
fn sections(changelog: &str, wanted: impl Fn(&[u64]) -> bool) -> String {
    let mut out = String::new();
    let mut keep = false;
    for line in changelog.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            keep = rest
                .split(']')
                .next()
                .and_then(|v| parse_version(v).ok())
                .is_some_and(|v| wanted(&v));
        } else if line.starts_with("## ") {
            keep = false;
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_the_releases_after_the_one_named() {
        let log = "# Changelog\n\npreamble\n\n## [0.10.0] — x\n\nten\n## [0.9.1] — x\n\nnine-one\n## [0.9.0] — x\n\nnine\n";
        let since = |v: &str| {
            let v = parse_version(v).unwrap();
            sections(log, move |other| other > v.as_slice())
        };
        let after = since("0.9.0");
        assert!(
            after.contains("ten") && after.contains("nine-one"),
            "{after}"
        );
        assert!(
            !after.contains("\nnine\n") && !after.contains("preamble"),
            "{after}"
        );
        assert_eq!(since("0.10.0"), "");
        assert_eq!(
            sections(log, |v| v == [0, 9, 1]),
            "## [0.9.1] — x\n\nnine-one\n"
        );
        assert!(parse_version("latest").is_err());
    }

    /// A binary that cannot say what changed in it is the thing this command
    /// exists to prevent, and an empty `include_str!` fails silently.
    #[test]
    fn the_changelog_is_compiled_in() {
        assert!(
            CHANGELOG.starts_with("# Changelog"),
            "{:?}",
            CHANGELOG.lines().next()
        );
        assert!(
            CHANGELOG.contains("## Unreleased") || CHANGELOG.contains("## ["),
            "the changelog has no release sections"
        );
    }
}
