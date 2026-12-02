//! Screens: which a project uses, their tabs and fields, and the calls that
//! change them.
//!
//! Laid out as [`crate::api::permissions`] is: parsers and planned calls here,
//! shared by the REST client and the fixture one. On a Data Center the
//! wiring — which screen an issue type gets for create, edit and view — comes
//! from the project settings page ([`crate::api::datacenter::web::project_screens`]);
//! on Cloud from the three reads parsed below.

use crate::api::datacenter::routes::{self, Route};
use crate::api::filter::{id_of, Call};
use crate::api::model::{NamedId, ScreenField, ScreenSchemeUse, ScreenTab};
use crate::api::Deployment;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// The entries of a page, or of a bare array.
pub fn values(v: &Value) -> Vec<Value> {
    v.as_array()
        .or_else(|| v.get("values").and_then(Value::as_array))
        .cloned()
        .unwrap_or_default()
}

/// Whether a paged answer says it was the last page.
pub fn is_last(v: &Value) -> bool {
    v.get("isLast").and_then(Value::as_bool).unwrap_or(true)
}

/// `screens/{id}/tabs`: the tabs in order, without their fields yet.
pub fn tabs_from_json(v: &Value) -> Vec<ScreenTab> {
    values(v)
        .iter()
        .filter_map(|t| {
            Some(ScreenTab {
                id: id_of(t.get("id")?)?,
                name: text(t.get("name")).unwrap_or_default(),
                fields: Vec::new(),
            })
        })
        .collect()
}

/// `…/tabs/{id}/fields` and `availableFields`: field ids and names, in order.
pub fn fields_from_json(v: &Value) -> Vec<ScreenField> {
    values(v)
        .iter()
        .filter_map(|f| {
            Some(ScreenField {
                id: id_of(f.get("id")?)?,
                name: text(f.get("name")),
            })
        })
        .collect()
}

/// Cloud's `issuetypescreenscheme/project`: the scheme the project uses.
pub fn cloud_scheme_from_json(v: &Value) -> Option<NamedId> {
    let s = values(v).into_iter().next()?;
    let s = s.get("issueTypeScreenScheme")?;
    Some(NamedId {
        id: id_of(s.get("id")?)?,
        name: text(s.get("name")).unwrap_or_default(),
    })
}

/// Cloud's `issuetypescreenscheme/mapping`: `(issue type id, screen scheme
/// id)`, the issue type `default` for the scheme every other type gets.
pub fn cloud_mappings_from_json(v: &Value) -> Vec<(String, String)> {
    values(v)
        .iter()
        .filter_map(|m| {
            Some((
                id_of(m.get("issueTypeId")?)?,
                id_of(m.get("screenSchemeId")?)?,
            ))
        })
        .collect()
}

/// Cloud's `screenscheme`: each one's name and the screen it gives create,
/// edit and view, an operation it does not name falling back to its default.
pub fn cloud_screen_schemes_from_json(v: &Value) -> BTreeMap<String, (String, [String; 3])> {
    values(v)
        .iter()
        .filter_map(|s| {
            let screens = s.get("screens")?;
            let default = screens.get("default").and_then(id_of)?;
            let op = |k: &str| {
                screens
                    .get(k)
                    .and_then(id_of)
                    .unwrap_or_else(|| default.clone())
            };
            Some((
                id_of(s.get("id")?)?,
                (
                    text(s.get("name")).unwrap_or_default(),
                    [op("create"), op("edit"), op("view")],
                ),
            ))
        })
        .collect()
}

