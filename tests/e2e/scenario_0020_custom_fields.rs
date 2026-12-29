use crate::workspace::{ignore_by_hand, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// Jira computes the development panel and Rank, and their values change on
/// their own; in the file they made every pull report a change. They are
/// kept out by their type, whatever id the instance gives them.
#[test]
fn computed_custom_fields_stay_out_of_the_file() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ws.issue_file());
    assert!(!text.contains("customfield_10000"), "{text}");
    assert!(!text.contains("customfield_10108"), "{text}");
    assert!(!text.contains("summaryBean"), "{text}");
    assert!(text.contains("customfield_10300"), "{text}");

    let report = ws.json(&["push", "--dry-run"]);
    assert!(
        !report.to_string().contains("customfield_10108"),
        "{report}"
    );
}

/// A file an older jired wrote still carries Rank. Editing anything else in
/// it must not make the stale value a change `diff` offers or `push` sends:
/// it was a Rank from weeks ago, written back over the board's order.
#[test]
fn a_computed_field_left_in_an_old_file_is_never_sent() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let text = ws.read(file);
    let text = text.replacen(
        "custom:\n",
        "custom:\n  customfield_10108: 0|i000aa:zzzzzz\n",
        1,
    );
    assert!(text.contains("customfield_10108"), "{text}");
    ws.write(file, &text);
    ws.json(&["set", "DC-77", "--field", "labels", "--value", "x"]);

    let diff = ws.json(&["diff"]);
    let fields = &diff["issues"][0]["fields"];
    assert!(
        !fields.to_string().contains("customfield_10108"),
        "{diff:#}"
    );
    assert_eq!(diff["stat"]["fields"], 1, "only the label: {diff:#}");

    let plan = ws.json(&["push", "--dry-run"]);
    let ops = plan["results"][0]["ops"].to_string();
    assert!(!ops.contains("customfield_10108"), "{plan:#}");
    assert!(ops.contains("labels"), "{plan:#}");
    let warned = plan["warnings"].as_array().unwrap();
    assert_eq!(
        warned
            .iter()
            .filter(|w| w.to_string().contains("customfield_10108"))
            .count(),
        1,
        "{plan:#}"
    );
}

#[test]
fn data_center_custom_fields_are_mapped_by_name() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ws.issue_file());

    assert!(text.contains("story_points: 3"), "{text}");
    assert!(text.contains("epic: DC-50"), "{text}");
    assert!(text.contains("sprint: Ops Sprint 12"), "{text}");
    assert!(text.contains("customfield_10300"), "{text}");
}

/// `set --help` says a list takes commas. A custom list field stored
/// `red,blue` as one value — a 400 from a multi-select, one label with a
/// comma from a labels field — and a paragraph field was sent a bare string
/// where Cloud wants a document (live run F-015).
#[test]
fn set_splits_a_custom_list_and_sends_a_paragraph_as_a_document() {
    let ws = Ws::new();
    let path = ws.fixtures.join("fields.json");
    let mut fields: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    fields.as_array_mut().unwrap().push(serde_json::json!({
        "id": "customfield_10300", "name": "Notes", "custom": true,
        "schema_type": "string",
        "custom_type": "com.atlassian.jira.plugin.system.customfieldtypes:textarea"
    }));
    std::fs::write(&path, fields.to_string()).unwrap();
    ws.init();
    ws.json(&["pull"]);

    ws.json(&[
        "set",
        "--field",
        "customfield_10205",
        "--value",
        "Platform, Mobile",
        "PROJ-142",
    ]);
    ws.json(&[
        "set",
        "--field",
        "customfield_10300",
        "--value",
        "g08 para",
        "PROJ-142",
    ]);

    let dry = ws.json(&["push", "--dry-run"]);
    let sent = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(
        sent["customfield_10205"],
        serde_json::json!([{"value": "Platform"}, {"value": "Mobile"}]),
        "{dry}"
    );
    assert_eq!(sent["customfield_10300"]["type"], "doc", "{dry}");
    assert!(
        sent["customfield_10300"].to_string().contains("g08 para"),
        "{dry}"
    );
}

