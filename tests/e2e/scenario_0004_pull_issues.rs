use crate::workspace::{
    break_snapshots, for_each_deployment, now_rfc3339, Deployment, Ws, ISSUE_FILE,
};
use serde_json::{json, Value};

/// Change an issue on the "server" as of `minutes` ago, and say the last
/// fetch was `watermark` minutes ago: the order of events a scoped pull can
/// get wrong, without waiting out the five minutes a fetch looks back.
fn edited_before(ws: &Ws, key: &str, minutes: i64, watermark: i64) {
    let ago = |m: i64| {
        (chrono::Utc::now() - chrono::Duration::minutes(m))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    let at = ago(minutes);
    ws.mutate_remote(key, |issue| {
        issue["fields"]["summary"] = "Edited by a colleague".into();
    });
    let path = ws.fixtures.join("issues.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut issues: Value = serde_json::from_str(&text).unwrap();
    for issue in issues.as_array_mut().unwrap() {
        if issue["key"] == key {
            issue["fields"]["updated"] = at.clone().into();
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();
    let db = rusqlite::Connection::open(ws.path().join(".jired/state.db")).unwrap();
    db.execute(
        "UPDATE workspace SET value = ?1 WHERE key = 'last_fetch_at'",
        [ago(watermark)],
    )
    .unwrap();
}

#[test]
fn pull_writes_one_file_per_issue() {
    let ws = Ws::new();
    ws.init();
    let report = ws.json(&["pull"]);

    assert_eq!(report["schema"], "jired/pull/1");
    assert_eq!(report["created"].as_array().unwrap().len(), 3);
    assert_eq!(report["conflicts"], json!([]));

    for name in [
        ISSUE_FILE,
        "PROJ-0143. Add integration test.md",
        "PROJ-0150. Rotate IdP certificate.md",
    ] {
        assert!(ws.path().join(name).is_file(), "missing {name}");
    }
}

#[test]
fn the_written_file_has_the_documented_structure() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ISSUE_FILE);

    assert!(text.starts_with("---\n"));
    assert!(text.contains("key: PROJ-142"));
    assert!(text.contains("summary: Fix login flow"));
    assert!(
        text.contains("assignee: '@[Ilya A](5b10a2ilya)'")
            || text.contains("assignee: \"@[Ilya A](5b10a2ilya)\"")
    );
    assert!(text.contains("story_points: 5"));
    assert!(text.contains("customfield_10456"));

    assert!(text.contains("\n# Fix login flow\n"));
    assert!(text.contains("\n## Description\n"));
    assert!(text.contains("\n## Checklist\n"));
    assert!(text.contains("\n## Comments\n"));
    assert!(text.contains("\n## Worklogs\n"));
    assert!(text.contains("\n## Attachments\n"));

    assert!(text.contains("- [ ] PROJ-143 Add integration test"));
    assert!(text.contains("- [x] PROJ-144 Update runbook"));
    assert!(text.contains("### [c-10812] Jane D — 2026-08-15T10:32:00Z"));
    assert!(text.contains("Repro confirmed on staging."));
    assert!(text.contains("### [w-10500] 2h 30m — Jane D — 2026-08-15T09:00:00Z"));
    assert!(text.contains("Chased the redirect loop."));
    assert!(text.contains("login-trace.har"));
}

#[test]
fn a_lossy_region_is_marked_and_flagged_in_frontmatter() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ISSUE_FILE);

    assert!(
        text.contains("lossy: true"),
        "the panel must set the lossy flag"
    );
    assert!(
        text.contains("<!--jired:raw:"),
        "the panel must render as a marker pair"
    );
    assert!(text.contains("<!--/jired:raw:"));
    assert!(
        text.contains("Do not deploy before the cert rotation."),
        "the approximation must show the panel's text"
    );
}

