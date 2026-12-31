use crate::sandbox;
use crate::workspace::{repo_root, Ws, ISSUE_FILE};
use serde_json::Value;

/// `2026-08-21T10:49:39Z`, checked by shape rather than by parsing: the point is
/// that it is a machine-readable instant, not that today is a particular day.
fn assert_timestamp(value: &str) {
    let bytes = value.as_bytes();
    assert_eq!(value.len(), 20, "not an RFC 3339 second: {value}");
    for (i, b) in bytes.iter().enumerate() {
        let ok = match i {
            4 | 7 => *b == b'-',
            10 => *b == b'T',
            13 | 16 => *b == b':',
            19 => *b == b'Z',
            _ => b.is_ascii_digit(),
        };
        assert!(ok, "unexpected byte at {i} in {value}");
    }
    let year: u32 = value.split('-').next().unwrap().parse().unwrap();
    assert!((2020..2100).contains(&year), "{value}");
}

/// Run with a stdout nobody reads: the pipe's reader is gone before the
/// command writes a byte, as with `jired push | head` once `head` is done.
fn with_stdout_closed(ws: &Ws, args: &[&str]) -> std::process::Output {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    ws.std_cmd(args)
        .stdout(writer)
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap()
}

/// A bug report needs to name the exact binary, so `--version` carries the
/// commit and the build time, not just the release number.
#[test]
fn version_names_the_commit_and_when_it_was_built() {
    let short = sandbox::jired(&sandbox::process_home())
        .arg("-V")
        .output()
        .unwrap();
    let line = String::from_utf8(short.stdout).unwrap();
    let line = line.trim();

    let (name_version, rest) = line.split_once(" (").unwrap_or_else(|| panic!("{line}"));
    assert!(name_version.starts_with("jired "), "{line}");
    let (commit, timestamp) = rest
        .trim_end_matches(')')
        .split_once(' ')
        .unwrap_or_else(|| panic!("{line}"));
    assert!(!commit.is_empty(), "{line}");
    assert_timestamp(timestamp);

    let long = sandbox::jired(&sandbox::process_home())
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8(long.stdout).unwrap();
    let labels: Vec<&str> = text.lines().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(labels, ["jired", "commit:", "built:", "rustc:"], "{text}");
    assert!(
        text.contains(commit),
        "the two forms disagree:\n{line}\n{text}"
    );
}

