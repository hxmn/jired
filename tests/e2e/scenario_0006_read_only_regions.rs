use crate::workspace::{for_each_deployment, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// The hash `state.db` keeps of a file it wrote.
fn content_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("sha256:{}", hex::encode(Sha256::digest(text)))
}

#[test]
fn editing_a_read_only_region_blocks_the_push_with_exit_6() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "Do not deploy before the cert rotation.",
        "Do not deploy before the cert rotation. EDITED BY HAND.",
    );
    ws.write(ISSUE_FILE, &text);

    let report = ws.json_code(&["push"], 6);
    let failed = &report["results"][0];
    assert_eq!(failed["key"], "PROJ-142");
    assert_eq!(failed["ok"], false);
    assert_eq!(failed["error_kind"], "lossy");
    assert!(failed["hint"].as_str().unwrap().contains("--allow-lossy"));
}

/// A comment carries regions of its own, and the gate used to look only at the
/// description. The edit was dropped on the way out — the payload is rebuilt
/// from the store — and push reported success having sent the original text
/// back over somebody else's comment.
#[test]
fn editing_a_region_inside_a_comment_blocks_the_push_too() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let file = ws.issue_file();
    let text = ws.read(file);
    assert!(
        text.contains("Checked against the audit log"),
        "the fixture comment must carry a region:\n{text}"
    );
    ws.write(
        file,
        &text.replace(
            "Checked against the audit log",
            "Checked against the audit log twice",
        ),
    );

    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["key"], "DC-77");
    assert_eq!(dirty["lossy_touched"], true, "{dirty}");

    let report = ws.json_code(&["push", "DC-77"], 6);
    let failed = &report["results"][0];
    assert_eq!(failed["ok"], false);
    assert_eq!(failed["error_kind"], "lossy");
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("a read-only region was edited"),
        "{failed}"
    );
    assert!(failed["hint"].as_str().unwrap().contains("--allow-lossy"));
}

/// The flag the error points at has to do what the error says it does. It used
/// to skip the gate and nothing else, so the conversion still rebuilt the
/// region from the store: the edit that the flag was reached for was dropped,
/// and the original markup — the thing `--allow-lossy` says it replaces — was
/// sent straight back.
#[test]
fn allow_lossy_sends_the_edited_text_rather_than_the_original_markup() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "Do not deploy before the cert rotation.",
        "Do not deploy until the cert rotation lands.",
    );
    ws.write(ISSUE_FILE, &text);

    let journal = ws.path().join("calls.jsonl");
    let out = ws
        .cmd(&["push", "PROJ-142", "--json", "--allow-lossy"])
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let sent = std::fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|c| c["body"]["fields"]["description"].as_object().cloned())
        .expect("a description update was sent");
    let sent = serde_json::to_string(&sent).unwrap();

    assert!(
        sent.contains("Do not deploy until the cert rotation lands."),
        "the edit is what the flag exists to send:\n{sent}"
    );
    assert!(
        !sent.contains("\"panel\""),
        "the panel is what the flag says it replaces:\n{sent}"
    );
}

/// PROJ-150 keeps a media node inside a bullet, so its markers are written at
/// the list's indent rather than at the left margin. The gate used to read that
/// indent as an edit and refuse the issue for anything at all — booking time
/// against it, labelling it — while `status` and `diff` said the description
/// was clean.
#[test]
fn an_indented_region_does_not_block_a_change_elsewhere_in_the_issue() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let file = "PROJ-0150. Rotate IdP certificate.md";
    assert!(
        ws.read(file).contains("  <!--jired:raw:"),
        "the fixture must carry a region indented under a bullet:\n{}",
        ws.read(file)
    );

    ws.json(&[
        "logwork",
        "PROJ-150",
        "1h",
        "--started",
        "2026-08-24T09:00:00Z",
    ]);
    ws.json(&["label", "add", "probe-label", "PROJ-150"]);

    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["key"], "PROJ-150");
    assert_eq!(
        dirty["lossy_touched"], false,
        "nothing touched the region: {dirty}"
    );

    let report = ws.json(&["push"]);
    let result = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "PROJ-150")
        .expect("PROJ-150 was pushed");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// The indent is not only on the marker's line. DC-78 carries a colour macro
