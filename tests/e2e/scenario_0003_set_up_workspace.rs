use crate::sandbox;
use crate::workspace::{Deployment, Ws};
use serde_json::{json, Value};

#[test]
fn init_creates_the_workspace_and_agent_files() {
    let ws = Ws::new();
    let report = ws.init();

    assert_eq!(report["schema"], "jired/init/1");
    assert_eq!(report["account"]["deployment"], "cloud");
    assert_eq!(report["account"]["auth_kind"], "api_token");
    assert_eq!(report["account"]["display_name"], "Ilya A");
    assert_eq!(report["workspace"]["project"], "PROJ");
    assert_eq!(report["state"]["clean"], true, "{report}");

    let config = ws.read(".jired/config.toml");
    for key in [
        "url =",
        "deployment =",
        "kind =",
        "project =",
        "mode =",
        "insecure =",
        "auto_download_max =",
    ] {
        assert!(config.contains(key), "{key} missing from\n{config}");
    }
    assert!(
        config.contains("# Base URL of the Jira instance"),
        "settings are written with their documentation:\n{config}"
    );
    assert_eq!(report["account"]["tls"]["insecure"], false);
    assert!(report["account"]["tls"]["ca_path"].is_null());
    assert!(ws.path().join(".jired/session.db").is_file());
    assert!(ws.path().join(".jired/state.db").is_file());

    let gitignore = ws.read(".gitignore");
    assert!(gitignore.contains("/.jired/"), "{gitignore}");

    for doc in ["CLAUDE.md", "AGENTS.md"] {
        let text = ws.read(doc);
        assert!(
            text.contains("jired push --dry-run"),
            "{doc} lacks the recipe"
        );
        assert!(
            text.contains("exit code 6"),
            "{doc} lacks the exit-code table"
        );
    }

    let files = report["workspace"]["agent_files"].as_array().unwrap();
    let files: Vec<&str> = files.iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(
        files,
        [
            "CLAUDE.md",
            "AGENTS.md",
            ".claude/settings.json",
            ".codex/rules/default.rules"
        ]
    );

    let settings: Value = serde_json::from_str(&ws.read(".claude/settings.json")).unwrap();
    let allow = settings["permissions"]["allow"].as_array().unwrap();
    let allow: Vec<&str> = allow.iter().map(|v| v.as_str().unwrap()).collect();
    assert!(allow.contains(&"Bash(jired status:*)"), "{allow:?}");
    assert!(allow.contains(&"Bash(jired push --dry-run:*)"), "{allow:?}");
    assert!(!allow.contains(&"Bash(jired push:*)"), "{allow:?}");
    assert!(!allow.contains(&"Bash(jired pull:*)"), "{allow:?}");

    let rules = ws.read(".codex/rules/default.rules");
    assert!(
        rules.contains(r#"pattern = ["jired", "status"]"#),
        "{rules}"
    );
    assert!(
        rules.contains(r#"pattern = ["jired", "push", "--dry-run"]"#),
        "{rules}"
    );
    assert!(!rules.contains(r#"pattern = ["jired", "push"]"#), "{rules}");
    // A `prompt` or `forbidden` would overrule a decision that is the user's (ADR-0049).
    assert_eq!(
        rules.matches("decision = \"allow\"").count(),
        rules.matches("prefix_rule(").count()
    );
}

/// A stale agent doc is worse than no agent doc: it reads as authoritative and
/// it is what an agent plans against. So the generated block carries the
/// version that wrote it, `status` says when that is not this binary, and both
/// `init-agents` and `doctor` put it right — in place, without stacking a
/// second block under the first or losing the user's own notes around it.
#[test]
fn a_doc_written_by_another_jired_is_reported_and_replaced() {
    let ws = Ws::new();
    ws.init();

    let status = ws.json(&["status"]);
    assert!(
        status["stale_agent_docs"].as_array().unwrap().is_empty(),
        "{status:#}"
    );
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        ws.read("CLAUDE.md")
            .contains(&format!("<!-- BEGIN jired v{version} -->")),
        "the block records which jired wrote it"
    );

    ws.write(
        "CLAUDE.md",
        "# My notes\n\nkeep me\n\n<!-- BEGIN jired v0.0.1 -->\nancient instructions\n<!-- END jired -->\n",
    );
    ws.write(
        "AGENTS.md",
        "<!-- BEGIN jired -->\nunstamped instructions\n<!-- END jired -->\n\nkeep me too\n",
    );

    let status = ws.json(&["status"]);
    let stale = status["stale_agent_docs"].as_array().unwrap();
    assert_eq!(stale.len(), 2, "{status:#}");
    assert_eq!(stale[0]["file"], "CLAUDE.md");
    assert_eq!(stale[0]["generated_by"], "0.0.1");
    assert_eq!(stale[0]["expected"], version);
    assert_eq!(stale[1]["file"], "AGENTS.md");
    assert!(
        stale[1]["generated_by"].is_null(),
        "a block from before the stamp has no version to name"
    );

    let dry = ws.json(&["doctor", "--dry-run"]);
    let agents = dry["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "agents")
        .expect("an agents check")
        .clone();
    assert_eq!(agents["status"], "would_fix");
    let detail = agents["detail"].as_str().unwrap();
    assert!(
        detail.contains("CLAUDE.md was written by jired 0.0.1"),
        "{detail}"
    );
    assert!(
        detail.contains("AGENTS.md was written by jired an earlier version"),
        "{detail}"
    );
    assert!(
        ws.read("CLAUDE.md").contains("ancient instructions"),
        "a dry run changes nothing"
    );

    ws.json(&["doctor", "--yes"]);
    for (name, note) in [("CLAUDE.md", "keep me"), ("AGENTS.md", "keep me too")] {
        let text = ws.read(name);
        assert!(
            text.contains(note),
            "{name} lost the user's own notes:\n{text}"
        );
        assert!(
            !text.contains("instructions\n<!-- END"),
            "{name} kept the old body"
        );
        assert_eq!(
            text.matches("<!-- BEGIN jired").count(),
            1,
            "{name} has more than one block:\n{text}"
        );
        assert!(
            text.contains(&format!("<!-- BEGIN jired v{version} -->")),
            "{text}"
        );
    }
    assert_eq!(ws.json(&["status"])["stale_agent_docs"], json!([]));
}

/// The flags a scripted caller reaches for first were in `--help` and in no
/// generated table, which left parsing the whole `--json` document by hand
/// looking like the only way through.
#[test]
fn the_generated_docs_carry_the_flags_an_agent_scripts_with() {
    let ws = Ws::new();
    ws.init();
    let doc = ws.read("CLAUDE.md");
    for needle in [
        "--fields",
        "--json-compact",
        "jired diff --stat",
        "--exit-code",
        "--summary-contains",
        "--issue-type",
        "jired transition KEY[,KEY…] --to STATUS",
        "jired set --field FIELD --value VALUE",
        "jired push --resume",
        "--refresh-stale",
        "stale_agent_docs",
    ] {
        assert!(doc.contains(needle), "CLAUDE.md never mentions {needle:?}");
    }
    assert_eq!(doc, ws.read("AGENTS.md"), "both files carry the same block");
}

/// Adding a project beside the ones already set up is one call: the server
/// and the account come from the workspaces next to it, the directory is
/// made, and the output ends on the state rather than on "run status".
#[test]
fn init_beside_a_workspace_needs_only_the_project() {
    let ws = Ws::new();
    let first = ws
        .cmd(&["init", "--dir", "ALPHA", "--no-pull"])
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );

    let out = ws
        .cmd(&["init", "--dir", "DELTA", "--json"])
        .env_remove("JIRED_URL")
        .env_remove("JIRED_EMAIL")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["account"]["base_url"], "https://fixture.invalid");
    assert_eq!(report["account"]["identity"], "ilya@example.com");
    assert_eq!(report["state"]["clean"], true, "{report}");
    assert_eq!(report["state"]["staged_transitions"], json!([]));

    let text = ws
        .cmd(&["status", "--dir", "DELTA"])
        .env_remove("JIRED_URL")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("nothing to push, no conflicts"), "{text}");
}

#[test]
fn init_lists_the_servers_it_cannot_choose_between() {
    let ws = Ws::new();
    let first = ws
        .cmd(&["init", "--dir", "ALPHA", "--no-pull"])
        .output()
        .unwrap();
    assert!(first.status.success());
    std::fs::create_dir_all(ws.path().join("OTHER/.jired")).unwrap();
    std::fs::write(
        ws.path().join("OTHER/.jired/config.toml"),
        "[server]\nurl = \"https://other.example/\"\n",
    )
    .unwrap();

    let out = ws
        .cmd(&["init", "--dir", "DELTA", "--json"])
        .env_remove("JIRED_URL")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    let servers: Vec<&str> = err["details"]["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["url"].as_str().unwrap())
        .collect();
    assert_eq!(
        servers,
        ["https://fixture.invalid", "https://other.example"]
    );
    assert!(
        !ws.path().join("DELTA").exists(),
        "nothing is made for a refused init"
    );
}

/// What init fills in by itself is said where somebody looks before passing
/// six flags to be safe, in the short help as well as the long one.
#[test]
fn init_help_says_what_it_works_out_and_shows_a_call_without_prompts() {
    for flag in ["-h", "--help"] {
        let out = sandbox::jired(&sandbox::process_home())
            .args(["init", flag])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        for needle in [
            "--dir is created if it does not exist",
            "--deployment  from those workspaces, or else the URL",
            "--auth        from those workspaces, or else the deployment",
            "jired init --dir ~/jira/DELTA --project DELTA --no-input",
        ] {
            assert!(
                text.contains(needle),
                "`init {flag}` lacks {needle:?}:\n{text}"
            );
        }
    }
}

/// A failed init used to leave `.jired/logs` and `.jired/templates`, which
/// every later command then took for a workspace.
#[test]
fn a_failed_init_leaves_the_directory_as_it_was() {
    let ws = Ws::new();
    let out = ws
        .cmd(&["init", "--dir", "NEW/DELTA"])
        .env_remove("JIRED_URL")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert!(!ws.path().join("NEW").exists());

    std::fs::create_dir_all(ws.path().join("KEEP")).unwrap();
    let out = ws
        .cmd(&["init", "--dir", "KEEP"])
        .env("JIRED_CREDS_STORAGE", "local_db")
        .env_remove("JIRED_SECRET_KEY")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(ws.path().join("KEEP").is_dir());
    assert!(
        !ws.path().join("KEEP/.jired").exists(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = ws
        .cmd(&["init", "--dir", "KEEP", "--no-pull"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn init_agents_is_idempotent_and_leaves_other_permissions_alone() {
    let ws = Ws::new();
    ws.init();
    ws.write(
        ".claude/settings.json",
        r#"{"permissions": {"allow": ["Bash(make test:*)"]}}"#,
    );
    ws.write(
        ".codex/rules/default.rules",
        "prefix_rule(pattern = [\"make\", \"test\"])\n",
    );

    ws.json(&["init-agents"]);
    let first = (
        ws.read(".claude/settings.json"),
        ws.read(".codex/rules/default.rules"),
    );
    ws.json(&["init-agents"]);
    assert_eq!(
        first,
        (
            ws.read(".claude/settings.json"),
            ws.read(".codex/rules/default.rules")
        ),
        "regenerating twice must not keep changing the files"
    );
    assert!(first.0.contains("Bash(make test:*)"), "{}", first.0);
    assert!(first.0.contains("Bash(jired status:*)"), "{}", first.0);
    assert!(first.1.contains(r#"["make", "test"]"#), "{}", first.1);
    assert!(first.1.contains(r#"["jired", "status"]"#), "{}", first.1);
}

#[test]
fn init_never_writes_the_token_to_disk_in_readable_form() {
    let ws = Ws::new();
    ws.init();
    let config = ws.read(".jired/config.toml");
    assert!(
        !config.contains("fixture-token"),
        "token leaked into config.toml"
    );

    let db = std::fs::read(ws.path().join(".jired/session.db")).unwrap();
    assert!(
        !db.windows(14)
            .any(|w| w == b"fixture-token\0"[..13].to_vec().as_slice()),
        "token appears verbatim in session.db"
    );
}

#[test]
fn a_second_init_without_force_is_a_usage_error() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["init", "--no-pull"], 2);
    assert_eq!(err["schema"], "jired/error/1");
    assert_eq!(err["kind"], "usage");
}

#[test]
fn a_missing_required_value_exits_7_and_names_it() {
    let ws = Ws::new();
    let mut cmd = sandbox::jired(&sandbox::process_home());
    let out = cmd
        .current_dir(ws.path())
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("JIRED_FIXTURES", &ws.fixtures)
        // Beside the other tests' workspaces, init would take their server (ADR-0049).
        .args(["init", "--dir", "fresh", "--no-input", "--json"])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(7));
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["kind"], "missing_value");
    assert_eq!(err["details"]["key"], "server.url");
    assert_eq!(err["details"]["env"], "JIRED_URL");
}

/// The support floor is a promise that has been tested, and what is tested is
/// the 10.7.4 description every Data Center route is checked against. A server
/// below that is refused where it costs nothing — before a workspace exists —
/// rather than at the first call that happens to differ.
#[test]
fn a_data_center_below_ten_is_refused_before_anything_is_stored() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "serverInfo.json",
        &serde_json::json!({
            "version": "9.12.4",
            "versionNumbers": [9, 12, 4],
            "deploymentType": "Server",
            "serverTitle": "Fixture Data Center",
        }),
    );

    let err = ws.json_err(&["init", "--no-pull"], 10);
    assert_eq!(err["kind"], "unsupported_server");
    assert_eq!(err["details"]["version"], "9.12.4");
    assert_eq!(err["details"]["minimum"], "10.0");

    assert!(!ws.path().join(".jired/session.db").exists(), "{err}");
}

#[test]
fn init_detects_the_deployment_from_the_server_not_the_url() {
    let cloud = Ws::of(Deployment::Cloud);
    assert_eq!(cloud.init()["account"]["deployment"], "cloud");

    let dc = Ws::of(Deployment::DataCenter);
    let report = dc.init();
    assert_eq!(report["account"]["deployment"], "datacenter");
    assert_eq!(report["account"]["auth_kind"], "pat");
    assert_eq!(report["workspace"]["project"], "DC");
}