/// The changelog is compiled in, so an installed binary can say what changed in
/// it without a checkout to read `CHANGELOG.md` out of — and says the same thing
/// whatever the checkout next to it has moved on to.
#[test]
fn the_binary_carries_the_changelog_it_was_built_from() {
    let run = |args: &[&str]| {
        let out = sandbox::jired(&sandbox::process_home())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "`jired {}`", args.join(" "));
        String::from_utf8(out.stdout).unwrap()
    };

    let plain = run(&["version"]);
    for expected in ["commit:", "built:", "rustc:"] {
        assert!(plain.contains(expected), "{expected} missing from\n{plain}");
    }
    assert!(plain.contains("--changelog"), "{plain}");
    assert!(!plain.contains("# Changelog"), "not unless asked:\n{plain}");

    let entry = run(&["version", "--changelog"]);
    let heading = format!("## [{}] — ", env!("CARGO_PKG_VERSION"));
    assert!(entry.starts_with(&heading), "{entry}");
    assert_eq!(entry.matches("\n## ").count(), 0, "one version:\n{entry}");
    assert_eq!(run(&["--changelog"]), entry);

    let printed = run(&["version", "--full-changelog"]);
    assert_eq!(run(&["--full-changelog"]), printed);
    let repo = std::fs::read_to_string(repo_root().join("CHANGELOG.md")).unwrap();
    assert_eq!(printed.trim_end(), repo.trim_end());

    let doc: Value = serde_json::from_str(&run(&["version", "--json"])).unwrap();
    assert_eq!(doc["schema"], "jired/version/1");
    assert_eq!(doc["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(doc["changelog"], Value::Null);

    let asked: Value = serde_json::from_str(&run(&["--full-changelog", "--json"])).unwrap();
    assert_eq!(
        asked["changelog"].as_str().unwrap().trim_end(),
        repo.trim_end()
    );
}

/// Every binary says what it is with the same flags, `docs/CONVENTIONS.md`,
/// rules 65 to 71, and needs no workspace, server or setting to do it.
#[test]
fn every_binary_describes_itself() {
    for name in ["jired", "jired-record"] {
        let run = |args: &[&str]| {
            let out = sandbox::program(name, &sandbox::process_home())
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "`{name} {}`", args.join(" "));
            assert!(out.stderr.is_empty(), "`{name} {}`", args.join(" "));
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(run(&["--version"]).starts_with(&format!("{name} ")));
        assert!(run(&["--changelog"]).starts_with("## ["));
        assert!(run(&["--full-changelog"]).starts_with("# Changelog"));

        let help = run(&["--help"]);
        for flag in [
            "--version",
            "--changelog",
            "--full-changelog",
            "--verbose",
            "--json",
            "--help",
            "--agents-help",
        ] {
            assert!(help.contains(flag), "`{name} --help` has no {flag}");
        }

        let spec = run(&["--agents-help"]);
        assert!(spec.starts_with(&format!("# {name} ")), "{spec}");
        assert!(spec.contains(&format!("\n## `{name}`\n")), "{spec}");
        let doc: Value = serde_json::from_str(&run(&["--agents-help", "--json"])).unwrap();
        assert_eq!(doc["schema"], "jired/agents-help/1");
        assert_eq!(doc["text"].as_str().unwrap().trim_end(), spec.trim_end());
    }
}

/// Agents may run `jired --agents-help` without asking, whatever follows it,
/// so a command beside the flag must not run.
#[test]
fn a_flag_about_the_binary_runs_no_command() {
    let ws = Ws::new();
    let out = ws
        .cmd(&["--agents-help", "init", "--yes"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(out.stdout.starts_with(b"# jired "));
    assert!(!ws.path().join(".jired").exists());
}

/// What an agent whose docs an older jired wrote has to catch up on, and
/// nothing it already knows.
#[test]
fn the_changelog_can_be_read_from_a_version_on() {
    let out = sandbox::jired(&sandbox::process_home())
        .args(["version", "--changelog", "--since", "0.20.0"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("## [0.21.0]"), "{text}");
    assert!(!text.contains("## [0.20.0]"), "{text}");
    assert!(!text.contains("# Changelog"), "{text}");
}

/// In `--json` mode *both* streams must be machine-readable: stdout carries the
/// result document and stderr carries the structured error, nothing else.
/// Narration mixed into stderr would sit alongside the error and make it
/// unparseable, which defeats the point of the flag.
#[test]
fn json_mode_keeps_both_streams_machine_readable() {
    let ws = Ws::new();
    ws.init();

    let out = ws.cmd(&["pull", "--json"]).output().unwrap();
    serde_json::from_slice::<Value>(&out.stdout).expect("stdout is pure JSON");
    assert!(
        out.stderr.is_empty(),
        "a successful --json run must say nothing on stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = ws
        .cmd(&["transition", "PROJ-142", "--to", "Nowhere", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err: Value = serde_json::from_slice(&out.stderr).expect("stderr is pure JSON");
    assert_eq!(err["schema"], "jired/error/1");
}

/// Without `--json` the narration is the whole point, and it goes to stdout.
#[test]
fn human_mode_narrates_on_stdout() {
    let ws = Ws::new();
    ws.init();
    let out = ws.cmd(&["pull"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("new"), "expected a summary: {stdout}");
}

/// The harness's own guarantee: a command never sees the developer's config
/// or credentials. A `--global` write went to the real config directory.
/// Not on Windows, whose config directory is asked of the shell rather than
/// of the environment, so no variable moves it.
#[cfg(not(windows))]
#[test]
fn a_test_command_has_a_home_of_its_own() {
    let ws = Ws::new();
    let out = ws.cmd(&["config", "path", "--global"]).output().unwrap();
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(
        std::path::Path::new(&path).starts_with(ws.home.path()),
        "the user config is {path}, outside {}",
        ws.home.path().display()
    );
}

/// A reader closing the pipe stops the output, not the result: the exit
/// code is the command's own, and an error still reaches stderr. It used to
/// be 0, with nothing said, whatever happened after the reader left.
#[test]
fn a_closed_stdout_keeps_the_exit_code_and_the_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let edited = ws
        .read(ISSUE_FILE)
        .replace("priority: High", "priority: Low");
    ws.write(ISSUE_FILE, &edited);

    let out = with_stdout_closed(&ws, &["diff", "--exit-code"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = with_stdout_closed(&ws, &["show", "PROJ-999"]);
    assert_ne!(out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("PROJ-999"),
        "{out:?}"
    );
}

/// In `--json` mode stderr is the structured error and nothing else: a bad
/// flag printed clap's prose there, and a log warning went out beside a
/// successful document.
#[test]
fn json_mode_keeps_stderr_to_the_structured_error() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["pull", "--nonsense"], 2);
    assert_eq!(err["schema"], "jired/error/1", "{err}");
    assert_eq!(err["kind"], "usage", "{err}");

    std::fs::remove_file(ws.fixtures.join("versions.json")).unwrap();
    let out = ws.cmd(&["fetch", "--json"]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(doc["warnings"].to_string().contains("versions"), "{doc}");
}

/// A command that only prints is its output: in `--json` mode a document,
/// under `--quiet` still printed. `schema push --json` and `init-agents
/// --print --json` wrote nothing and exited 0, and `schema push -q` too.
#[test]
fn what_a_command_prints_is_its_result_under_json_and_quiet() {
    let ws = Ws::new();
    ws.init();
    let doc = ws.json(&["schema", "push"]);
    assert_eq!(doc["schema"], "jired/schema/1", "{doc}");
    assert_eq!(doc["document"]["$id"], "jired/push/1", "{doc}");
    let all = ws.json(&["schema"]);
    assert!(all["schemas"]["push"].is_object(), "{all}");

    let out = ws.cmd(&["schema", "push", "-q"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("jired/push/1"));

    let doc = ws.json(&["init-agents", "--print"]);
    assert!(
        doc["printed"]["CLAUDE.md"]
            .as_str()
            .unwrap()
            .contains("jired"),
        "{doc}"
    );
    assert_eq!(doc["files"], serde_json::json!([]), "{doc}");
}

/// A file that cannot be written is named, with why: `init-agents --json`
/// said only "i/o error".
#[test]
fn an_unwritable_file_is_named_in_the_json_error() {
    let ws = Ws::new();
    ws.init();
    std::fs::remove_file(ws.path().join("AGENTS.md")).ok();
    std::fs::create_dir_all(ws.path().join("AGENTS.md/in-the-way")).unwrap();
    let err = ws.json_err(&["init-agents"], 1);
    let message = err["message"].as_str().unwrap();
    // The system words the reason differently on Unix and Windows (SPEC-0014).
    assert!(
        message.contains("AGENTS.md: "),
        "the file and the reason: {err}"
    );
}

/// Colour is on by default, and both ways of turning it off work.
///
/// The two spellings are not interchangeable to whoever is typing them:
/// `--no-color` is what every other tool calls it, and `--color never` is what
/// this one always called it.
#[test]
fn colour_is_on_by_default_and_can_be_turned_off_either_way() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let printed = |args: &[&str], no_color_env: bool| -> String {
        let mut cmd = ws.cmd(args);
        if no_color_env {
            cmd.env("NO_COLOR", "1");
        }
        let out = cmd.output().expect("run");
        assert!(out.status.success(), "`jired {}` failed", args.join(" "));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    assert!(
        printed(&["log", "--color", "always"], false).contains('\u{1b}'),
        "colour was asked for and not delivered"
    );

    assert!(
        printed(&["log", "--color", "always"], true).contains('\u{1b}'),
        "an explicit --color always should outrank NO_COLOR"
    );

    for args in [
        vec!["log", "--no-color"],
        vec!["log", "--color", "never"],
        vec!["log"],
    ] {
        let text = printed(&args, false);
        assert!(
            !text.contains('\u{1b}'),
            "`jired {}` should print no escapes:\n{text}",
            args.join(" ")
        );
    }
}

/// Naming both is a mistake worth catching, not a precedence rule to remember.
#[test]
fn the_two_colour_flags_refuse_to_be_used_together() {
    let ws = Ws::new();
    ws.init();
    let out = ws
        .cmd(&["log", "--no-color", "--color", "always"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2), "usage error");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--no-color"), "{stderr}");
}

/// What jired prints follows the reader's clock; what it records does not.
///
/// PROJ-142's newest changelog entry is 2026-08-16T12:03:00Z. Read from Tokyo
/// that is the 16th at 21:03, and from New York the 16th at 08:03 — but the
/// JSON says the same thing from either chair, because agents and issue files
/// need one instant rather than one per machine.
// Windows takes its zone from the system, not from `TZ` (SPEC-0014).
#[cfg(not(windows))]
#[test]
fn printed_times_follow_the_readers_timezone_and_json_does_not() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let printed = |zone: &str| -> String {
        let out = ws
            .cmd(&["log", "PROJ-142"])
            .env("TZ", zone)
            .output()
            .expect("run");
        assert!(out.status.success(), "`jired log` failed in {zone}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    assert!(printed("Asia/Tokyo").contains("08-16 18:05–21:03"));
    assert!(printed("America/New_York").contains("08-16 05:05–08:03"));
    assert!(printed("UTC").contains("08-16 09:05–12:03"));
    assert!(!printed("Asia/Tokyo").contains('Z'));

    for zone in ["Asia/Tokyo", "America/New_York", "UTC"] {
        let out = ws
            .cmd(&["log", "PROJ-142", "--json"])
            .env("TZ", zone)
            .output()
            .expect("run");
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            doc["entries"][0]["created"], "2026-08-16T12:03:00Z",
            "the record must not move with whoever reads it ({zone})"
        );
    }
}

/// Six of ten calls in a real session existed only to print a subset of the
/// JSON jired had just built. `--fields` is that subset, without the script.
#[test]
fn fields_projects_the_document_and_keeps_the_schema() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["status", "--fields", "dirty,new_issues"]);
    assert_eq!(out["schema"], "jired/status/1");
    assert_eq!(out.as_object().unwrap().len(), 3, "{out}");

    ws.json(&["label", "add", "regular", "PROJ-142", "PROJ-150"]);
    let out = ws.json(&["push", "--fields", "summary,results.key,results.ok"]);
    assert_eq!(out["summary"]["ok"], 2);
    assert_eq!(out["results"][0]["key"], "PROJ-142");
    assert_eq!(out["results"][0]["ok"], true);
    assert!(out["results"][0].get("ops").is_none(), "{out}");
    assert!(out.get("dry_run").is_none(), "{out}");
}

/// The nulls and empty lists a caller pays for on every call and never reads.
#[test]
fn json_compact_drops_nulls_and_empties() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["label", "add", "regular", "PROJ-142"]);

    let full = ws.json(&["push", "--dry-run"]);
    assert!(full["results"][0]["new_key"].is_null());
    assert!(full["results"][0]
        .as_object()
        .unwrap()
        .contains_key("error"));

    ws.json(&["label", "add", "another", "PROJ-142"]);
    let lean = ws.json(&["push", "--dry-run", "--json-compact"]);
    let result = lean["results"][0].as_object().unwrap();
    assert!(!result.contains_key("new_key"), "{lean}");
    assert!(!result.contains_key("error"), "{lean}");
    assert_eq!(lean["dry_run"], true);
    assert_eq!(lean["schema"], "jired/push/1", "the schema always survives");
}

/// Piping into `head` and quitting early must not look like a crash.
#[test]
fn a_closed_pipe_is_not_an_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    // `head` exits after one line, so the next write gets EPIPE (SPEC-0014).
    let shell = format!(
        "'{}' status --all --no-input | head -1",
        assert_cmd::cargo::cargo_bin("jired").display()
    );
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&shell)
        .current_dir(ws.path())
        .env("JIRED_FIXTURES", &ws.fixtures)
        .env("JIRED_NO_KEYRING", "1")
        .env("JIRED_SECRET_KEY", "test-passphrase")
        .env("JIRED_TOKEN", "fixture-token")
        .env("JIRED_PROJECT", "PROJ")
        .env("JIRED_URL", "https://fixture.invalid")
        .env("JIRED_EMAIL", "ilya@example.com")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked") && !stderr.contains("failed printing to stdout"),
        "a closed pipe must not panic: {stderr}"
    );
}

/// `--quiet` already takes the narration; what it leaves behind is the reason
/// `--silent` exists — the warnings and the log floor. A run that worked says
/// nothing at all, and a run that failed still says why.
#[test]
fn silent_says_nothing_unless_the_command_fails() {
    let ws = Ws::new();
    ws.init();

    let out = ws.cmd(&["pull", "--silent"]).output().unwrap();
    assert!(out.status.success());
    assert!(
        out.stdout.is_empty() && out.stderr.is_empty(),
        "a silent pull that worked has nothing to say:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let loud = ws.cmd(&["pull", "--quiet", "--insecure"]).output().unwrap();
    assert!(
        String::from_utf8_lossy(&loud.stderr).contains("TLS certificate verification is disabled"),
        "--quiet keeps warnings, or this test is pinning the wrong thing"
    );
    let quiet = ws
        .cmd(&["pull", "--silent", "--insecure"])
        .output()
        .unwrap();
    assert!(
        quiet.stderr.is_empty(),
        "--silent takes the warnings too: {}",
        String::from_utf8_lossy(&quiet.stderr)
    );

    let broken = ws
        .cmd(&["pull", "--silent"])
        .arg("--dir")
        .arg(ws.path().join("not-a-workspace"))
        .output()
        .unwrap();
    assert_eq!(broken.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&broken.stderr).contains("no jired workspace"),
        "an exit code with no reason is not something anyone can act on"
    );
}

/// The result document is the machine's channel, not chatter: `--silent` leaves
/// it alone, warnings included.
#[test]
fn silent_keeps_the_json_document_and_the_warnings_in_it() {
    let ws = Ws::new();
    ws.init();

    let out = ws
        .cmd(&["pull", "--silent", "--json", "--insecure"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schema"], "jired/pull/1");
    let warnings = report["warnings"].as_array().expect("the parked warning");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap_or_default().contains("TLS")),
        "{report}"
    );
}