/// Cloud's wiring, out of its three reads, the project's issue types by id
/// for their names. The scheme the `default` mapping names serves every type
/// no other mapping does.
pub fn cloud_wiring(
    mappings: &[(String, String)],
    schemes: &BTreeMap<String, (String, [String; 3])>,
    issue_types: &BTreeMap<String, String>,
) -> Vec<ScreenSchemeUse> {
    let mut order: Vec<String> = Vec::new();
    for (_, scheme) in mappings {
        if !order.contains(scheme) {
            order.push(scheme.clone());
        }
    }
    let mapped: Vec<&String> = mappings
        .iter()
        .filter(|(t, _)| t != "default")
        .map(|(t, _)| t)
        .collect();
    let name = |id: &String| issue_types.get(id).cloned().unwrap_or_else(|| id.clone());
    order
        .into_iter()
        .filter_map(|scheme| {
            let (scheme_name, [create, edit, view]) = schemes.get(&scheme)?.clone();
            let default = mappings.iter().any(|(t, s)| t == "default" && *s == scheme);
            let mut types: Vec<String> = mappings
                .iter()
                .filter(|(t, s)| *s == scheme && t != "default")
                .map(|(t, _)| name(t))
                .collect();
            if default {
                types.extend(
                    issue_types
                        .iter()
                        .filter(|(id, _)| !mapped.contains(id))
                        .map(|(_, n)| n.clone()),
                );
            }
            types.sort();
            types.dedup();
            Some(ScreenSchemeUse {
                id: scheme,
                name: scheme_name,
                default,
                issue_types: types,
                create,
                edit,
                view,
            })
        })
        .collect()
}

// ---- The calls that change a screen ---------------------------------------
//
// The same on both deployments. That `moveField` takes a bare field id in
// `after`, and that `moveTab` counts from 0, is Atlassian's reference rather
// than a recording; a push reads the screen back, which is what would catch
// either being wrong.

/// Where a field goes on its tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldPlace {
    First,
    After(String),
}

fn call(d: Deployment, route: &Route, args: &[(&str, &str)], body: Value) -> Call {
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), args, &[]),
        body,
    }
}

pub fn add_tab(d: Deployment, screen: &str, name: &str) -> Call {
    call(
        d,
        &routes::ADD_SCREEN_TAB,
        &[("screenId", screen)],
        json!({ "name": name }),
    )
}

pub fn rename_tab(d: Deployment, screen: &str, tab: &str, name: &str) -> Call {
    call(
        d,
        &routes::RENAME_SCREEN_TAB,
        &[("screenId", screen), ("tabId", tab)],
        json!({ "name": name }),
    )
}

pub fn delete_tab(d: Deployment, screen: &str, tab: &str) -> Call {
    call(
        d,
        &routes::DELETE_SCREEN_TAB,
        &[("screenId", screen), ("tabId", tab)],
        Value::Null,
    )
}

pub fn move_tab(d: Deployment, screen: &str, tab: &str, pos: usize) -> Call {
    let pos = pos.to_string();
    call(
        d,
        &routes::MOVE_SCREEN_TAB,
        &[("screenId", screen), ("tabId", tab), ("pos", &pos)],
        Value::Null,
    )
}

pub fn add_field(d: Deployment, screen: &str, tab: &str, field: &str) -> Call {
    call(
        d,
        &routes::ADD_SCREEN_FIELD,
        &[("screenId", screen), ("tabId", tab)],
        json!({ "fieldId": field }),
    )
}

pub fn remove_field(d: Deployment, screen: &str, tab: &str, field: &str) -> Call {
    call(
        d,
        &routes::REMOVE_SCREEN_FIELD,
        &[("screenId", screen), ("tabId", tab), ("id", field)],
        Value::Null,
    )
}

