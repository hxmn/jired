use crate::sandbox;
use crate::workspace::Ws;
use serde_json::Value;
use tempfile::TempDir;

/// Run a command with extra environment, returning its parsed JSON stdout.
fn json_with(ws: &Ws, env: &[(&str, &str)], args: &[&str]) -> Value {
    let mut cmd = ws.cmd(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.arg("--json").output().expect("run");
    assert!(
        out.status.success(),
        "`jired {}` failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("json")
}

/// `--config FILE` is read inside a workspace too, before the workspace's
/// own file: there it was ignored, and a setting in it never took effect.
#[test]
fn a_config_file_named_by_flag_is_read_inside_a_workspace() {
    let ws = Ws::new();
    ws.init();
    let extra = ws.home.path().join("other.toml");
    std::fs::write(&extra, "[links]\nmode = \"stub\"\n").unwrap();
    let flag = extra.display().to_string();
    let got = ws.json(&["config", "get", "links.mode", "--config", &flag]);
    assert_eq!(got["value"], "stub", "{got}");
    assert_eq!(got["source"], "extra-config", "{got}");

    let got = ws.json(&["config", "get", "links.mode"]);
    assert_eq!(got["source"], "local-config", "{got}");
}

/// The commands that mend a broken config have to run with one: `config
/// path`, `config edit` and `doctor` exited 2 on a file that did not parse.
#[test]
fn a_broken_config_does_not_lock_out_what_mends_it() {
    let ws = Ws::new();
    ws.init();
    let config = ws.path().join(".jired/config.toml");
    let good = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("{good}\n[[[ not toml\n")).unwrap();

    let path = ws.json(&["config", "path"]);
    assert!(
        path["file"].as_str().unwrap().ends_with("config.toml"),
        "{path}"
    );
    let out = ws.cmd(&["doctor", "--dry-run", "--json"]).output().unwrap();
    let doc: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    assert!(doc.to_string().contains("config edit"), "{doc}");
}

/// A key under a value, a misspelled table, a yes-or-no that is neither:
/// a panic, silence and a quiet "no" before.
#[test]
fn config_mistakes_are_said_rather_than_crashed_on_or_ignored() {
    let ws = Ws::new();
    ws.init();
    let config = ws.path().join(".jired/config.toml");
    let good = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("checklist = \"x\"\n{good}\n[tsl]\ninsecure = true\n"),
    )
    .unwrap();

    let err = ws.json_err(&["config", "set", "checklist.field", "Checklist"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("checklist"),
        "{err}"
    );

    let got = ws.json(&["config", "get", "links.mode"]);
    assert!(
        got["warnings"].to_string().contains("tsl.insecure"),
        "{got}"
    );
}

/// With no keychain reachable, the credential belongs to the workspace — and
/// `init` writes down which store it actually used, so nothing has to guess.
#[test]
fn credentials_default_to_the_workspace_when_there_is_no_keychain() {
    let ws = Ws::new();
    let report = ws.init();
    assert_eq!(report["account"]["secret_location"], "local_db");
    assert_eq!(report["account"]["secret_storage"], "encrypted_blob");
    assert!(ws
        .read(".jired/config.toml")
        .contains("storage = \"local_db\""));
    assert_eq!(ws.json(&["whoami"])["secret_location"], "local_db");
}

/// `creds.storage` is a decision, not a description: changing it moves the
/// credential rather than making the user authenticate again.
// Windows finds the config directory through the shell, not the environment (SPEC-0014).
#[cfg(not(windows))]
#[test]
fn doctor_moves_the_credential_when_creds_storage_changes() {
    let ws = Ws::new();
    let home = TempDir::new().unwrap();
    let xdg = home.path().to_str().unwrap();
    ws.init();
    // The directory follows `XDG_CONFIG_HOME` on Linux and `HOME` on macOS (SPEC-0014).
    let global = json_with(
        &ws,
        &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)],
        &["config", "path", "--global"],
    );
    let credentials =
        std::path::Path::new(global["file"].as_str().unwrap()).with_file_name("credentials.toml");

    json_with(
        &ws,
        &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)],
        &["config", "set", "creds.storage", "user-config"],
    );
    let report = json_with(&ws, &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)], &["doctor"]);
    assert_eq!(report["problems"], 0);
    let check = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "credentials")
        .unwrap()
        .clone();
    assert_eq!(check["status"], "fixed");

    let file = std::fs::read_to_string(&credentials).expect("the credential file was written");
    assert!(file.contains("fixture.invalid"), "{file}");
    assert!(
        !file.contains("fixture-token"),
        "the token is not in the clear"
    );

    let who = json_with(&ws, &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)], &["whoami"]);
    assert_eq!(who["secret_location"], "user_config");

    json_with(&ws, &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)], &["pull"]);

    json_with(
        &ws,
        &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)],
        &["config", "set", "creds.storage", "local_db"],
    );
    json_with(&ws, &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)], &["doctor"]);
    let file = std::fs::read_to_string(&credentials).unwrap();
    assert!(!file.contains("fixture.invalid"), "{file}");
    assert_eq!(
        json_with(&ws, &[("XDG_CONFIG_HOME", xdg), ("HOME", xdg)], &["whoami"])["secret_location"],
        "local_db"
    );
}

