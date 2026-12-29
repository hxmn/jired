use crate::workspace::{break_snapshots, validate_against, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

fn administration_check(doc: &Value) -> Value {
    doc["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "administration")
        .cloned()
        .unwrap_or_else(|| panic!("no administration check: {doc:#}"))
}

/// `doctor` stopped at the first issue it could not convert, so no file
/// written by an older jired could be migrated. That file is now a problem of
/// its own, and the rest are repaired.
#[test]
fn an_issue_that_cannot_be_converted_does_not_stop_doctor() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let first = ws.json(&["pull"]);
    let other = first["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["file"].as_str().unwrap().to_string())
        .find(|f| f.starts_with("DC-0078"))
        .unwrap();
    let stale = ws.read(&other).replacen(
        "\njired:",
        "\ncustom:\n  customfield_10108: '0|i000aa:'\njired:",
        1,
    );
    assert!(stale.contains("customfield_10108"), "{stale}");
    ws.write(&other, &stale);
    let broken = ws.read(ws.issue_file());
    break_snapshots(&ws, "base_raw", &["DC-77"]);

    let report = ws.json_code(&["doctor"], 1);
    let check = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "custom-fields")
        .unwrap();
    assert_eq!(check["status"], "problem", "{report:#}");
    assert!(
        check["detail"].as_str().unwrap().contains(ws.issue_file()),
        "{report:#}"
    );
    assert!(
        !ws.read(&other).contains("customfield_10108"),
        "repaired: {report:#}"
    );
    assert_eq!(ws.read(ws.issue_file()), broken, "left as it was");
}

/// The migration path for the padded filenames: a workspace written by an older
/// jired has `PROJ-142. …md`, and doctor has to move it without losing the
/// attachment folder, the database row, or the grouping links.
#[test]
fn doctor_migrates_filenames_written_before_the_padding_convention() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let legacy = "PROJ-142. Fix login flow.md";
    std::fs::rename(ws.path().join(ISSUE_FILE), ws.path().join(legacy)).unwrap();
    std::fs::rename(
        ws.path().join(".PROJ-0142. Fix login flow"),
        ws.path().join(".PROJ-142. Fix login flow"),
    )
    .unwrap();

    let dry = ws.json(&["doctor", "--dry-run"]);
    assert_eq!(dry["schema"], "jired/doctor/1");
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["pending"], 2);
    assert_eq!(dry["fixed"], 0);
    assert!(
        ws.path().join(legacy).is_file(),
        "a dry run changes nothing"
    );

    let report = ws.json(&["doctor"]);
    let names = &report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "filenames")
        .expect("a filenames check")
        .clone();
    assert_eq!(names["status"], "fixed");
    assert_eq!(names["changes"][0]["from"], legacy);
    assert_eq!(names["changes"][0]["to"], ISSUE_FILE);
    assert_eq!(report["problems"], 0);

    assert!(ws.path().join(ISSUE_FILE).is_file());
    assert!(!ws.path().join(legacy).exists());
    assert!(
        ws.path().join(".PROJ-0142. Fix login flow").is_dir(),
        "the attachment folder follows the rename"
    );
    let linked = ws
        .path()
        .join("by-parent/PROJ-0142. Fix login flow")
        .join("PROJ-0143. Add integration test.md");
    assert!(linked.exists(), "grouping links were rebuilt");

    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"], json!([]));

    let again = ws.json(&["doctor"]);
    assert_eq!(again["fixed"], 0);
    assert_eq!(again["pending"], 0);
    assert_eq!(again["problems"], 0);
}

#[test]
fn doctor_restores_config_defaults_and_the_gitignore_block() {
    let ws = Ws::new();
    ws.init();

    ws.write(".gitignore", "target/\n");
    std::fs::write(
        ws.path().join(".jired/config.toml"),
        "[server]\nurl = \"https://acme.atlassian.net\"\n",
    )
    .unwrap();

    let report = ws.json(&["doctor"]);
    assert_eq!(report["problems"], 0);
    assert!(ws.read(".gitignore").contains("/.jired/"));
    let config = ws.read(".jired/config.toml");
    for key in ["links", "auto_download_max", "insecure"] {
        assert!(config.contains(key), "{key} missing from {config}");
    }
    assert!(config.contains("# "), "{config}");
}

/// Without an account there is nothing doctor can repair on its own, and saying
/// "healthy" would be a lie.
#[test]
fn doctor_reports_a_workspace_that_was_never_initialized() {
    let ws = Ws::new();
    ws.init();
    std::fs::remove_file(ws.path().join(".jired/session.db")).unwrap();

    let out = ws.cmd(&["doctor", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["problems"], 1);
    let credentials = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "credentials")
        .unwrap()
        .clone();
    assert_eq!(credentials["status"], "problem");
}