/// inside a numbered item and another inside a nested bullet: both open
/// mid-line, and their approximation runs onto a second line that the list
/// indents and the store never saw.
#[test]
fn a_region_running_past_its_first_line_does_not_block_the_issue() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let file = "DC-0078. Document the LDAP rollback plan.md";
    let text = ws.read(file);
    assert!(
        text.contains("1. Restore the previous secret <!--jired:raw:"),
        "the fixture must open a region mid-item:\n{text}"
    );
    assert!(
        text.contains("\n   verified on staging<!--/jired:raw:"),
        "the region must run onto an indented line:\n{text}"
    );
    assert!(
        text.contains("\n    connection count<!--/jired:raw:"),
        "the nested bullet must indent further still:\n{text}"
    );

    ws.json(&[
        "logwork",
        "DC-78",
        "1h",
        "--started",
        "2026-08-24T09:00:00Z",
    ]);

    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["key"], "DC-78");
    assert_eq!(
        dirty["lossy_touched"], false,
        "nothing touched either region: {dirty}"
    );

    let report = ws.json(&["push"]);
    let result = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "DC-78")
        .expect("DC-78 was pushed");
    assert_eq!(result["ok"], true, "{result}");

    let text = ws.read(file).replace(
        "\n   verified on staging",
        "\n   verified on staging and in production",
    );
    ws.write(file, &text);
    let blocked = ws.json_code(&["push", "DC-78"], 6);
    assert_eq!(blocked["results"][0]["error_kind"], "lossy");
}

/// A Data Center description typed on Windows separates its lines with
/// `\r\n`, and a table no Markdown table can hold comes into the file whole,
/// as a read-only region. The file is written with `\n`; the store kept the
/// region with the server's `\r\n`, so the two never matched, and an issue
/// jired had just pulled was refused as an edited region for a change to one
/// of its fields — every time, `reset` and `pull --force` included.
#[test]
fn a_region_from_a_description_with_windows_line_endings_is_not_an_edit() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.mutate_remote("DC-79", |issue| {
        issue["fields"]["description"] = "Load figures:\r\n\r\n\
             ||Site||Before||After||\r\n\
             |north|61|14,9|\r\n\
             |south||8|\r\n\r\n\
             Signed off."
            .into();
    });
    ws.init();
    ws.json(&["pull"]);
    let file = "DC-0079. Update the connector config.md";
    assert!(
        ws.read(file)
            .contains("**[jired: Jira table — read-only]**"),
        "the empty cell must keep the table read-only:\n{}",
        ws.read(file)
    );

    ws.json(&["set", "--field", "labels", "--value", "x", "DC-79"]);
    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["key"], "DC-79");
    assert_eq!(dirty["lossy_touched"], false, "{dirty}");

    let plan = ws.json(&["push", "DC-79", "--dry-run"]);
    let result = &plan["results"][0];
    assert_eq!(result["ok"], true, "{plan:#}");
    let ops = result["ops"].to_string();
    assert!(ops.contains("labels"), "{plan:#}");
    assert!(!ops.contains("description"), "{plan:#}");
}

