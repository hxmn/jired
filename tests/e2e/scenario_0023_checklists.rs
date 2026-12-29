use crate::workspace::{Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// Text between one heading and the next.
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let body = text
        .split_once(&format!("{heading}\n"))
        .unwrap_or_else(|| panic!("{heading} is missing from:\n{text}"))
        .1;
    body.split_once("\n## ").map_or(body, |(s, _)| s)
}

#[test]
fn subtasks_render_as_children_with_their_done_state() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("- [ ] PROJ-143 Add integration test"));
    assert!(text.contains("- [x] PROJ-144 Update runbook"));
}

#[test]
fn ticking_a_box_does_nothing_until_a_done_transition_is_configured() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- [ ] PROJ-143", "- [x] PROJ-143");
    ws.write(ISSUE_FILE, &text);

    let status = ws.json(&["status"]);
    assert!(status["dirty"][0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("children")));

    let dry = ws.json(&["push", "--dry-run"]);
    let planned: Vec<&Value> = dry["results"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["ops"].as_array().unwrap())
        .collect();
    assert!(
        !planned.iter().any(|o| o["kind"] == "transition"),
        "nothing should be transitioned: {planned:?}"
    );
    let warning = dry["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("PROJ-143"), "{warning}");
    assert!(warning.contains("children.done_transition"), "{warning}");
}

#[test]
fn ticking_a_box_transitions_the_subtask_when_configured() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["config", "set", "children.done_transition", "Done"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- [ ] PROJ-143", "- [x] PROJ-143");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let op = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"] == "transition")
        .expect("the subtask transition was planned");
    assert_eq!(op["request"]["path"], "/issue/PROJ-143/transitions");
    assert_eq!(op["request"]["body"]["to"], "Done");

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(ops
        .iter()
        .any(|o| o["kind"] == "transition" && o["status"] == "done"));

    assert!(ws
        .read("PROJ-0143. Add integration test.md")
        .contains("status: To Do"));

    ws.json(&["fetch", "--full"]);
    let pulled = ws.json(&["pull", "--no-fetch"]);
    assert!(
        pulled["updated"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["key"] == "PROJ-143"),
        "the subtask's new status should come back: {pulled}"
    );
    assert!(ws
        .read("PROJ-0143. Add integration test.md")
        .contains("status: Done"));
}

/// The Data Center fixture carries a Smart Checklist, which the REST API hands
/// back as the plugin's Java `toString()`. What the file shows is the checklist,
/// not the dump — and not in `custom:`, where nobody could read it.
#[test]
fn a_plugin_checklist_renders_as_checkboxes_in_its_own_section() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(Deployment::DataCenter.issue_file());

    let checklist = section(&text, "## Checklist");
    assert_eq!(
        checklist.trim(),
        "- [ ] `IN PROGRESS` Generate the replacement secret\n  \
         Coordinate the window with @jane\n\
         - [ ] Update the connector config\n\
         - [x] Announce the freeze",
        "{text}"
    );

    assert_eq!(
        section(&text, "## Children").trim(),
        "- [ ] DC-79 Update the connector config"
    );

    assert!(
        !text.contains("checklistId="),
        "the raw dump leaked: {text}"
    );
    assert!(!text.contains("customfield_10205"), "{text}");
    assert!(!text.contains("customfield_10207"), "{text}");
}

/// An issue whose checklist is empty has an empty section — not the plugin's
/// own `toString()` of an empty list, which is what reading the dump as text
/// used to put there, checkbox and all.
#[test]
fn an_empty_checklist_is_an_empty_section_rather_than_the_plugins_dump() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read("DC-0078. Document the LDAP rollback plan.md");

    assert_eq!(section(&text, "## Checklist").trim(), "", "{text}");
    assert!(!text.contains("_items="), "the dump leaked: {text}");
}