/// A Cloud site with both project styles has two story-point fields: `Story
/// Points`, which a company-managed board estimates with, and `Story point
/// estimate`, the team-managed one. Bound to whichever `/field` named first,
/// the board's estimate came back under `custom:` with no `story_points:`, and
/// an edit went to the field the issue's screen did not carry (live run
/// F-002).
#[test]
fn story_points_follow_the_field_the_issue_and_its_screen_use() {
    let ws = Ws::new();
    // The team-managed field comes first: that order once bound the wrong one (SPEC-0013).
    ws.write_fixture(
        "fields.json",
        &serde_json::json!([
            {"id": "summary", "name": "Summary", "custom": false, "schema_type": "string"},
            {"id": "customfield_10016", "name": "Story point estimate", "custom": true,
             "schema_type": "number",
             "custom_type": "com.pyxis.greenhopper.jira:jsw-story-points"},
            {"id": "customfield_10043", "name": "Story Points", "custom": true,
             "schema_type": "number",
             "custom_type": "com.atlassian.jira.plugin.system.customfieldtypes:float"},
            {"id": "customfield_10014", "name": "Epic Link", "custom": true, "schema_type": "any"},
            {"id": "customfield_10020", "name": "Sprint", "custom": true, "schema_type": "array"},
            {"id": "customfield_10456", "name": "Team", "custom": true, "schema_type": "option"},
        ]),
    );
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["customfield_10016"] = Value::Null;
        issue["fields"]["customfield_10043"] = 5.into();
    });
    ws.write_fixture(
        "editmeta-PROJ-142.json",
        &serde_json::json!({"fields": {
            "summary": {"name": "Summary", "required": true, "operations": ["set"]},
            "customfield_10043": {"name": "Story Points", "required": false, "operations": ["set"]},
        }}),
    );
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("story_points: 5"), "{text}");
    for id in ["customfield_10043", "customfield_10016"] {
        assert!(!text.contains(id), "{id} belongs to story_points:\n{text}");
    }

    ws.write(
        ISSUE_FILE,
        &text.replace("story_points: 5.0", "story_points: 3.0"),
    );
    let dry = ws.json(&["push", "--dry-run"]);
    let sent = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(sent["customfield_10043"], 3.0, "{dry}");
    assert!(sent.get("customfield_10016").is_none(), "{dry}");

    ws.json(&[
        "set",
        "--field",
        "customfield_10043",
        "--value",
        "2",
        "PROJ-142",
    ]);
    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("story_points: 2"), "{text}");
    assert!(!text.contains("customfield_10043"), "{text}");

    let created = ws.json(&[
        "create",
        "--summary",
        "Estimate by id",
        "--set",
        "customfield_10043=3",
        "--push",
        "--verify",
    ]);
    assert_eq!(
        created["push"]["verify"],
        serde_json::json!([]),
        "{created}"
    );
}

/// Story points are a custom field whose id differs per instance, which is why
/// the form can offer them at all: push looks the id up in the field map.
#[test]
fn a_story_point_change_is_pushed_to_the_instances_own_field() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("story_points: 5.0", "story_points: 8.0");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let body = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(body["customfield_10016"], 8.0, "{body}");
}

/// `duedate` is a Jira system field, and `custom:` only ever collected
/// `customfield_*` — so a due date could be written and never read back, and
/// the docs gave it no home at all.
#[test]
fn a_due_date_is_read_from_the_server_and_sent_back() {
    let ws = Ws::new();
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["duedate"] = "2026-09-14".into();
    });
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    assert!(
        text.contains("due_date:"),
        "no due date in the file:\n{text}"
    );
    assert_eq!(
        ws.json(&["show", "PROJ-142"])["frontmatter"]["due_date"],
        "2026-09-14"
    );
    assert!(
        ws.json(&["diff"])["issues"].as_array().unwrap().is_empty(),
        "a pulled file is not a local edit"
    );

    ws.json(&[
        "set",
        "--field",
        "due_date",
        "--value",
        "2026-09-30",
        "PROJ-142",
    ]);
    let dry = ws.json(&["push", "--dry-run"]);
    assert_eq!(
        dry["results"][0]["ops"][0]["request"]["body"]["fields"]["duedate"],
        "2026-09-30"
    );

    let err = ws.json_err(
        &[
            "set",
            "--field",
            "due_date",
            "--value",
            "next tuesday",
            "PROJ-142",
        ],
        2,
    );
    assert!(
        err["message"].as_str().unwrap().contains("not a date"),
        "{err}"
    );
}

/// A select list arrives as `{"value": "Platform"}`; the file shows `Platform`,
/// because nobody should have to write Jira's wire format into YAML.
#[test]
fn custom_fields_are_written_in_a_form_a_person_can_edit() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("customfield_10456: Platform"), "{text}");
    assert!(
        text.contains("customfield_10205:\n  - Payments"),
        "a multi-select becomes a list:\n{text}"
    );
    let push = ws.json(&["push", "--dry-run"]);
    assert!(push["results"].as_array().unwrap().is_empty(), "{push}");
}

