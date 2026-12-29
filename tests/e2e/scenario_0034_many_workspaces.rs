use crate::workspace::{names_in, validate_against, with_project_roles, Deployment, Ws};
use serde_json::{json, Value};
use tempfile::TempDir;

/// The check across workspaces named `name`.
fn across(doc: &Value, name: &str) -> Value {
    doc["checks"]
        .as_array()
        .unwrap_or_else(|| panic!("no checks: {doc:#}"))
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("no {name} check: {doc:#}"))
        .clone()
}

/// A directory with a workspace per project in it, none of its own: `ws`'s
/// directory, with one initialized under it for each `(name, url, storage)`.
fn holding(ws: &Ws, workspaces: &[(&str, &str, &str)]) {
    for (name, url, storage) in workspaces {
        std::fs::create_dir_all(ws.path().join(name)).unwrap();
        let out = ws
            .cmd(&["init", "--dir", name, "--no-pull"])
            .env("JIRED_URL", url)
            .env("JIRED_CREDS_STORAGE", storage)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "init {name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(!ws.path().join(".jired").exists());
}

const CORP: &str = "https://jira.corp.example/jira";

/// A holding directory whose workspaces are each pulled, so that a check
/// other than the one under test has nothing to say.
fn pulled_holding(ws: &Ws, workspaces: &[(&str, &str, &str)]) {
    holding(ws, workspaces);
    for (name, _, _) in workspaces {
        ws.json(&["pull", "--dir", name]);
    }
}

#[test]
fn instance_commands_run_from_the_directory_that_holds_the_workspaces() {
    let ws = Ws::of(Deployment::DataCenter);
    with_project_roles(&ws);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );

    let doc = ws.json(&["roles"]);
    assert_eq!(doc["roles"].as_array().unwrap().len(), 4, "{doc:#}");
    let doc = ws.json(&["issue-types"]);
    assert!(names_in(&doc, "issue_types").contains(&"Bug".to_string()));
    ws.json(&["projects"]);
    let doc = ws.json(&["fields", "--custom"]);
    assert!(doc["count"].as_u64().unwrap() > 0, "{doc:#}");
    validate_against("fields", &doc);

    let elsewhere = TempDir::new().unwrap();
    let holder = ws.path().to_str().unwrap();
    let out = ws
        .cmd(&["priorities", "--json", "--dir", holder])
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn workspaces_on_two_servers_leave_the_question_to_the_caller() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
            ("GAMMA", "https://jira.other.example", "user_config"),
        ],
    );
    let err = ws.json_err(&["roles"], 7);
    assert_eq!(
        err["details"]["servers"],
        json!([
            {"url": CORP, "workspaces": ["ALPHA", "BETA"]},
            {"url": "https://jira.other.example", "workspaces": ["GAMMA"]},
        ]),
        "{err}"
    );
}

#[test]
fn a_credential_kept_in_one_workspace_is_not_lent() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "local_db")]);
    let err = ws.json_err(&["issue-types"], 3);
    assert_eq!(err["details"]["workspaces"], json!(["ALPHA"]), "{err}");
    assert!(
        err["hint"].as_str().unwrap().contains("creds.storage"),
        "{err}"
    );

    holding(&ws, &[("BETA", CORP, "user_config")]);
    ws.json(&["issue-types"]);
}

#[test]
fn a_write_still_needs_a_workspace() {
    let ws = Ws::of(Deployment::DataCenter);
    with_project_roles(&ws);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    let err = ws.json_err(&["role", "create", "QA"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .ends_with("holds 1 jired workspace but is not one itself"),
        "{err}"
    );
    assert_eq!(
        err["hint"], "pick one with `jired role create --dir KEY` (ALPHA)",
        "{err}"
    );
}

/// A workspace command in the holding directory names the workspaces, not
/// `jired init`, which would make one on top of them.
#[test]
fn a_workspace_command_in_the_holding_directory_says_which_to_run_it_in() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
            ("GAMMA", CORP, "user_config"),
            ("DELTA", CORP, "user_config"),
        ],
    );

    let err = ws.json_err(&["pull"], 2);
    assert_eq!(err["kind"], "usage", "{err}");
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .ends_with("holds 4 jired workspaces but is not one itself"),
        "{err}"
    );
    assert_eq!(
        err["details"]["workspaces"],
        json!(["ALPHA", "BETA", "DELTA", "GAMMA"])
    );
    assert_eq!(
        err["hint"],
        "pick one with `jired pull --dir KEY` (ALPHA, BETA, DELTA, ...), or run it on \
         all of them with `jired pull --all-workspaces`",
        "{err}"
    );

    let err = ws.json_err(&["push"], 2);
    assert_eq!(
        err["hint"], "pick one with `jired push --dir KEY` (ALPHA, BETA, DELTA, ...)",
        "{err}"
    );

    let err = ws.json_err(&["doctor"], 2);
    assert!(
        err["hint"]
            .as_str()
            .unwrap()
            .contains("`jired doctor --all-workspaces`"),
        "{err}"
    );

    let out = ws.cmd(&["status"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("holds 4 jired workspaces"), "{stderr}");
    assert!(
        stderr.contains("`jired status --all-workspaces`"),
        "{stderr}"
    );
    assert!(!stderr.contains("jired init"), "{stderr}");

    let empty = ws.path().join("elsewhere");
    std::fs::create_dir_all(&empty).unwrap();
    let out = ws
        .cmd(&["status", "--json"])
        .current_dir(&empty)
        .output()
        .unwrap();
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["hint"], "run `jired init` to create one", "{err}");
}