/// The point of the user-config store: one credential, many workspaces.
// Windows finds the config directory through the shell, not the environment (SPEC-0014).
#[cfg(not(windows))]
#[test]
fn a_second_workspace_reuses_a_credential_from_the_user_config_store() {
    let first = Ws::new();
    let home = TempDir::new().unwrap();
    let xdg = home.path().to_str().unwrap();
    // `HOME` too: macOS keeps the user config under it and ignores XDG (SPEC-0014).
    let env: &[(&str, &str)] = &[
        ("XDG_CONFIG_HOME", xdg),
        ("HOME", xdg),
        ("JIRED_CREDS_STORAGE", "user_config"),
    ];

    let report = json_with(&first, env, &["init", "--no-pull"]);
    assert_eq!(report["account"]["secret_location"], "user_config");

    let second = Ws::new();
    let mut cmd = second.cmd(&["init", "--no-pull", "--json"]);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.env_remove("JIRED_TOKEN").output().unwrap();
    assert!(
        out.status.success(),
        "the shared credential should have been reused: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["account"]["secret_location"], "user_config");
    assert_eq!(report["account"]["display_name"], "Ilya A");
}

/// Asking for a store that cannot work has to fail, not quietly use another one:
/// `creds.storage = keychain` that silently wrote a file would be a lie.
#[test]
fn an_unavailable_keychain_is_refused_rather_than_downgraded() {
    let ws = Ws::new();
    let mut cmd = ws.cmd(&["init", "--no-pull", "--json"]);
    let out = cmd.env("JIRED_CREDS_STORAGE", "keychain").output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["kind"], "auth");
    assert!(err["hint"].as_str().unwrap().contains("creds.storage"));
}

#[test]
fn an_unknown_credential_store_is_rejected_when_it_is_set() {
    let ws = Ws::new();
    ws.init();
    let out = ws
        .cmd(&["config", "set", "creds.storage", "somewhere-else"])
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// `add` is for lists; saying it to a single-valued setting is a mistake worth
/// catching where the typo is still on screen.
#[test]
fn config_add_refuses_a_setting_that_holds_one_value() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["config", "add", "server.url", "https://x"], 2);
    assert!(err["message"].as_str().unwrap().contains("single value"));
    assert!(err["hint"].as_str().unwrap().contains("config set"));

    let err = ws.json_err(&["config", "add", "nonsense.key", "x"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("unknown config key"));
}

/// Config has to work before `init`, or the documented way to choose a
/// credential store for a machine cannot be followed.
// Windows finds the config directory through the shell, not the environment (SPEC-0014).
#[cfg(not(windows))]
#[test]
fn config_works_before_a_workspace_exists() {
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();

    let out = sandbox::jired(&sandbox::process_home())
        .current_dir(dir.path())
        .env("XDG_CONFIG_HOME", &home)
        .args(["config", "set", "creds.storage", "user_config", "--global"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let path = sandbox::jired(&sandbox::process_home())
        .current_dir(dir.path())
        .env("XDG_CONFIG_HOME", &home)
        .args(["config", "path", "--global"])
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&path.stdout);
    assert!(shown.contains("config.toml"), "{shown}");
}

/// A bad value used to be accepted and only surface at the next command that
/// happened to read it.
#[test]
fn config_set_rejects_a_value_the_setting_cannot_take() {
    let ws = Ws::new();
    ws.init();

    let err = ws.json_err(&["config", "set", "attachments.max_upload", "lots"], 2);
    assert_eq!(err["kind"], "usage");
    assert_eq!(err["details"]["key"], "attachments.max_upload");

    let out = ws.cmd(&["config", "get", "server.urls"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("server.url"), "{stderr}");
}

/// The connection flags were global and silently ignored everywhere but init,
/// which reads like switching servers when it does nothing of the kind.
#[test]
fn connection_flags_are_rejected_outside_init() {
    let ws = Ws::new();
    ws.init();

    let out = ws
        .cmd(&["status", "--url", "https://elsewhere.invalid"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--url"), "{stderr}");
}