/// Ticking a box, adding an item, writing a note: the section is the plugin's
/// own syntax on the way out as well as on the way in.
#[test]
fn a_checklist_edit_is_pushed_as_the_plugins_own_syntax() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();

    let text = ws.read(file).replace(
        "- [ ] Update the connector config\n",
        "- [x] Update the connector config\n- [ ] `IN PROGRESS` Restart the pool\n  \
         after the connector\n",
    );
    ws.write(file, &text);

    let status = ws.json(&["status"]);
    let dirty = status["dirty"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == "DC-77")
        .expect("the checklist edit is unpushed work");
    assert!(
        dirty["fields"]
            .as_array()
            .unwrap()
            .contains(&Value::from("checklist")),
        "{status}"
    );

    let dry = ws.json(&["push", "--dry-run"]);
    let ops = dry["results"][0]["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 1, "{dry}");
    assert_eq!(ops[0]["kind"], "update_checklist", "{dry}");
    assert_eq!(
        ops[0]["request"]["path"], "/issue/{key}/properties/com.railsware.SmartChecklist.checklist",
        "{dry}"
    );
    assert_eq!(
        ops[0]["request"]["body"],
        Value::from(
            "~ Generate the replacement secret\n\
             > Coordinate the window with @jane\n\
             + Update the connector config\n\
             ~ Restart the pool\n\
             > after the connector\n\
             + Announce the freeze\n"
        ),
        "{dry}"
    );

    assert!(ws.json(&["push"])["results"][0]["ok"]
        .as_bool()
        .unwrap_or(false));
    let after = ws.read(file);
    assert!(
        after.contains("- [x] Update the connector config"),
        "{after}"
    );
    assert!(
        after.contains("- [ ] `IN PROGRESS` Restart the pool\n  after the connector"),
        "{after}"
    );
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// Items typed into an issue that has none — the round trip the plugin's web UI
/// used to be the only way to finish.
#[test]
fn a_checklist_can_be_written_onto_an_issue_that_had_none() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = "DC-0078. Document the LDAP rollback plan.md";

    let text = ws.read(file).replace(
        "## Checklist\n",
        "## Checklist\n\n### Analysis\n\n- [ ] Draft the plan\n- [x] Book the window\n",
    );
    ws.write(file, &text);

    let dry = ws.json(&["push", "DC-78", "--dry-run"]);
    assert_eq!(
        dry["results"][0]["ops"][0]["request"]["body"],
        Value::from("# Analysis\n- Draft the plan\n+ Book the window\n"),
        "{dry}"
    );

    ws.json(&["push", "DC-78"]);
    let after = ws.read(file);
    assert_eq!(
        section(&after, "## Checklist").trim(),
        "### Analysis\n\n- [ ] Draft the plan\n- [x] Book the window",
        "{after}"
    );

    ws.write(
        file,
        &after.replace(
            "### Analysis\n\n- [ ] Draft the plan\n- [x] Book the window\n",
            "",
        ),
    );
    let dry = ws.json(&["push", "DC-78", "--dry-run"]);
    assert_eq!(dry["results"][0]["ops"][0]["kind"], "update_checklist");
    assert_eq!(
        dry["results"][0]["ops"][0]["request"]["body"],
        Value::from(""),
        "{dry}"
    );
    ws.json(&["push", "DC-78"]);
    assert_eq!(section(&ws.read(file), "## Checklist").trim(), "");
}