/// A file keeps the rendering of the jired that wrote it for as long as the
/// server has nothing new for it: a pull leaves an issue it is level with
/// alone. `diff`, `status` and `push` compare against today's rendering, and
/// only stop short of it while the file is byte for byte what was written.
/// Staging a field ended that, and every way the old rendering differed from
/// today's became an edit to send: a bracket the checklist used to show
/// escaped, an image with parameters that used to be prose and is now a
/// read-only region — sent, the image would have become its own source text.
#[test]
fn staging_a_field_in_an_old_rendering_stages_only_the_field() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.mutate_remote("DC-77", |issue| {
        issue["fields"]["customfield_10206"] =
            "+ \\[02.11\\] Check the release\n- Update the connector config\n".into();
        let description = issue["fields"]["description"].as_str().unwrap();
        issue["fields"]["description"] =
            format!("{description}\n\nThe dashboard: !image-1.png|thumbnail!").into();
    });
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let today = ws.read(file);
    assert!(today.contains("- [x] [02.11] Check the release"), "{today}");
    let region = |text: &str| -> Option<String> {
        let (before, after) = text.split_once("**[jired: image image-1.png — read-only]**")?;
        let (_, open) = before.rsplit_once("<!--jired:raw:")?;
        let (body, close) = after.split_once("<!--/jired:raw:")?;
        let (id, _) = close.split_once("-->")?;
        Some(format!(
            "<!--jired:raw:{open}**[jired: image image-1.png — read-only]**{body}<!--/jired:raw:{id}-->"
        ))
    };
    let image = region(&today).unwrap_or_else(|| panic!("no image region:\n{today}"));

    let old = today.replace(&image, r"!image-1.png\|thumbnail!").replace(
        "- [x] [02.11] Check the release",
        r"- [x] \[02.11\] Check the release",
    );
    ws.write(file, &old);
    let db = rusqlite::Connection::open(ws.path().join(".jired/state.db")).unwrap();
    db.execute(
        "UPDATE issue SET base_md_hash = ?1 WHERE key = 'DC-77'",
        [content_hash(&old)],
    )
    .unwrap();
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));

    ws.json(&[
        "set",
        "--field",
        "labels",
        "--value",
        "x",
        "DC-77",
        "--dry-run",
    ]);
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));

    ws.json(&["set", "--field", "labels", "--value", "x", "DC-77"]);

    let diff = ws.json(&["diff", "DC-77"]);
    let issue = &diff["issues"][0];
    assert_eq!(issue["sections"], json!([]), "{diff:#}");
    assert_eq!(diff["stat"]["fields"], 1, "only the label: {diff:#}");
    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["fields"], json!(["labels"]), "{dirty}");
    assert_eq!(dirty["lossy_touched"], false, "{dirty}");

    let now = ws.read(file);
    assert_eq!(region(&now).as_deref(), Some(image.as_str()), "{now}");
    assert!(now.contains("- [x] [02.11] Check the release"), "{now}");
    let plan = ws.json(&["push", "DC-77", "--dry-run"]);
    let ops = plan["results"][0]["ops"].to_string();
    assert_eq!(plan["results"][0]["ok"], true, "{plan:#}");
    assert!(!ops.contains("description"), "{plan:#}");
    assert!(!ops.contains("checklist"), "{plan:#}");
}

#[test]
fn an_untouched_lossy_region_pushes_back_byte_identically() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "Steps to reproduce are below.",
        "Steps to reproduce are listed below.",
    );
    ws.write(ISSUE_FILE, &text);

    let journal = ws.path().join("calls.jsonl");
    let out = ws
        .cmd(&["push"])
        .arg("--json")
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let calls: Vec<Value> = std::fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let description = calls
        .iter()
        .find_map(|c| c["body"]["fields"]["description"].as_object().cloned())
        .expect("a description update was sent");

    let panel = description["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["type"] == "panel")
        .expect("the panel survived the round trip");

    assert_eq!(
        serde_json::to_string(panel).unwrap(),
        serde_json::to_string(&serde_json::json!({
            "type": "panel",
            "attrs": { "panelType": "warning" },
            "content": [{
                "type": "paragraph",
                "content": [{ "type": "text", "text": "Do not deploy before the cert rotation." }]
            }]
        }))
        .unwrap()
    );
}