#[test]
fn nowhere_near_a_workspace_says_where_it_looked() {
    let ws = Ws::of(Deployment::DataCenter);
    let err = ws.json_err(&["roles"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("nor in the directories it holds"),
        "{err}"
    );
}

#[test]
fn status_runs_in_every_workspace_and_reports_each() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["status", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    assert_eq!(doc["command"], "status");
    let results = doc["results"].as_array().unwrap();
    let dirs: Vec<&str> = results.iter().map(|r| r["dir"].as_str().unwrap()).collect();
    assert_eq!(dirs, ["ALPHA", "BETA"], "{doc:#}");
    for r in results {
        assert_eq!(r["exit"], 0, "{doc:#}");
        assert_eq!(r["project"], "DC");
        assert_eq!(r["document"]["schema"], "jired/status/1");
        validate_against("status", &r["document"]);
    }
}

#[test]
fn one_failing_workspace_does_not_stop_the_others() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    std::fs::write(ws.path().join("BETA/.jired/state.db"), "not a database").unwrap();
    ws.json_err(&["status", "--dir", "BETA"], 9);

    let doc = ws.json_code(&["status", "--all-workspaces"], 9);
    validate_against("workspaces-run", &doc);
    assert_eq!(doc["results"][0]["exit"], 0, "{doc:#}");
    assert_eq!(doc["results"][0]["document"]["schema"], "jired/status/1");
    assert_eq!(doc["results"][1]["exit"], 9, "{doc:#}");
    assert_eq!(doc["results"][1]["document"]["schema"], "jired/error/1");
}

#[test]
fn all_workspaces_inside_a_workspace_says_where_it_works() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let err = ws.json_err(&["status", "--all-workspaces"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("directory that holds the workspaces"),
        "{err}"
    );
}

#[test]
fn all_workspaces_with_none_under_it_says_so() {
    let ws = Ws::of(Deployment::DataCenter);
    let err = ws.json_err(&["status", "--all-workspaces"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("found no workspace"),
        "{err}"
    );
}

#[test]
fn all_workspaces_refuses_a_project_flag() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    let err = ws.json_err(&["status", "--all-workspaces", "--project", "DC"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("--project"),
        "{err}"
    );
}

#[test]
fn fields_shape_the_outer_document() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    let doc = ws.json(&["status", "--all-workspaces", "--fields", "results.exit"]);
    assert_eq!(
        doc,
        json!({"schema": "jired/workspaces-run/1", "results": [{"exit": 0}]})
    );
}

/// Shaped by the same paths inside as well as outside, the inner document
/// would have kept only its `schema`, and the outer projection would find no
/// `workspace` in it.
#[test]
fn fields_reach_into_each_document_once() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    let doc = ws.json(&[
        "status",
        "--all-workspaces",
        "--fields",
        "results.document.workspace",
    ]);
    assert!(
        doc["results"][0]["document"]["workspace"]["root"].is_string(),
        "{doc:#}"
    );
}

#[test]
fn human_output_has_a_section_and_a_summary_per_workspace() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let out = ws
        .cmd(&["status", "--all-workspaces", "--color", "never"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("==> ALPHA (DC)"), "{text}");
    assert!(text.contains("==> BETA (DC)"), "{text}");
    assert!(text.lines().any(|l| l.trim() == "ALPHA  ok"), "{text}");
    assert!(text.contains("2 workspace(s)"), "{text}");
}

#[test]
fn pull_all_workspaces_writes_into_each() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["pull", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    for (r, dir) in doc["results"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["ALPHA", "BETA"])
    {
        assert_eq!(r["exit"], 0, "{doc:#}");
        assert_eq!(r["document"]["schema"], "jired/pull/1");
        assert!(
            ws.path().join(dir).join(ws.issue_file()).is_file(),
            "{dir} has no issue file"
        );
    }
}