/// A workspace pulled before the split has its subtasks under `## Checklist`
/// and no `## Children` at all. Doctor is the only thing that can tell the two
/// layouts apart, so it is where the migration lives.
#[test]
fn doctor_moves_an_old_checklist_section_into_children() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();
    let current = ws.read(file);

    let head = current.find("## Checklist").unwrap();
    let tail = current.find("## Comments").unwrap();
    let old = format!(
        "{}## Checklist\n\n- [ ] DC-79 Update the connector config\n\n{}",
        &current[..head],
        &current[tail..]
    )
    .replace(
        "custom:\n",
        "custom:\n  customfield_10205: Checklist(id=793, issueId=20501, _items=[])\n",
    );
    ws.write(file, &old);

    let dry = ws.json(&["doctor", "--dry-run"]);
    let check = dry["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "sections")
        .expect("doctor checks the sections");
    assert_eq!(check["status"], "would_fix", "{dry}");
    assert_eq!(check["changes"][0]["from"], file);
    assert!(
        check["changes"][0]["to"]
            .as_str()
            .unwrap_or_default()
            .contains("Children"),
        "{check}"
    );
    assert_eq!(ws.read(file), old);

    ws.json(&["doctor"]);
    assert!(!ws.read(file).contains("customfield_10205"));
    assert_eq!(ws.read(file), current);

    let status = ws.json(&["status"]);
    assert!(
        status["dirty"].as_array().unwrap().is_empty(),
        "the migrated file should not read as edited: {status}"
    );

    let again = ws.json(&["doctor"]);
    let check = again["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "sections")
        .unwrap();
    assert_eq!(check["status"], "ok", "{again}");
}

/// A setting that changed name is worse than a missing one: it reads as
/// configured and does nothing.
#[test]
fn doctor_renames_the_old_done_transition_setting() {
    let ws = Ws::new();
    ws.init();
    let config = ws.path().join(".jired").join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{text}\n[checklist]\ndone_transition = \"Done\"\n"),
    )
    .unwrap();

    ws.json(&["doctor"]);

    let text = std::fs::read_to_string(&config).unwrap();
    assert!(!text.contains("[checklist]"), "{text}");
    assert!(text.contains("[children]"), "{text}");

    let listed = ws.json(&["config", "list", "--all"]);
    let value = listed["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "children.done_transition")
        .expect("the renamed setting is resolvable");
    assert_eq!(value["value"], "Done", "{listed}");
}

#[test]
fn an_account_that_administers_nothing_sees_one_quiet_line() {
    for deployment in [Deployment::DataCenter, Deployment::Cloud] {
        let ws = Ws::of(deployment);
        ws.init();
        let doc = ws.json(&["doctor", "--dry-run"]);
        let check = administration_check(&doc);
        assert_eq!(check["status"], "ok", "{doc:#}");
        assert!(
            check["detail"]
                .as_str()
                .unwrap()
                .starts_with("this account does not administer Jira"),
            "{check}"
        );
        validate_against("doctor", &doc);
        let who = ws.json(&["whoami", "--refresh"]);
        assert_eq!(who["administers"], "none", "{who:#}");
        validate_against("whoami", &who);
        assert_eq!(ws.json(&["whoami"])["administers"], Value::Null);
    }
}

#[test]
fn an_administrator_is_told_what_the_credential_reaches() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "mypermissions.json",
        &json!({"permissions": {
            "ADMINISTER": {"key": "ADMINISTER", "havePermission": true},
            "SYSTEM_ADMIN": {"key": "SYSTEM_ADMIN", "havePermission": true}}}),
    );
    ws.write_fixture(
        "web-access.json",
        &json!({"keeps_session": false, "admin_page": "websudo"}),
    );
    ws.init();
    let check = administration_check(&ws.json(&["doctor", "--dry-run"]));
    assert_eq!(check["status"], "ok", "{check}");
    let detail = check["detail"].as_str().unwrap();
    assert!(detail.contains("system administrator"), "{detail}");
    assert!(detail.contains("keeps no web session"), "{detail}");
    assert!(detail.contains("secure administrator access"), "{detail}");
    assert_eq!(ws.json(&["whoami", "--refresh"])["administers"], "system");

    let out = ws.cmd(&["whoami", "--refresh"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("administers Jira, as a system administrator"),
        "{text}"
    );
}
