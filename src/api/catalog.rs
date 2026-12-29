//! What an instance defines for its built-in fields: issue types, statuses,
//! priorities, resolutions.
//!
//! Laid out as [`crate::api::roles`] is: the parsers live here, shared by the
//! REST client and the fixture one, so a recording is read by the very code
//! that reads a server. Each takes the items whatever wrapped them — Data
//! Center answers most of these with a bare array, Cloud with a page whose
//! `values` hold them — and [`items`] is what unwraps either.

use crate::api::filter::id_of;
use crate::api::model::{IssueType, Priority, Resolution, Status, StatusListing};
use serde_json::Value;
use std::collections::BTreeMap;

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// The items of an answer: the array itself, or a page's `values`.
pub fn items(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        _ => v
            .get("values")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    }
}

/// `GET issuetype`, Cloud's `issuetype/project`, and Data Center's
/// `createmeta/{project}/issuetypes`, sorted by name.
pub fn issue_types_from(items: &[Value]) -> Vec<IssueType> {
    let mut types: Vec<IssueType> = items
        .iter()
        .filter_map(|t| {
            Some(IssueType {
                id: id_of(t.get("id")?)?,
                name: text(t.get("name"))?,
                subtask: t.get("subtask").and_then(Value::as_bool).unwrap_or(false),
                hierarchy_level: t.get("hierarchyLevel").and_then(Value::as_i64),
                scope_project: t.pointer("/scope/project/id").and_then(id_of).filter(|_| {
                    t.pointer("/scope/type").and_then(Value::as_str) == Some("PROJECT")
                }),
                description: text(t.get("description")),
            })
        })
        .collect();
    types.sort_by_key(|t| t.name.to_lowercase());
    types
}

/// A status's category as `list --category` spells it.
///
/// `GET status` nests the category with its `key` — `new`, `indeterminate`,
/// `done` — and Cloud's `statuses/search` names it flat in capitals. The two
/// are one set of three buckets, and the key is what the rest of jired reads.
fn category(v: &Value) -> Option<String> {
    match v.get("statusCategory")? {
        Value::Object(c) => text(c.get("key")),
        Value::String(s) => Some(
            match s.as_str() {
                "TODO" => "new",
                "IN_PROGRESS" => "indeterminate",
                "DONE" => "done",
                other => return Some(other.to_lowercase()),
            }
            .to_string(),
        ),
        _ => None,
    }
}

fn status_of(v: &Value) -> Option<Status> {
    Some(Status {
        id: id_of(v.get("id")?)?,
        name: text(v.get("name"))?,
        category: category(v),
    })
}

/// `GET status`, or Cloud's `statuses/search`, sorted by name.
pub fn statuses_from(items: &[Value]) -> Vec<Status> {
    let mut statuses: Vec<Status> = items.iter().filter_map(status_of).collect();
    statuses.sort_by_key(|s| s.name.to_lowercase());
    statuses
}

/// `GET project/{key}/statuses`: each issue type with its workflow's statuses.
///
/// The statuses come once each however many workflows share them, so the
/// listing reads the same as the instance-wide one; which type uses which is
/// the map beside it.
pub fn project_statuses_from(v: &Value) -> StatusListing {
    let mut by_type: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen: Vec<Status> = Vec::new();
    for t in v.as_array().into_iter().flatten() {
        let Some(name) = text(t.get("name")) else {
            continue;
        };
        let mut ids = Vec::new();
        for s in t
            .get("statuses")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(status_of)
        {
            ids.push(s.id.clone());
            if !seen.iter().any(|x| x.id == s.id) {
                seen.push(s);
            }
        }
        by_type.insert(name, ids);
    }
    seen.sort_by_key(|s| s.name.to_lowercase());
    StatusListing {
        statuses: seen,
        by_issue_type: Some(by_type),
    }
}

/// `GET priority`, or Cloud's `priority/search`, in the order given.
pub fn priorities_from(items: &[Value]) -> Vec<Priority> {
    items
        .iter()
        .filter_map(|p| {
            Some(Priority {
                id: id_of(p.get("id")?)?,
                name: text(p.get("name"))?,
                description: text(p.get("description")),
            })
        })
        .collect()
}