/// The round trip the report was about: an issue created from the CLI arrives
/// with its checklist. The create call cannot carry it — a plugin's field is not
/// on an instance's create screen — so it is a follow-up, listed in the plan,
/// and on Data Center it is the plugin's property, which no screen governs.
#[test]
fn a_new_issue_gets_its_checklist_after_the_create() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["create", "--summary", "Wire the audit log"]);
    let file = report["file"].as_str().unwrap().to_string();
    let text = ws.read(&file).replace(
        "## Checklist\n",
        "## Checklist\n\n- [ ] Draft the plan\n- [ ] Review it\n",
    );
    ws.write(&file, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let ops = dry["results"][0]["ops"].as_array().unwrap();
    let kinds: Vec<&str> = ops.iter().map(|o| o["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["create_issue", "update_checklist"], "{dry}");
    assert!(
        ops[0]["request"]["body"]["fields"]
            .get("customfield_10206")
            .is_none(),
        "the create screen is not asked to carry it: {dry}"
    );
    assert_eq!(
        ops[1]["request"]["body"],
        Value::from("- Draft the plan\n- Review it\n"),
        "{dry}"
    );

    let push = ws.json(&["push"]);
    let new_key = push["results"][0]["new_key"].as_str().unwrap();
    let number = new_key.rsplit('-').next().unwrap();
    let created = ws.read(&format!("DC-{number:0>4}. Wire the audit log.md"));
    assert_eq!(
        section(&created, "## Checklist").trim(),
        "- [ ] Draft the plan\n- [ ] Review it",
        "{created}"
    );
}

/// The instance this was reported against has Smart Checklist's text field on
/// no edit screen at all, so `PUT /issue` refused every checklist with a 400 —
/// and, once screens were checked, `push` refused it before sending. The
/// property is not a field, and the screen has no say in it.
#[test]
fn a_checklist_is_written_where_no_edit_screen_carries_its_field() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "editmeta-DC-77.json",
        &serde_json::json!({"fields": {
            "summary": {"name": "Summary", "required": true, "operations": ["set"]},
            "description": {"name": "Description", "required": false, "operations": ["set"]},
        }}),
    );
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();
    ws.write(
        file,
        &ws.read(file).replace(
            "- [ ] Update the connector config\n",
            "- [x] Update the connector config\n",
        ),
    );

    let dry = ws.json(&["push", "--dry-run"]);
    assert_eq!(dry["results"][0]["ok"], true, "{dry}");
    assert_eq!(dry["results"][0]["ops"][0]["kind"], "update_checklist");

    let push = ws.json(&["push"]);
    assert_eq!(push["summary"]["ok"], 1, "{push}");
    assert!(
        ws.read(file).contains("- [x] Update the connector config"),
        "{}",
        ws.read(file)
    );
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// A property takes whatever it is given, read or not — another checklist app
/// behind the same field name, Smart Checklist switched off for the project. A
/// write the plugin did not take up is not reported as one it did.
#[test]
fn a_checklist_property_nothing_reads_fails_and_keeps_the_edit() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!(["PUT /issue/DC-77/properties/com.railsware.SmartChecklist.checklist"]),
    );
    ws.init();
    ws.json(&["config", "set", "checklist.apply_wait", "0"]);
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();
    let edited = ws.read(file).replace(
        "- [ ] Update the connector config\n",
        "- [x] Update the connector config\n",
    );
    ws.write(file, &edited);

    let push = ws.json_code(&["push"], 10);
    let result = &push["results"][0];
    assert_eq!(result["ok"], false, "{push}");
    assert_eq!(result["ops"][0]["status"], "failed", "{push}");
    assert!(
        result["ops"][0]["error"]
            .as_str()
            .unwrap()
            .contains("com.railsware.SmartChecklist.checklist"),
        "{push}"
    );
    assert_eq!(ws.read(file), edited, "the edit is still in the file");
}