#[test]
fn re_pulling_an_unchanged_project_touches_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let before = std::fs::metadata(ws.path().join(ISSUE_FILE))
        .unwrap()
        .modified()
        .unwrap();
    let text_before = ws.read(ISSUE_FILE);

    let report = ws.json(&["pull"]);
    assert_eq!(report["created"].as_array().unwrap().len(), 0);
    assert_eq!(report["updated"].as_array().unwrap().len(), 0);
    assert_eq!(report["unchanged"], 3);

    assert_eq!(text_before, ws.read(ISSUE_FILE));
    assert_eq!(
        before,
        std::fs::metadata(ws.path().join(ISSUE_FILE))
            .unwrap()
            .modified()
            .unwrap(),
        "an unchanged issue must not be rewritten"
    );
}

/// A pull has to say what it brought in, not just that something moved.
#[test]
fn pull_reports_what_changed_field_by_field() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["status"] = serde_json::json!({"id": "4", "name": "In Review"});
        issue["fields"]["labels"] = serde_json::json!(["auth", "backend", "sso"]);
        issue["fields"]["customfield_10456"] = serde_json::json!({"value": "Engineering"});
        issue["fields"]["description"]["content"][0]["content"][0]["text"] = "Rewritten.".into();
    });

    let report = ws.json(&["pull"]);
    let updated = &report["updated"][0];
    assert_eq!(updated["key"], "PROJ-142");

    let changes: std::collections::HashMap<&str, &Value> = updated["changes"]
        .as_array()
        .expect("per-field changes")
        .iter()
        .map(|c| (c["field"].as_str().unwrap(), c))
        .collect();

    let status = changes["status"];
    assert_eq!(status["from"], "In Progress");
    assert_eq!(status["to"], "In Review");

    let labels = changes["labels"];
    assert_eq!(labels["from"], "auth, backend");
    assert_eq!(labels["to"], "auth, backend, sso");

    let team = changes["custom.customfield_10456"];
    assert_eq!(team["label"], "Team");
    assert_eq!(team["from"], "Platform");
    assert_eq!(team["to"], "Engineering");

    let body = changes["description"];
    assert!(body["added"].as_u64().unwrap() > 0, "{body}");
    assert!(
        body["from"].is_null(),
        "a body diff carries no values: {body}"
    );

    let names: Vec<&str> = updated["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert!(names.contains(&"status"), "{names:?}");
    assert!(names.contains(&"custom"), "{names:?}");

    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("unchanged"), "{text}");
}

/// A pull listed keys alone, which say what moved only to someone who knows
/// the project's numbers by heart. Each issue goes by its summary as well, on
/// the terminal and in the JSON.
#[test]
fn pull_names_each_issue_by_its_summary() {
    let ws = Ws::new();
    ws.init();
    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("  new       PROJ-142  Fix login flow\n"),
        "{text}"
    );
    assert!(
        text.contains("  new       PROJ-150  Rotate IdP certificate\n"),
        "{text}"
    );

    ws.mutate_remote("PROJ-143", |issue| {
        issue["fields"]["summary"] = "Add an integration test for SSO".into();
    });
    let plan = ws.json(&["pull", "--dry-run"]);
    let renamed = plan["updated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["key"] == "PROJ-143")
        .unwrap_or_else(|| panic!("PROJ-143 is updated: {plan:#}"));
    assert_eq!(
        renamed["summary"], "Add an integration test for SSO",
        "{plan:#}"
    );
    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("  updated   PROJ-143  Add an integration test for SSO\n"),
        "{text}"
    );

    let edited = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Ours");
    ws.write(ISSUE_FILE, &edited);
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Theirs".into();
    });
    let report = ws.json_code(&["pull"], 5);
    assert_eq!(report["conflicts"][0]["key"], "PROJ-142", "{report:#}");
    assert_eq!(report["conflicts"][0]["summary"], "Theirs", "{report:#}");
    let out = ws.cmd(&["pull", "--no-fetch"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("  conflict  PROJ-142  Theirs  [summary]\n"),
        "{text}"
    );
}

/// A new comment is a change worth reporting, without printing the comment.
#[test]
fn pull_counts_new_comments_rather_than_quoting_them() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    ws.mutate_remote("PROJ-142", |issue| {
        let comments = issue["fields"]["comment"]["comments"]
            .as_array_mut()
            .unwrap();
        comments.push(serde_json::json!({
            "id": "10999",
            "author": {"accountId": "5b1af9", "displayName": "Jane D"},
            "created": "2026-08-20T10:00:00.000+0000",
            "updated": "2026-08-20T10:00:00.000+0000",
            "body": {"type": "doc", "version": 1, "content": [
                {"type": "paragraph", "content": [{"type": "text", "text": "One more thing."}]}
            ]}
        }));
    });

    let report = ws.json(&["pull"]);
    let change = report["updated"][0]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["field"] == "comments")
        .expect("a comments change")
        .clone();
    assert_eq!(change["added"], 1);
    assert_eq!(change["removed"], 0);
}

