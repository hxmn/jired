use crate::workspace::Ws;
use serde_json::Value;

/// The field report's chart — issues per sprint and type — took 75 searches
/// and a `jq` loop. One command answers it, from the working copy offline or
/// from the server with `--jql`, and the two agree.
#[test]
fn report_issues_counts_a_matrix_from_the_files_or_the_server() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let local = ws.json(&["report", "issues", "--by", "sprint,type"]);
    assert_eq!(local["schema"], "jired/report-issues/1");
    assert_eq!(local["source"], "workspace");
    assert_eq!(local["by"], serde_json::json!(["sprint", "type"]));
    assert_eq!(local["total"], 3);
    assert_eq!(
        local["columns"],
        serde_json::json!(["Story", "Sub-task", "Task"])
    );
    let rows = local["rows"].as_array().unwrap();
    assert_eq!(rows[0]["value"], "Sprint 42", "{local}");
    assert_eq!(rows[0]["counts"]["Story"], 1);
    assert_eq!(rows[0]["total"], 1);
    assert_eq!(rows[1]["value"], "(none)", "{local}");
    assert_eq!(rows[1]["total"], 2);
    assert_eq!(local["totals"]["Task"], 1);

    let remote = ws.json(&[
        "report",
        "issues",
        "--by",
        "sprint,type",
        "--jql",
        "project = PROJ",
    ]);
    assert_eq!(remote["source"], "server");
    assert_eq!(remote["jql"], "project = PROJ");
    assert_eq!(remote["rows"], local["rows"], "{remote}");

    let md = ws
        .cmd(&["report", "issues", "--by", "sprint,type", "--format", "md"])
        .output()
        .unwrap();
    let md = String::from_utf8(md.stdout).unwrap();
    assert!(
        md.starts_with("| sprint | Story | Sub-task | Task | total |\n| --- | ---: |"),
        "{md}"
    );
    assert!(md.contains("| Sprint 42 | 1 | 0 | 0 | 1 |"), "{md}");
    assert!(md.trim_end().ends_with("| total | 1 | 1 | 1 | 3 |"), "{md}");

    let one = ws.json(&["report", "issues", "--by", "label"]);
    let values: Vec<&str> = one["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["auth", "backend", "ops", "(none)"], "{one}");

    let err = ws.json_err(&["report", "issues", "--by", "sprint,type,label"], 2);
    assert!(err["message"].as_str().unwrap().contains("--by"), "{err}");
}

/// The report is read off the working copy, so it counts everybody's time —
/// not only the account's — and breaks each person down by issue.
///
/// The window is asked for explicitly: the fixture bookings carry fixed dates,
/// and a default seven days would stop reaching them the week after next.
#[test]
fn report_time_totals_what_everyone_booked() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["report", "time", "--days", "3650"]);
    assert_eq!(report["days"], 3650);
    assert_eq!(report["project"], "PROJ");
    assert_eq!(report["seconds"], 9000 + 3600);
    assert_eq!(report["entries"], 2);
    assert_eq!(report["skipped"], 0);

    let people = report["people"].as_array().unwrap();
    assert_eq!(people.len(), 2, "{report}");
    assert_eq!(people[0]["name"], "Jane D");
    assert_eq!(people[0]["seconds"], 9000);
    assert_eq!(people[1]["name"], "Ilya A");
    assert_eq!(people[1]["seconds"], 3600);

    assert_eq!(people[0]["issues"][0]["key"], "PROJ-142");
    assert_eq!(people[0]["issues"][0]["summary"], "Fix login flow");
    assert_eq!(people[0]["issues"][0]["seconds"], 9000);

    let dates = report["dates"].as_array().unwrap();
    assert_eq!(dates.len(), 3650);
    let column = |day: &str| {
        dates
            .iter()
            .position(|d| d == day)
            .unwrap_or_else(|| panic!("{day} is not a column"))
    };
    let by_day = |who: &Value| {
        who["by_day"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(by_day(&people[0])[column("2026-08-15")], 9000);
    assert_eq!(by_day(&people[1])[column("2026-08-16")], 3600);
    assert_eq!(by_day(&people[0]), by_day(&people[0]["issues"][0]));
    assert_eq!(by_day(&report).iter().sum::<u64>(), 9000 + 3600);
}

/// Time staged locally has no author yet — the author is whoever pushes it — so
/// it counts towards the account, flagged as not yet on the server.
#[test]
fn report_time_counts_staged_bookings_and_says_they_are_staged() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["logwork", "PROJ-142", "45m", "-m", "triage"]);

    let report = ws.json(&["report", "time", "--days", "3650"]);
    assert_eq!(report["staged_seconds"], 2700);
    let mine = report["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Ilya A")
        .unwrap_or_else(|| panic!("no row for the account: {report}"));
    assert_eq!(mine["seconds"], 3600 + 2700);
    assert_eq!(mine["staged_seconds"], 2700);
}