/// The other half: what the file says has to go back as the shape Jira wants.
#[test]
fn editing_a_custom_field_pushes_the_shape_jira_expects() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace(
            "customfield_10456: Platform",
            "customfield_10456: Engineering",
        )
        .replace(
            "customfield_10205:\n  - Payments",
            "customfield_10205:\n  - Payments\n  - Identity",
        );
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let body = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(
        body["customfield_10456"],
        serde_json::json!({"value": "Engineering"})
    );
    assert_eq!(
        body["customfield_10205"],
        serde_json::json!([{"value": "Payments"}, {"value": "Identity"}]),
        "a multi-select goes back as a list of options"
    );

    ws.json(&["push"]);
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// Deleting the entry is how a file says "clear this field".
#[test]
fn removing_a_custom_field_entry_clears_it_on_the_server() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("  customfield_10456: Platform\n", "");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let body = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert!(body["customfield_10456"].is_null(), "{body}");
}

/// Someone who keeps the raw Jira shape must not have it rewritten under them.
#[test]
fn a_custom_field_left_in_its_raw_shape_is_sent_verbatim() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "customfield_10456: Platform",
        "customfield_10456:\n    value: Engineering\n    id: '99'",
    );
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let body = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(
        body["customfield_10456"],
        serde_json::json!({"value": "Engineering", "id": "99"})
    );
}

/// A field nobody in this workspace cares about is noise in every file and a
/// value every push has to reason about. `ignored_custom_fields` takes it out.
#[test]
fn an_ignored_custom_field_leaves_the_files_and_stays_out() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();
    assert!(ws.read(file).contains("customfield_10300"));

    let added = ws.json(&[
        "config",
        "add",
        "ignored_custom_fields",
        "customfield_10300",
    ]);
    assert_eq!(added["values"][0], "customfield_10300");
    assert_eq!(added["changed"], true);

    let config = std::fs::read_to_string(ws.path().join(".jired").join("config.toml")).unwrap();
    assert!(
        config.contains("ignored_custom_fields = [\"customfield_10300\"]"),
        "{config}"
    );

    assert_eq!(added["rewritten"][0]["file"], file, "{added}");
    assert!(!ws.read(file).contains("customfield_10300"));
    let report = ws.json(&["doctor"]);
    let check = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "custom-fields")
        .expect("doctor checks the ignored fields");
    assert_eq!(check["status"], "ok", "{report}");

    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    ws.json(&["pull"]);
    assert!(!ws.read(file).contains("customfield_10300"));

    // Left out of the file, the field would read as deleted and be cleared (ADR-0052).
    let removed = ws.json(&[
        "config",
        "remove",
        "ignored_custom_fields",
        "customfield_10300",
    ]);
    assert_eq!(removed["values"].as_array().unwrap().len(), 0);
    assert_eq!(removed["rewritten"][0]["file"], file, "{removed}");
    assert!(
        ws.read(file).contains("customfield_10300"),
        "{}",
        ws.read(file)
    );
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
}

/// Between ignoring a field and running doctor, the file still holds a copy
/// that base no longer has. Push must not read that as an edit to send.
#[test]
fn an_ignored_field_left_in_a_file_is_reported_rather_than_pushed() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();

    ignore_by_hand(&ws, "customfield_10300");

    // Push skips an untouched file, so the leftover needs a real edit beside it (ADR-0052).
    let text = ws.read(file).replace("priority: High", "priority: Low");
    ws.write(file, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let warning = dry["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("customfield_10300"), "{dry}");
    assert!(warning.contains("ignored_custom_fields"), "{dry}");
    let sent = dry["results"][0]["ops"][0]["request"]["body"]["fields"].clone();
    assert!(sent.get("priority").is_some(), "{sent}");
    assert!(sent.get("customfield_10300").is_none(), "{sent}");

    ws.json(&["doctor"]);
    assert!(!ws.read(file).contains("customfield_10300"));
    let dry = ws.json(&["push", "--dry-run"]);
    assert!(dry["warnings"].as_array().unwrap().is_empty(), "{dry}");
    let sent = dry["results"][0]["ops"][0]["request"]["body"]["fields"].clone();
    assert!(sent.get("priority").is_some(), "{sent}");
}