/// A corrected worklog is `1 edited`, not `1 entries → 1 entries`. An issue
/// the server moved without changing anything the file shows says what did
/// move — its `updated` — rather than `updated PROJ-142 []`.
#[test]
fn pull_names_an_edited_worklog() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let change = |report: &Value, field: &str| -> Value {
        report["updated"][0]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["field"] == field)
            .unwrap_or_else(|| panic!("no {field} change: {report}"))
            .clone()
    };

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["worklog"]["worklogs"][0]["timeSpent"] = "3h".into();
        issue["fields"]["worklog"]["worklogs"][0]["timeSpentSeconds"] = 10800.into();
    });
    let report = ws.json(&["pull"]);
    let worklogs = change(&report, "worklogs");
    assert_eq!(worklogs["to"], "1 edited", "{report}");
    assert_eq!(worklogs["added"], 0);
    assert!(worklogs["from"].is_null(), "{worklogs}");
}

/// One server change per test: `mutate_remote` stamps whole seconds, and a
/// second change inside the same second is not one an incremental fetch sees.
#[test]
fn pull_names_a_bare_timestamp_move_rather_than_an_empty_list() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.mutate_remote("PROJ-142", |_| {});
    let report = ws.json(&["pull"]);
    let changes = report["updated"][0]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{report}");
    assert_eq!(changes[0]["field"], "updated", "{report}");
    assert_eq!(
        report["updated"][0]["fields"],
        serde_json::json!(["updated"])
    );
}

#[test]
fn a_remote_summary_change_renames_the_file_and_keeps_the_key() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Fix the SSO login flow".into();
    });

    let report = ws.json(&["pull"]);
    let renamed = report["renamed"].as_array().unwrap();
    assert_eq!(renamed.len(), 1);
    assert_eq!(renamed[0]["key"], "PROJ-142");
    assert_eq!(renamed[0]["from"], ISSUE_FILE);
    assert_eq!(renamed[0]["to"], "PROJ-0142. Fix the SSO login flow.md");

    assert!(!ws.path().join(ISSUE_FILE).exists());
    assert!(ws
        .path()
        .join("PROJ-0142. Fix the SSO login flow.md")
        .is_file());
}

/// A pull of one issue read one issue, so it says nothing about the rest of
/// the project: moving the watermark hid an edit made to another issue
/// before it from every incremental pull after.
#[test]
fn a_pull_of_one_issue_does_not_hide_an_edit_to_another() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    edited_before(&ws, "PROJ-150", 30, 60);

    ws.json(&["pull", "PROJ-142"]);
    let report = ws.json(&["pull"]);
    assert!(report.to_string().contains("PROJ-150"), "{report}");
    let file = std::fs::read_dir(ws.path())
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("PROJ-0150."))
        .unwrap();
    assert!(file
        .file_name()
        .to_string_lossy()
        .contains("Edited by a colleague"));
}

/// An issue asked for by key is read whatever its `updated`: one the
/// watermark had passed came back as nothing to pull.
#[test]
fn an_issue_named_to_pull_is_read_even_behind_the_watermark() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    edited_before(&ws, "PROJ-150", 30, 0);

    let report = ws.json(&["pull", "PROJ-150"]);
    assert!(report.to_string().contains("PROJ-150"), "{report}");
    assert!(std::fs::read_dir(ws.path())
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy() == "PROJ-0150. Edited by a colleague.md"));
}