/// Smart Checklist applies its property on its own schedule — a minute later,
/// on the instance that reported it. Push re-reads until the checklist shows,
/// rather than calling a write that is only late unapplied.
#[test]
fn a_checklist_the_plugin_applies_late_is_waited_for() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "late.json",
        &serde_json::json!({"PUT /issue/DC-77/properties/com.railsware.SmartChecklist.checklist": 2}),
    );
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();
    ws.write(
        file,
        &ws.read(file).replace(
            "- [ ] Update the connector config\n",
            "- [x] Update the connector config\n",
        ),
    );

    let push = ws.json(&["push"]);
    assert_eq!(push["summary"]["ok"], 1, "{push}");
    assert_eq!(push["results"][0]["ops"][0]["status"], "done", "{push}");
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    assert!(
        status["pending_ops"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

/// Later than push waits for: the op fails, honestly, and the edit stays. When
/// the plugin does catch up, the pull that brings its copy in finds the same
/// checklist on both sides — no conflict — and the op it leaves behind is spent.
#[test]
fn a_checklist_applied_after_the_wait_is_taken_in_by_the_next_pull() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "late.json",
        &serde_json::json!({"PUT /issue/DC-78/properties/com.railsware.SmartChecklist.checklist": 1}),
    );
    ws.init();
    ws.json(&["config", "set", "checklist.apply_wait", "0"]);
    ws.json(&["pull"]);
    let file = "DC-0078. Document the LDAP rollback plan.md";
    let edited = ws.read(file).replace(
        "## Checklist\n",
        "## Checklist\n\n- [ ] Draft the plan\n  Keep the window short\n",
    );
    ws.write(file, &edited);

    let push = ws.json_code(&["push", "DC-78"], 10);
    assert_eq!(push["results"][0]["ok"], false, "{push}");
    assert!(
        push["results"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("jired pull"),
        "{push}"
    );
    assert_eq!(ws.read(file), edited);

    let pull = ws.json(&["pull"]);
    assert!(pull["conflicts"].as_array().unwrap().is_empty(), "{pull}");
    assert_eq!(
        section(&ws.read(file), "## Checklist"),
        section(&edited, "## Checklist"),
        "the server's copy is the file's"
    );
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    assert!(
        status["pending_ops"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

/// A note written on an issue that has none comes back as it was written. With
/// nothing on the server to learn the spelling from, jired fell back to `>>`,
/// which the plugin reads as a nested quote and stores as `> > note` — every
/// note on a newly created issue grew a stray `> `.
#[test]
fn a_note_on_an_issue_with_none_round_trips() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = "DC-0078. Document the LDAP rollback plan.md";
    let edited = ws.read(file).replace(
        "## Checklist\n",
        "## Checklist\n\n- [ ] Draft the plan\n  Keep the window short\n",
    );
    ws.write(file, &edited);

    let dry = ws.json(&["push", "DC-78", "--dry-run"]);
    assert_eq!(
        dry["results"][0]["ops"][0]["request"]["body"],
        Value::from("- Draft the plan\n> Keep the window short\n"),
        "{dry}"
    );
    let push = ws.json(&["push", "DC-78"]);
    assert_eq!(push["summary"]["ok"], 1, "{push}");
    assert_eq!(
        section(&ws.read(file), "## Checklist").trim(),
        "- [ ] Draft the plan\n  Keep the window short"
    );
}

/// Item text that starts in brackets survives the round trip. Sent bare, the
/// plugin read `[03.11 18:00]` as the name of a custom status, had none such,
/// and dropped it: the server held `Check the release`, push failed waiting
/// for a checklist that was never coming, and the next pull met the plugin's
/// copy as a conflict.
#[test]
fn an_item_starting_in_brackets_keeps_them_on_the_server() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["config", "set", "checklist.apply_wait", "0"]);
    ws.json(&["pull"]);
    let file = "DC-0078. Document the LDAP rollback plan.md";
    let edited = ws.read(file).replace(
        "## Checklist\n",
        "## Checklist\n\n- [ ] [03.11 18:00] Check the release\n",
    );
    ws.write(file, &edited);

    let dry = ws.json(&["push", "DC-78", "--dry-run"]);
    assert_eq!(
        dry["results"][0]["ops"][0]["request"]["body"],
        Value::from("- \\[03.11 18:00\\] Check the release\n"),
        "{dry}"
    );
    let push = ws.json(&["push", "DC-78"]);
    assert_eq!(push["summary"]["ok"], 1, "{push}");
    assert_eq!(
        section(&ws.read(file), "## Checklist").trim(),
        "- [ ] [03.11 18:00] Check the release",
        "read back without the escape"
    );
    let pull = ws.json(&["pull"]);
    assert!(pull["conflicts"].as_array().unwrap().is_empty(), "{pull}");
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// The report's second half. A checklist the server would not take, on an
/// issue being created: the issue exists, so the create stands — but the
/// result is a failure, the checklist is still in the renamed file, `status`
/// sees it, and the op waits in `pending_ops`. It used to be `ok: true` with an
/// empty `## Checklist` and nothing anywhere to say what had been lost.
#[test]
fn a_new_issues_checklist_the_server_refused_stays_in_its_file() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let report = ws.json(&["create", "--summary", "Wire the audit log"]);
    let file = report["file"].as_str().unwrap().to_string();
    ws.write(
        &file,
        &ws.read(&file).replace(
            "## Checklist\n",
            "## Checklist\n\n- [ ] Draft the plan\n- [ ] Review it\n",
        ),
    );
    // A fresh fixture numbers new issues from 90001; this is the next key (ADR-0052).
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({
            "PUT /issue/DC-90001/properties/com.railsware.SmartChecklist.checklist": {
                "kind": "generic",
                "message": "HTTP 400: Field 'customfield_10206' cannot be set."
            }
        }),
    );

    let push = ws.json_code(&["push"], 1);
    assert_eq!(push["summary"]["ok"], 0, "{push}");
    assert_eq!(push["summary"]["failed"], 1, "{push}");
    let result = &push["results"][0];
    assert_eq!(result["ok"], false, "{push}");
    assert_eq!(result["new_key"], "DC-90001", "{push}");
    assert_eq!(result["ops"][0]["status"], "done", "{push}");
    assert_eq!(result["ops"][1]["kind"], "update_checklist", "{push}");
    assert_eq!(result["ops"][1]["status"], "failed", "{push}");

    let created = ws.read("DC-90001. Wire the audit log.md");
    assert_eq!(
        section(&created, "## Checklist").trim(),
        "- [ ] Draft the plan\n- [ ] Review it",
        "{created}"
    );
    let status = ws.json(&["status"]);
    assert!(
        status["dirty"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["key"] == "DC-90001"
                && d["fields"]
                    .as_array()
                    .unwrap()
                    .contains(&Value::from("checklist"))),
        "{status}"
    );
    assert!(
        status["pending_ops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|op| op["issue_key"] == "DC-90001" && op["kind"] == "update_checklist"),
        "{status}"
    );

    ws.write_fixture("faults.json", &serde_json::json!({}));
    let resumed = ws.json(&["push", "--resume"]);
    assert_eq!(resumed["summary"]["ok"], 1, "{resumed}");
    assert_eq!(resumed["results"][0]["key"], "DC-90001", "{resumed}");
    assert_eq!(resumed["results"][0]["ops"][0]["kind"], "update_checklist");
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    assert!(
        status["pending_ops"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

/// The field belongs to a plugin, and jired writes it only where it can prove
/// it reads the whole of it: rendering the *unedited* checklist has to
/// reproduce the text the server holds. Here it cannot — the item is mandatory,
/// which the section has no way to show — so the edit is refused out loud
/// rather than sent with the flag quietly dropped.
#[test]
fn a_checklist_jired_cannot_reproduce_is_refused_rather_than_flattened() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = Deployment::DataCenter.issue_file();

    ws.mutate_remote("DC-77", |issue| {
        issue["fields"]["customfield_10206"] =
            Value::from("- Update the connector config\n! Sign it off\n");
    });
    ws.json(&["pull"]);

    let text = ws
        .read(file)
        .replace("- [ ] Update the connector config", "- [x] Done it");
    ws.write(file, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let warning = dry["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("Checklist"), "{dry}");
    assert!(warning.contains("not modelled"), "{dry}");
    assert!(
        dry["results"].as_array().unwrap().is_empty(),
        "nothing else was planned: {dry}"
    );
}