pub fn move_field(d: Deployment, screen: &str, tab: &str, field: &str, place: &FieldPlace) -> Call {
    let body = match place {
        FieldPlace::First => json!({ "position": "First" }),
        FieldPlace::After(other) => json!({ "after": other }),
    };
    call(
        d,
        &routes::MOVE_SCREEN_FIELD,
        &[("screenId", screen), ("tabId", tab), ("id", field)],
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tabs_and_fields_parse_with_ids_of_either_kind() {
        let tabs = tabs_from_json(
            &json!([{"id": 10200, "name": "Field Tab"}, {"id": "10201", "name": "Details"}]),
        );
        assert_eq!(
            tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["10200", "10201"]
        );
        let fields = fields_from_json(&json!([
            {"id": "summary", "name": "Summary", "type": "System field", "showWhenEmpty": false},
            {"id": "customfield_10100", "name": "Story Points"}
        ]));
        assert_eq!(fields[1].id, "customfield_10100");
        assert_eq!(fields[0].name.as_deref(), Some("Summary"));
    }

    #[test]
    fn cloud_wiring_gives_the_default_scheme_every_unmapped_type() {
        let scheme = cloud_scheme_from_json(&json!({"values": [
            {"issueTypeScreenScheme": {"id": "10300", "name": "PROJ: Issue Type Screen Scheme"},
             "projectIds": ["10000"]}]}))
        .unwrap();
        assert_eq!(scheme.id, "10300");
        let mappings = cloud_mappings_from_json(&json!({"values": [
            {"issueTypeScreenSchemeId": "10300", "issueTypeId": "default", "screenSchemeId": "10200"},
            {"issueTypeScreenSchemeId": "10300", "issueTypeId": "10004", "screenSchemeId": "10201"}]}));
        let schemes = cloud_screen_schemes_from_json(&json!({"values": [
            {"id": 10200, "name": "Default", "screens": {"default": 10100}},
            {"id": 10201, "name": "Bug", "screens": {"default": 10100, "create": 10101}}]}));
        let types: BTreeMap<String, String> =
            [("10001", "Story"), ("10002", "Task"), ("10004", "Bug")]
                .into_iter()
                .map(|(i, n)| (i.to_string(), n.to_string()))
                .collect();
        let uses = cloud_wiring(&mappings, &schemes, &types);
        assert_eq!(uses.len(), 2);
        assert!(uses[0].default);
        assert_eq!(uses[0].issue_types, ["Story", "Task"]);
        assert_eq!(
            (uses[0].create.as_str(), uses[0].view.as_str()),
            ("10100", "10100")
        );
        assert!(!uses[1].default);
        assert_eq!(uses[1].issue_types, ["Bug"]);
        assert_eq!(
            (uses[1].create.as_str(), uses[1].edit.as_str()),
            ("10101", "10100")
        );
    }

    #[test]
    fn every_call_is_spelled_as_the_server_declares_it() {
        let d = Deployment::DataCenter;
        let c = add_tab(d, "10100", "Review");
        assert_eq!(
            (c.method, c.path.as_str()),
            ("POST", "/rest/api/2/screens/10100/tabs")
        );
        assert_eq!(c.body, json!({"name": "Review"}));
        let c = rename_tab(d, "10100", "10200", "Main");
        assert_eq!(
            (c.method, c.path.as_str()),
            ("PUT", "/rest/api/2/screens/10100/tabs/10200")
        );
        let c = delete_tab(d, "10100", "10201");
        assert_eq!((c.method, c.body.clone()), ("DELETE", Value::Null));
        let c = move_tab(d, "10100", "10201", 0);
        assert_eq!(c.path, "/rest/api/2/screens/10100/tabs/10201/move/0");
        let c = add_field(Deployment::Cloud, "10100", "10200", "labels");
        assert_eq!(c.path, "/rest/api/3/screens/10100/tabs/10200/fields");
        assert_eq!(c.body, json!({"fieldId": "labels"}));
        let c = remove_field(d, "10100", "10200", "customfield_10100");
        assert_eq!(
            (c.method, c.path.as_str()),
            (
                "DELETE",
                "/rest/api/2/screens/10100/tabs/10200/fields/customfield_10100"
            )
        );
        let c = move_field(
            d,
            "10100",
            "10200",
            "labels",
            &FieldPlace::After("summary".into()),
        );
        assert_eq!(
            c.path,
            "/rest/api/2/screens/10100/tabs/10200/fields/labels/move"
        );
        assert_eq!(c.body, json!({"after": "summary"}));
        assert_eq!(
            move_field(d, "1", "2", "x", &FieldPlace::First).body,
            json!({"position": "First"})
        );
    }
}