#[test]
fn fetch_all_workspaces_touches_no_file() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["fetch", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    for (r, dir) in doc["results"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["ALPHA", "BETA"])
    {
        assert_eq!(r["exit"], 0, "{doc:#}");
        assert_eq!(r["document"]["schema"], "jired/fetch/1");
        assert!(!ws.path().join(dir).join(ws.issue_file()).exists());
    }
}

#[test]
fn doctor_all_workspaces_runs_each_doctor() {
    let ws = Ws::of(Deployment::DataCenter);
    // Unpulled, the check across them would flag them as never fetched (ADR-0049).
    pulled_holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    let results = doc["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{doc:#}");
    for r in results {
        assert_eq!(r["document"]["schema"], "jired/doctor/1", "{doc:#}");
    }
}

#[test]
fn init_agents_all_workspaces_refreshes_each_workspace() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    ws.write(
        "BETA/CLAUDE.md",
        "<!-- BEGIN jired v0.0.1 -->\nold\n<!-- END jired -->\n",
    );
    let doc = ws.json(&["init-agents", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    assert_eq!(
        doc["results"][1]["document"]["schema"],
        "jired/init-agents/1"
    );
    let text = ws.read("BETA/CLAUDE.md");
    assert!(
        text.starts_with(&format!(
            "<!-- BEGIN jired v{} -->",
            env!("CARGO_PKG_VERSION")
        )),
        "{text}"
    );
    assert!(
        !ws.path().join("CLAUDE.md").exists(),
        "the root is not written"
    );
}

#[test]
fn init_agents_in_the_holding_directory_writes_the_root_files() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["init-agents"]);
    validate_against("init-agents", &doc);
    assert_eq!(doc["workspaces"].as_array().unwrap().len(), 2, "{doc:#}");
    assert_eq!(doc["workspaces"][0]["dir"], "ALPHA");
    for name in [
        "CLAUDE.md",
        "AGENTS.md",
        ".claude/settings.json",
        ".codex/rules/default.rules",
    ] {
        assert!(ws.path().join(name).is_file(), "{name} was not written");
    }
    let claude = ws.read("CLAUDE.md");
    assert!(
        claude.contains("`ALPHA`") && claude.contains("`BETA`"),
        "{claude}"
    );
    assert!(
        claude.starts_with("<!-- BEGIN jired-workspaces v"),
        "{claude}"
    );
    assert!(ws
        .read(".claude/settings.json")
        .contains("Bash(jired status:*)"),);
    assert!(!ws.path().join(".jired").exists());
}

#[test]
fn init_agents_print_in_the_holding_directory_writes_nothing() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    let doc = ws.json(&["init-agents", "--print"]);
    validate_against("init-agents", &doc);
    assert!(
        doc["printed"]["CLAUDE.md"]
            .as_str()
            .unwrap()
            .contains("`ALPHA`"),
        "{doc:#}"
    );
    assert!(!ws.path().join("CLAUDE.md").exists());
    assert!(!ws.path().join(".claude").exists());
}

#[test]
fn init_beside_others_updates_a_root_table_jired_wrote() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    ws.json(&["init-agents"]);
    std::fs::create_dir_all(ws.path().join("GAMMA")).unwrap();
    let doc = ws.json(&["init", "--dir", "GAMMA", "--no-pull"]);
    validate_against("init", &doc);
    assert_eq!(
        doc["workspace"]["root_agent_files"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "{doc:#}"
    );
    for name in ["CLAUDE.md", "AGENTS.md"] {
        assert!(ws.read(name).contains("| `GAMMA` |"), "{name}");
    }
}

#[test]
fn init_leaves_a_root_claude_md_jired_did_not_write() {
    let ws = Ws::of(Deployment::DataCenter);
    holding(&ws, &[("ALPHA", CORP, "user_config")]);
    ws.write("CLAUDE.md", "# my notes\n");
    std::fs::create_dir_all(ws.path().join("BETA")).unwrap();
    let doc = ws.json(&["init", "--dir", "BETA", "--no-pull"]);
    assert_eq!(ws.read("CLAUDE.md"), "# my notes\n");
    assert!(
        doc["workspace"].get("root_agent_files").is_none(),
        "{doc:#}"
    );
}