/// A name the filesystem refuses is a byte count, not a character count, and
/// a file that cannot be written fails its own issue: eighty CJK characters
/// of summary stopped the pull, and every issue after it went unwritten.
#[test]
fn a_long_summary_and_a_file_that_cannot_be_written_stop_nothing_else() {
    let ws = Ws::new();
    ws.init();
    let summary = "日本語の要約".repeat(20);
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = summary.clone().into();
    });
    std::fs::create_dir_all(ws.path().join("PROJ-0143. Add integration test.md/x")).unwrap();

    let report = ws.json_code(&["pull"], 1);
    assert_eq!(report["failed"][0]["key"], "PROJ-143", "{report}");
    assert!(ws
        .path()
        .join("PROJ-0150. Rotate IdP certificate.md")
        .is_file());
    let long = std::fs::read_dir(ws.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("PROJ-0142."))
        .expect("PROJ-142 was written");
    assert!(long.len() < 255 && long.contains("日本語"), "{long}");
}

/// A fetch the network drops part way keeps the pages it had, and the next
/// one goes on from there: every page was held in memory and stored at the
/// end, so a failure on the last page of a first fetch kept nothing.
#[test]
fn an_interrupted_fetch_keeps_its_pages_and_goes_on_from_them() {
    let ws = Ws::new();
    ws.init();
    ws.write_fixture("search-page.json", &serde_json::json!({"max": 1}));
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({"POST /search": {"kind": "network", "message": "reset", "after": 2}}),
    );
    ws.json_err(&["fetch"], 4);
    let stored = |ws: &Ws| -> i64 {
        let db = rusqlite::Connection::open(ws.path().join(".jired/state.db")).unwrap();
        db.query_row(
            "SELECT count(*) FROM issue WHERE remote_raw IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(stored(&ws), 2, "the two pages that arrived are kept");

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let report = ws.json(&["fetch"]);
    assert_eq!(report["resumed"], true, "{report}");
    assert_eq!(stored(&ws), 3);
    let report = ws.json(&["fetch"]);
    assert_eq!(report["resumed"], false, "{report}");
}

/// An issue payload carries only the first page of comments — 50 on a stock
/// instance — and says how many there are. A file that shows the page and not
/// the count reads as a discussion that stopped, which is exactly wrong on the
/// long-running issues where it happens.
#[test]
fn every_comment_is_pulled_when_the_issue_payload_pages_them() {
    for deployment in [Deployment::Cloud, Deployment::DataCenter] {
        let ws = Ws::of(deployment);
        ws.init();
        ws.json(&["pull"]);
        let key = deployment.key();

        ws.mutate_remote(key, |issue| {
            issue["fields"]["comment"]["total"] = 3.into();
        });
        let body = |n: u32| match deployment {
            Deployment::Cloud => serde_json::json!({
                "type": "doc", "version": 1,
                "content": [{"type": "paragraph",
                             "content": [{"type": "text", "text": format!("page comment {n}")}]}]
            }),
            Deployment::DataCenter => serde_json::json!(format!("page comment {n}")),
        };
        ws.write_fixture(
            &format!("comments-{key}.json"),
            &serde_json::json!({
                "startAt": 0, "maxResults": 100, "total": 3,
                "comments": [
                    {"id": "90001", "body": body(1), "created": "2026-08-15T10:00:00.000+0000",
                     "updated": "2026-08-15T10:00:00.000+0000",
                     "author": {"displayName": "Jane D", "name": "jane", "accountId": "5b1af9"}},
                    {"id": "90002", "body": body(2), "created": "2026-08-15T11:00:00.000+0000",
                     "updated": "2026-08-15T11:00:00.000+0000",
                     "author": {"displayName": "Jane D", "name": "jane", "accountId": "5b1af9"}},
                    {"id": "90003", "body": body(3), "created": "2026-08-15T12:00:00.000+0000",
                     "updated": "2026-08-15T12:00:00.000+0000",
                     "author": {"displayName": "Jane D", "name": "jane", "accountId": "5b1af9"}},
                ]
            }),
        );

        ws.json(&["pull"]);
        let text = ws.read(deployment.issue_file());
        for n in 1..=3 {
            assert!(
                text.contains(&format!("page comment {n}")),
                "{deployment:?}: comment {n} of 3 is missing from:\n{text}"
            );
        }
    }
}

#[test]
fn data_center_wiki_markup_becomes_markdown() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ws.issue_file());

    assert!(text.contains("### Steps"), "h3 heading:\n{text}");
    assert!(text.contains("- Generate the replacement secret"));
    assert!(
        text.contains("```java"),
        "fenced code with a language:\n{text}"
    );
    assert!(text.contains("| Environment | Owner |"), "table:\n{text}");
    assert!(text.contains("@[jane](jane)"), "mention:\n{text}");

    assert!(text.contains("assignee: '@[Ilya A](ilya)'"), "{text}");

    assert!(text.contains("lossy: true"));
    assert!(text.contains("<!--jired:raw:"));
    assert!(text.contains("No directory changes during the release window."));
}