/// `--days` is the whole question the report answers, so it has to bite: an
/// entry booked now lands in a one-day window, and the older ones do not.
#[test]
fn report_time_counts_only_the_days_asked_for() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let seconds = |doc: &Value| doc["seconds"].as_u64().unwrap();
    let before = seconds(&ws.json(&["report", "time", "--days", "1"]));
    ws.json(&["logwork", "PROJ-142", "45m"]);
    let after = ws.json(&["report", "time", "--days", "1"]);

    assert_eq!(seconds(&after) - before, 2700, "{after}");
    assert_eq!(after["days"], 1);

    let out = ws.cmd(&["report", "time", "--days", "0"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--days"), "{stderr}");
}

/// Without a terminal the report is a table on stdout, and `--show-issues` is
/// what puts the second level into it.
#[test]
fn report_time_prints_a_table_when_there_is_no_terminal() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["report", "time", "--days", "3650"])
        .output()
        .unwrap();
    let flat = String::from_utf8_lossy(&out.stdout);
    assert!(flat.contains("Jane D"), "{flat}");
    assert!(flat.contains("2h 30m"), "{flat}");
    assert!(!flat.contains("Fix login flow"), "{flat}");

    let out = ws
        .cmd(&["report", "time", "--days", "3650", "--show-issues"])
        .output()
        .unwrap();
    let deep = String::from_utf8_lossy(&out.stdout);
    assert!(deep.contains("PROJ-142"), "{deep}");
    assert!(deep.contains("Fix login flow"), "{deep}");
}

/// The field report's worklog table, in one command: a fixed Monday-to-Friday
/// style window by its dates, sub-task time folded into the parent, a column
/// per person, as Markdown with a total row — what took `--days`, jq and sixty
/// lines of Python. And a person renamed in Jira is one column, not two: the
/// file pulled before the rename says `Jane D`, the one after says `Jane Doe`,
/// and the snapshots say both are `5b1af9jane`.
#[test]
fn report_time_draws_the_parent_level_table_for_a_window_of_dates() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.mutate_remote("PROJ-150", |issue| {
        issue["fields"]["worklog"] = serde_json::json!({
            "startAt": 0, "maxResults": 20, "total": 1,
            "worklogs": [{
                "id": "10600",
                "author": {"accountId": "5b1af9jane", "displayName": "Jane Doe"},
                "started": "2026-08-18T09:00:00.000+0000",
                "timeSpent": "1h", "timeSpentSeconds": 3600,
            }],
        });
    });
    ws.json(&["pull"]);
    ws.json(&[
        "logwork",
        "PROJ-143",
        "45m",
        "--started",
        "2026-08-17T09:00:00Z",
    ]);

    let args = [
        "report",
        "time",
        "--since",
        "2026-08-15",
        "--until",
        "2026-08-19",
        "--rollup",
        "parent",
        "--columns",
        "people",
        "--format",
        "md",
    ];
    let out = ws.cmd(&args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        "| Issue | Jane Doe | Ilya A | Total |\n\
         |---|---:|---:|---:|\n\
         | PROJ-142 Fix login flow | 2h 30m | 1h 45m | 4h 15m |\n\
         | PROJ-150 Rotate IdP certificate | 1h |  | 1h |\n\
         | Total | 3h 30m | 1h 45m | 5h 15m |"
    );

    let report = ws.json(&args);
    assert_eq!(report["days"], 5);
    assert_eq!(report["dates"][0], "2026-08-15");
    assert_eq!(report["dates"][4], "2026-08-19");
    assert_eq!(report["rollup"], "parent");
    let jane = &report["people"][0];
    assert_eq!(jane["account_id"], "5b1af9jane", "{report}");
    assert_eq!(jane["name"], "Jane Doe");
    assert_eq!(jane["also_known_as"], serde_json::json!(["Jane D"]));
    assert_eq!(report["people"][1]["account_id"], "5b10a2ilya", "{report}");
    let top = &report["issues"][0];
    assert_eq!(top["key"], "PROJ-142");
    assert_eq!(top["type"], "Story");
    assert_eq!(top["rolled_up"], serde_json::json!(["PROJ-143"]));

    let flat = ws.json(&[
        "report",
        "time",
        "--since",
        "2026-08-15",
        "--until",
        "2026-08-19",
    ]);
    let sub = flat["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "PROJ-143")
        .unwrap_or_else(|| panic!("{flat}"));
    assert_eq!(sub["parent"], "PROJ-142");

    let err = ws.json_err(
        &[
            "report",
            "time",
            "--since",
            "2026-08-19",
            "--until",
            "2026-08-15",
        ],
        2,
    );
    assert!(
        err["message"].as_str().unwrap().contains("2026-08-15"),
        "{err}"
    );
}