/// `GET resolution`, or Cloud's `resolution/search`, in the order given.
pub fn resolutions_from(items: &[Value]) -> Vec<Resolution> {
    items
        .iter()
        .filter_map(|r| {
            Some(Resolution {
                id: id_of(r.get("id")?)?,
                name: text(r.get("name"))?,
                description: text(r.get("description")),
                default: r.get("isDefault").and_then(Value::as_bool),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_and_a_bare_array_hold_the_same_items() {
        let one = json!([{"id": "1"}]);
        assert_eq!(items(&one), items(&json!({"values": [{"id": "1"}]})));
        assert_eq!(items(&json!({"total": 0})), [] as [serde_json::Value; 0]);
    }

    /// A team-managed type is scoped to its project; one with a `GLOBAL`
    /// scope, or none, belongs to every project that has it in its scheme.
    #[test]
    fn issue_types_read_cloud_hierarchy_and_scope() {
        let types = issue_types_from(&items(&json!([
            {"id": 10001, "name": "Task", "subtask": false, "hierarchyLevel": 0},
            {"id": "10002", "name": "sub-task", "subtask": true, "hierarchyLevel": -1,
             "scope": {"type": "PROJECT", "project": {"id": "10000"}}},
            {"id": "10003", "name": "Epic", "description": "",
             "scope": {"type": "GLOBAL"}},
            {"name": "no id"},
        ])));
        let names: Vec<&str> = types.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Epic", "sub-task", "Task"]);
        assert_eq!(types[0].description, None);
        assert_eq!(types[0].scope_project, None);
        assert_eq!(types[1].scope_project.as_deref(), Some("10000"));
        assert!(types[1].subtask);
        assert_eq!(types[2].id, "10001");
        assert_eq!(types[2].hierarchy_level, Some(0));
    }

    #[test]
    fn both_spellings_of_a_category_read_as_its_key() {
        let statuses = statuses_from(&[
            json!({"id": "1", "name": "Open", "statusCategory": {"key": "new"}}),
            json!({"id": "3", "name": "In Progress", "statusCategory": "IN_PROGRESS"}),
            json!({"id": "4", "name": "Closed", "statusCategory": "DONE"}),
            json!({"id": "5", "name": "Backlog", "statusCategory": "TODO"}),
            json!({"id": "6", "name": "Odd", "statusCategory": "UNDEFINED"}),
        ]);
        let got: Vec<(&str, Option<&str>)> = statuses
            .iter()
            .map(|s| (s.name.as_str(), s.category.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("Backlog", Some("new")),
                ("Closed", Some("done")),
                ("In Progress", Some("indeterminate")),
                ("Odd", Some("undefined")),
                ("Open", Some("new")),
            ]
        );
    }

    #[test]
    fn a_projects_statuses_are_listed_once_and_mapped_per_type() {
        let open = json!({"id": "1", "name": "Open", "statusCategory": {"key": "new"}});
        let done = json!({"id": "6", "name": "Done", "statusCategory": {"key": "done"}});
        let listing = project_statuses_from(&json!([
            {"id": "1", "name": "Bug", "statuses": [open, done]},
            {"id": "3", "name": "Task", "statuses": [open]},
        ]));
        let names: Vec<&str> = listing.statuses.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Done", "Open"]);
        let map = listing.by_issue_type.unwrap();
        assert_eq!(map["Bug"], ["1", "6"]);
        assert_eq!(map["Task"], ["1"]);
    }

    /// Priorities are a ranking, and resolutions an order an administrator
    /// chose: neither is sorted.
    #[test]
    fn priorities_and_resolutions_keep_the_servers_order() {
        let p = priorities_from(&[
            json!({"id": "1", "name": "Highest"}),
            json!({"id": "5", "name": "Lowest", "description": "Trivial"}),
        ]);
        assert_eq!(p[0].name, "Highest");
        assert_eq!(p[1].description.as_deref(), Some("Trivial"));
        let r = resolutions_from(&[
            json!({"id": "10000", "name": "Won't Do", "isDefault": false}),
            json!({"id": "1", "name": "Done", "isDefault": true}),
        ]);
        assert_eq!(r[0].name, "Won't Do");
        assert_eq!(r[1].default, Some(true));
        assert_eq!(
            resolutions_from(&[json!({"id": 2, "name": "Fixed"})])[0].default,
            None
        );
    }
}