/// What is literal text in the file reaches Jira as text: wiki markup reads
/// `+x+` as an underline and `-x-` as a strikethrough, so they are escaped,
/// while a hyphen inside a word is left as it is.
#[test]
fn literal_markup_characters_are_escaped_on_data_center() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(ws.issue_file()).replace(
        "for the rollback plan.",
        "for the rollback plan.\n\nSigns: +plus+ and -minus-, a well-known ^caret^.",
    );
    ws.write(ws.issue_file(), &text);

    let report = ws.json(&["push", "--dry-run"]);
    let ops = report["results"][0]["ops"].as_array().unwrap();
    let sent = ops
        .iter()
        .find_map(|op| op["request"]["body"]["fields"]["description"].as_str())
        .unwrap_or_else(|| panic!("no description in the plan: {report}"));
    assert!(
        sent.ends_with("Signs: \\+plus\\+ and \\-minus\\-, a well-known \\^caret\\^."),
        "{sent}"
    );
    assert!(sent.contains("{panel:title=Change freeze}"), "{sent}");
}

/// A description the reader could not convert stopped the whole pull, and an
/// issue new to the workspace with it could never be pulled at all. It now
/// fails that issue, and every other one is pulled.
#[test]
fn an_issue_that_cannot_be_converted_fails_alone_in_a_pull() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let first = ws.json(&["pull"]);
    let files: Vec<String> = first["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["file"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(files.len(), 3, "{first:#}");
    let on_disk = ws.read(ws.issue_file());

    let db = rusqlite::Connection::open(ws.path().join(".jired/state.db")).unwrap();
    db.execute(
        "UPDATE issue SET remote_updated = '2099-01-01T00:00:00.000+0000' WHERE key = 'DC-77'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE issue SET base_raw = NULL, base_updated = NULL, base_md_hash = NULL \
         WHERE key IN ('DC-78', 'DC-79')",
        [],
    )
    .unwrap();
    for file in files.iter().filter(|f| !f.starts_with("DC-0077")) {
        std::fs::remove_file(ws.path().join(file)).unwrap();
    }
    break_snapshots(&ws, "remote_raw", &["DC-77", "DC-79"]);

    let report = ws.json_code(&["pull", "--no-fetch"], 1);
    let failed = report["failed"].as_array().unwrap();
    let keys: Vec<&str> = failed.iter().map(|f| f["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["DC-77", "DC-79"], "{report:#}");
    assert_eq!(failed[0]["file"], ws.issue_file(), "{report:#}");
    assert!(failed[1]["file"].is_null(), "not on disk: {report:#}");
    assert!(
        failed[0]["error"].as_str().unwrap().contains("DC-77"),
        "{report:#}"
    );
    assert_eq!(report["created"][0]["key"], "DC-78", "{report:#}");
    assert_eq!(ws.read(ws.issue_file()), on_disk, "left as it was");

    let human = ws.cmd(&["pull", "--no-fetch"]).output().unwrap();
    let text = String::from_utf8_lossy(&human.stdout);
    assert_eq!(human.status.code(), Some(1), "{text}");
    assert!(text.contains("failed    DC-77"), "{text}");
    assert!(text.contains("2 failed"), "{text}");
}

/// An issue level with the server has nothing to pull, so it is not
/// converted: a plain pull failed over one that had not moved in weeks.
#[test]
fn an_issue_level_with_the_server_is_not_converted() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    break_snapshots(&ws, "remote_raw", &["DC-77"]);
    let report = ws.json(&["pull", "--no-fetch"]);
    assert!(report.get("failed").is_none(), "{report:#}");
    assert_eq!(report["unchanged"], 3, "{report:#}");
}

/// Two writes inside one second — an upload, then an edit straight after it
/// — share the stored stamp, which is to the second. The pull read the second
/// one as no change and left the file behind the server.
#[test]
fn an_edit_in_the_same_second_as_the_last_sync_is_pulled() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let second = now_rfc3339();
    let set = |millis: &str, description: Option<&str>| {
        let path = ws.fixtures.join("issues.json");
        let mut issues: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for issue in issues.as_array_mut().unwrap() {
            if issue["key"] == "DC-77" {
                issue["fields"]["updated"] = second.replace('Z', &format!(".{millis}Z")).into();
                if let Some(d) = description {
                    issue["fields"]["description"] = d.into();
                }
            }
        }
        std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();
    };
    set("100", None);
    ws.json(&["pull"]);
    set("480", Some("Edited in the same second."));

    let report = ws.json(&["pull"]);
    let updated: Vec<&str> = report["updated"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["key"].as_str())
        .collect();
    assert_eq!(updated, ["DC-77"], "{report}");
    assert!(ws
        .read(ws.issue_file())
        .contains("Edited in the same second."));

    let again = ws.json(&["pull"]);
    assert!(again["updated"].as_array().unwrap().is_empty(), "{again}");
}

#[test]
fn a_pull_is_a_no_op_on_both_deployments() {
    for_each_deployment(|ws| {
        let before = ws.read(ws.issue_file());
        let report = ws.json(&["pull"]);
        assert_eq!(
            report["updated"].as_array().unwrap().len(),
            0,
            "{:?} rewrote an unchanged issue: {report}",
            ws.deployment
        );
        assert_eq!(before, ws.read(ws.issue_file()));
    });
}

/// `--updated-since` went into the JQL exactly as typed, and Cloud answers
/// `updated >= "2h"` or an ISO timestamp with an empty page rather than an
/// error — a fetch that read nothing and said it was fine (live run F-012).
#[test]
fn updated_since_is_read_as_a_time_and_written_the_way_jql_takes_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    for typed in ["2h", "2026-12-01T00:00:00Z", "2026-12-01"] {
        let fetched = ws.json(&["fetch", "--updated-since", typed]);
        let jql = fetched["jql"].as_str().unwrap();
        let literal = jql
            .split("updated >= \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default();
        assert!(
            chrono::NaiveDateTime::parse_from_str(literal, "%Y-%m-%d %H:%M").is_ok(),
            "{typed} went out as `{literal}`: {jql}"
        );
    }

    let err = ws.json_err(&["fetch", "--updated-since", "yesterday"], 2);
    assert!(err.to_string().contains("yesterday"), "{err}");
}

/// Jira reads a JQL date literal in the zone of the profile asking — and
/// renders timestamps in it. The watermark went out as a UTC literal, so at
/// UTC−8 it was read eight hours late, and an issue edited in those hours
/// never arrived (live run F-010, server half confirmed by its probe).
#[test]
fn an_incremental_fetch_west_of_utc_sees_what_changed_since_the_last() {
    let ws = Ws::new();
    let west = chrono::FixedOffset::west_opt(8 * 3600).unwrap();
    let rendered = |at: chrono::DateTime<chrono::Utc>| {
        at.with_timezone(&west)
            .format("%Y-%m-%dT%H:%M:%S%.3f%z")
            .to_string()
    };
    ws.write_fixture(
        "profile-zone.json",
        &serde_json::json!({"offset": "-08:00"}),
    );
    let path = ws.fixtures.join("issues.json");
    let mut issues: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for issue in issues.as_array_mut().unwrap() {
        let at = issue["fields"]["updated"]
            .as_str()
            .map(|t| chrono::DateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f%z").unwrap())
            .unwrap()
            .to_utc();
        issue["fields"]["updated"] = rendered(at).into();
    }
    std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();

    ws.init();
    ws.json(&["pull"]);
    let path = ws.fixtures.join("issues.json");
    let mut issues: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for issue in issues.as_array_mut().unwrap() {
        if issue["key"] == "PROJ-142" {
            issue["fields"]["summary"] = "Edited at UTC-8".into();
            issue["fields"]["updated"] = rendered(chrono::Utc::now()).into();
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();

    let fetched = ws.json(&["fetch"]);
    assert_eq!(fetched["incremental"], true, "{fetched}");
    assert_eq!(
        fetched["keys"],
        serde_json::json!(["PROJ-142"]),
        "{fetched}"
    );
}

/// A key named to `fetch` or `pull` went through the search, which is
/// eventually consistent — an issue created a moment ago was not in it yet —
/// and Cloud answers a key it does not have with an empty page: fetched 0,
/// exit 0, nothing said (live run F-024). Named issues are read by key.
#[test]
fn a_named_issue_is_read_by_key_and_a_missing_one_is_said() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    ws.write_fixture(
        "faults.json",
        &serde_json::json!({"POST /search": {"kind": "network", "message": "not indexed"}}),
    );
    let fetched = ws.json(&["fetch", "PROJ-142"]);
    assert_eq!(fetched["fetched"], 1, "{fetched}");
    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();

    let err = ws.json_err(&["fetch", "PROJ-99999"], 2);
    assert!(err["message"].to_string().contains("PROJ-99999"), "{err}");

    let fetched = ws.json(&["fetch", "PROJ-142", "PROJ-99999"]);
    assert_eq!(fetched["fetched"], 1, "{fetched}");
    assert!(
        fetched["warnings"].to_string().contains("PROJ-99999"),
        "the missing key is not mentioned: {fetched}"
    );
}

/// `--updated-since` reads the part of the project that changed after a time
/// of its own choosing. It never set the incremental `since`, so the deletion
/// sweep meant for a walk of the whole project ran after it and marked every
/// issue it did not read as gone from the server (live run F-011).
#[test]
fn a_fetch_updated_since_a_time_marks_nothing_deleted() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let fetched = ws.json(&["fetch", "--updated-since", "2099-01-01 00:00"]);
    assert_eq!(fetched["fetched"], 0, "{fetched}");
    assert_eq!(fetched["deleted"], 0, "{fetched}");

    let clean = ws.json(&["clean", "--dry-run"]);
    assert_eq!(clean["kept"], serde_json::json!([]), "{clean}");
    assert_eq!(clean["removed"], serde_json::json!([]), "{clean}");
}

/// `jired pull PROJ-1` used to fail while `jired push PROJ-1` worked.
#[test]
fn pull_and_fetch_take_issues_positionally() {
    let ws = Ws::new();
    ws.init();
    let report = ws.json(&["pull", "PROJ-142"]);
    assert_eq!(report["schema"], "jired/pull/1");
    assert!(ws.path().join(ISSUE_FILE).exists());
}

/// The issues named bound what the pull writes, not only what it fetches. An
/// issue an earlier fetch had left behind was written too: `pull TSK-793`
/// reported eighteen others as updated.
#[test]
fn pull_with_issues_named_writes_only_those() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let other = ws.read(ISSUE_FILE);
    for key in ["PROJ-142", "PROJ-143"] {
        ws.mutate_remote(key, |issue| {
            issue["fields"]["summary"] = "Renamed on the server".into();
        });
    }
    ws.json(&["fetch"]);

    let report = ws.json(&["pull", "PROJ-143"]);
    let updated: Vec<&str> = report["updated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["key"].as_str().unwrap())
        .collect();
    assert_eq!(updated, ["PROJ-143"], "{report}");
    assert_eq!(ws.read(ISSUE_FILE), other, "PROJ-142 was not asked for");

    let report = ws.json(&["pull"]);
    assert_eq!(report["updated"][0]["key"], "PROJ-142", "{report}");
}

/// A preview that writes nothing is the only safe way to inspect what a pull
/// would do to a working copy that has edits in it.
#[test]
fn pull_dry_run_writes_nothing() {
    let ws = Ws::new();
    ws.init();

    let report = ws.json(&["pull", "--dry-run"]);
    assert_eq!(report["dry_run"], true);
    assert_ne!(report["created"], json!([]));
    assert!(
        !ws.path().join(ISSUE_FILE).exists(),
        "a dry run must not write files"
    );

    ws.json(&["pull"]);
    assert!(ws.path().join(ISSUE_FILE).exists());
}