#[test]
fn doctor_across_reports_stale_agent_docs() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let stale = "<!-- BEGIN jired v0.0.1 -->\nold\n<!-- END jired -->\n";
    ws.write("BETA/CLAUDE.md", stale);
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    let check = across(&doc, "agent-docs");
    assert_eq!(check["status"], "would_fix", "{check}");
    assert_eq!(check["workspaces"], json!(["BETA"]));
    assert!(
        check["detail"].as_str().unwrap().contains("0.0.1"),
        "{check}"
    );

    let doc = ws.json(&["doctor", "-y", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    assert_eq!(across(&doc, "agent-docs")["status"], "fixed", "{doc:#}");
    assert!(!ws.read("BETA/CLAUDE.md").contains("v0.0.1"));
}

#[test]
fn doctor_across_flags_an_old_fetch() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(&ws, &[("ALPHA", CORP, "user_config")]);
    holding(&ws, &[("BETA", CORP, "user_config")]);
    let db = rusqlite::Connection::open(ws.path().join("ALPHA/.jired/state.db")).unwrap();
    db.execute(
        "UPDATE workspace SET value = ?1 WHERE key = 'last_fetch_at'",
        [(chrono::Utc::now() - chrono::Duration::days(10))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)],
    )
    .unwrap();
    drop(db);

    let doc = ws.json_code(&["doctor", "--dry-run", "--all-workspaces"], 1);
    validate_against("workspaces-run", &doc);
    let check = across(&doc, "last-fetch");
    assert_eq!(check["status"], "problem", "{check}");
    assert_eq!(check["workspaces"], json!(["ALPHA", "BETA"]));
    let detail = check["detail"].as_str().unwrap();
    assert!(
        detail.contains("ALPHA: last fetched 10 days ago"),
        "{detail}"
    );
    assert!(detail.contains("BETA: never fetched"), "{detail}");
}

#[test]
fn doctor_across_lists_what_waits_to_be_pushed() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let file = format!("ALPHA/{}", ws.issue_file());
    let line = ws.deployment.editable_line();
    let text = ws.read(&file);
    assert!(text.contains(line), "{text}");
    ws.write(&file, &text.replace(line, "An edit waiting to be pushed."));

    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    let check = across(&doc, "outstanding");
    assert_eq!(check["status"], "ok", "{check}");
    assert_eq!(check["workspaces"], json!(["ALPHA"]));
}

#[test]
fn doctor_across_names_a_credential_it_cannot_lend() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(
        &ws,
        &[("ALPHA", CORP, "local_db"), ("BETA", CORP, "user_config")],
    );
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    let check = across(&doc, "lending");
    assert_eq!(check["status"], "ok", "{check}");
    assert_eq!(check["workspaces"], json!(["ALPHA"]));
    assert!(
        check["detail"]
            .as_str()
            .unwrap()
            .contains("creds.storage user_config"),
        "{check}"
    );

    let alone = Ws::of(Deployment::DataCenter);
    pulled_holding(&alone, &[("ALPHA", CORP, "local_db")]);
    let doc = alone.json_code(&["doctor", "--dry-run", "--all-workspaces"], 1);
    assert_eq!(across(&doc, "lending")["status"], "problem", "{doc:#}");
}

#[test]
fn doctor_across_sees_two_servers() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
            ("GAMMA", "https://jira.other.example", "user_config"),
        ],
    );
    let doc = ws.json_code(&["doctor", "--dry-run", "--all-workspaces"], 1);
    validate_against("workspaces-run", &doc);
    let check = across(&doc, "servers");
    assert_eq!(check["status"], "problem", "{check}");
    assert_eq!(check["workspaces"], json!(["ALPHA", "BETA", "GAMMA"]));
    assert!(
        across(&doc, "coverage")["detail"]
            .as_str()
            .unwrap()
            .starts_with("not asked"),
        "{doc:#}"
    );
}

#[test]
fn doctor_across_lists_projects_without_a_workspace() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(
        &ws,
        &[
            ("ALPHA", CORP, "user_config"),
            ("BETA", CORP, "user_config"),
        ],
    );
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    let check = across(&doc, "coverage");
    assert_eq!(check["status"], "ok", "{check}");
    assert_eq!(
        check["detail"],
        "2 project(s) on the server, 1 with a workspace; without one: INFRA"
    );
}

#[test]
fn doctor_across_refreshes_a_stale_root_doc() {
    let ws = Ws::of(Deployment::DataCenter);
    pulled_holding(&ws, &[("ALPHA", CORP, "user_config")]);
    ws.json(&["init-agents"]);
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    assert_eq!(across(&doc, "root-docs")["status"], "ok", "{doc:#}");

    let current = format!("jired-workspaces v{}", env!("CARGO_PKG_VERSION"));
    let text = ws.read("AGENTS.md");
    ws.write(
        "AGENTS.md",
        &text.replace(&current, "jired-workspaces v0.0.1"),
    );
    let doc = ws.json(&["doctor", "--dry-run", "--all-workspaces"]);
    validate_against("workspaces-run", &doc);
    let check = across(&doc, "root-docs");
    assert_eq!(check["status"], "would_fix", "{check}");
    assert_eq!(check["detail"], "refreshing AGENTS.md");

    let doc = ws.json(&["doctor", "-y", "--all-workspaces"]);
    assert_eq!(across(&doc, "root-docs")["status"], "fixed", "{doc:#}");
    assert!(ws.read("AGENTS.md").contains(&current));
}