/// A read-only region can only go back where it came from. Quoted into a new
/// comment it had no original there, and went out as nothing, text and all.
#[test]
fn a_region_copied_into_a_new_comment_is_refused_not_dropped() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ISSUE_FILE);
    let (_, open) = text.split_once("<!--jired:raw:").unwrap();
    let (body, close) = open.split_once("<!--/jired:raw:").unwrap();
    let (id, _) = close.split_once("-->").unwrap();
    let region = format!("<!--jired:raw:{body}<!--/jired:raw:{id}-->");
    let edited = text.replace(
        "## Comments\n",
        &format!("## Comments\n\n### [new]\n\nAs the panel says:\n\n{region}\n"),
    );
    ws.write(ISSUE_FILE, &edited);

    let report = ws.json_code(&["push"], 2);
    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    assert!(
        result["error"].as_str().unwrap().contains("a new comment"),
        "{report}"
    );
}

#[test]
fn an_untouched_lossy_region_survives_a_push_on_both_deployments() {
    for_each_deployment(|ws| {
        let file = ws.issue_file();
        let line = ws.deployment.editable_line();
        let text = ws
            .read(file)
            .replace(line, "Edited outside the read-only block.");
        assert!(
            !text.contains(line),
            "{:?}: edit did not apply",
            ws.deployment
        );
        ws.write(file, &text);

        let journal = ws.path().join("calls.jsonl");
        let out = ws
            .cmd(&["push", "--json"])
            .env("JIRED_FIXTURE_JOURNAL", &journal)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}: {}",
            ws.deployment,
            String::from_utf8_lossy(&out.stderr)
        );

        let calls: Vec<Value> = std::fs::read_to_string(&journal)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let description = calls
            .iter()
            .find_map(|c| {
                c["body"]["fields"]["description"]
                    .as_str()
                    .map(str::to_string)
            })
            .or_else(|| {
                calls.iter().find_map(|c| {
                    c["body"]["fields"]["description"]
                        .as_object()
                        .map(|o| serde_json::to_string(o).unwrap())
                })
            })
            .unwrap_or_else(|| panic!("{:?}: no description was sent", ws.deployment));

        match ws.deployment {
            Deployment::Cloud => assert!(
                description.contains("\"type\":\"panel\""),
                "the panel node must be rebuilt verbatim: {description}"
            ),
            Deployment::DataCenter => assert!(
                description.contains("{panel:title=Change freeze}")
                    && description
                        .contains("No directory changes during the release window.\n{panel}"),
                "the panel macro must be rebuilt verbatim: {description}"
            ),
        }
        assert!(description.contains("Edited outside the read-only block."));
    });
}

#[test]
fn editing_a_read_only_region_is_blocked_on_both_deployments() {
    for_each_deployment(|ws| {
        let file = ws.issue_file();
        let needle = match ws.deployment {
            Deployment::Cloud => "Do not deploy before the cert rotation.",
            Deployment::DataCenter => "No directory changes during the release window.",
        };
        let text = ws.read(file).replace(needle, "Rewritten by hand.");
        ws.write(file, &text);

        let report = ws.json_code(&["push"], 6);
        let failed = &report["results"][0];
        assert_eq!(failed["error_kind"], "lossy", "{:?}", ws.deployment);
        assert_eq!(failed["key"], ws.deployment.key());
    });
}

/// One issue that cannot be pushed must not hide the ones that went out.
#[test]
fn a_lossy_block_does_not_discard_the_rest_of_the_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "Do not deploy before the cert rotation.",
        "Do not deploy before the cert rotation. EDITED.",
    );
    ws.write(ISSUE_FILE, &text);
    ws.json(&["comment", "PROJ-143", "-m", "this one is fine"]);

    let report = ws.json_code(&["push"], 6);
    let results = report["results"].as_array().unwrap();
    assert!(
        results
            .iter()
            .any(|r| r["key"] == "PROJ-143" && r["ok"] == true),
        "the clean issue must still be pushed: {report}"
    );
    assert!(
        results
            .iter()
            .any(|r| r["key"] == "PROJ-142" && r["error_kind"] == "lossy"),
        "{report}"
    );
}
