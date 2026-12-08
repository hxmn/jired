//! Permission schemes: reading one, and the calls that change its grants.
//!
//! Laid out as [`crate::api::filter`] is: the payload parsers and the planned
//! calls live here, shared by the REST client and the fixture one, so a dry
//! run prints the very request a push then sends.
//!
//! The parsers are tolerant on purpose. Ids arrive as numbers on one version
//! and strings on another, and the expanded halves of a holder — the role's
//! name, the user's display name — are there only when `expand` was honoured.
//! A holder that comes back bare still has its `parameter`, and is spelled by
//! that.

use crate::api::datacenter::routes;
use crate::api::filter::{id_of, Call};
use crate::api::model::{
    GrantInput, GroupRef, HolderUser, PermissionDef, PermissionGrant, PermissionHolder,
    PermissionScheme, ProjectRole, SchemeSummary,
};
use crate::api::Deployment;
use serde_json::{Map, Value};

/// What a scheme is read with: the grants' holders expanded, so a role comes
/// with its name and a user with theirs.
pub const EXPAND: &str = "all";

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(|v| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
    .filter(|s| !s.trim().is_empty())
}

/// The scheme a project is assigned, out of `…/permissionscheme?expand=all`.
pub fn scheme_from_json(v: &Value) -> Option<PermissionScheme> {
    let grants = v
        .get("permissions")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(grant_from_json).collect())
        .unwrap_or_default();
    Some(PermissionScheme {
        id: id_of(v.get("id")?)?,
        name: text(v.get("name")).unwrap_or_default(),
        description: text(v.get("description")),
        grants,
        raw: v.clone(),
    })
}

/// The account's global permissions, out of `mypermissions`: each permission
/// keyed by name with a `havePermission`.
pub fn global_permissions_from_json(v: &Value) -> crate::api::model::GlobalPermissions {
    let has = |key: &str| {
        v.pointer(&format!("/permissions/{key}/havePermission"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    crate::api::model::GlobalPermissions {
        administer: has("ADMINISTER"),
        system_admin: has("SYSTEM_ADMIN"),
    }
}

/// Whether a project-scoped `mypermissions` lets the account send an edit
/// with `notifyUsers=false`: Jira's rule is *Administer Jira* or *Administer
/// Projects* in the issue's project.
pub fn may_edit_quietly(v: &Value) -> bool {
    ["ADMINISTER", "ADMINISTER_PROJECTS"].iter().any(|key| {
        v.pointer(&format!("/permissions/{key}/havePermission"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    })
}

/// Every scheme of `GET permissionscheme`, which both deployments wrap in a
/// `permissionSchemes` member; sorted by name, ignoring case, then id.
pub fn scheme_list_from_json(v: &Value) -> Vec<SchemeSummary> {
    let mut list: Vec<SchemeSummary> = v
        .get("permissionSchemes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some(SchemeSummary {
                        id: id_of(s.get("id")?)?,
                        name: text(s.get("name")).unwrap_or_default(),
                        description: text(s.get("description")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

fn grant_from_json(v: &Value) -> Option<PermissionGrant> {
    let holder = v.get("holder")?;
    let kind = holder.get("type")?.as_str()?.to_string();
    let parameter = text(holder.get("parameter")).or_else(|| text(holder.get("value")));
    let name = match kind.as_str() {
        "projectRole" => text(holder.pointer("/projectRole/name")),
        "group" => text(holder.pointer("/group/name")),
        "user" => {
            text(holder.pointer("/user/name")).or_else(|| text(holder.pointer("/user/accountId")))
        }
        _ => None,
    };
    let label = match kind.as_str() {
        "user" => text(holder.pointer("/user/displayName")),
        "userCustomField" | "groupCustomField" => text(holder.pointer("/field/name")),
        _ => None,
    };
    Some(PermissionGrant {
        id: v.get("id").and_then(id_of).unwrap_or_default(),
        permission: v.get("permission")?.as_str()?.to_string(),
        holder: PermissionHolder {
            kind,
            parameter,
            name,
            label,
        },
    })
}

/// Every permission the instance defines, sorted by key, out of `permissions`.
///
/// A permission whose `type` is absent counts as a project one: an older
/// server that does not say is more likely listing what a scheme can grant
/// than not, and wrongly hiding one would make its grants unwritable.
pub fn catalog_from_json(v: &Value) -> Vec<PermissionDef> {
    let Some(map) = v.get("permissions").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out: Vec<PermissionDef> = map
        .iter()
        .map(|(key, def)| PermissionDef {
            key: text(def.get("key")).unwrap_or_else(|| key.clone()),
            name: text(def.get("name")).unwrap_or_else(|| key.clone()),
            description: text(def.get("description")),
            project: def
                .get("type")
                .and_then(Value::as_str)
                .is_none_or(|t| t.eq_ignore_ascii_case("PROJECT")),
        })
        .collect();
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// A project's roles, out of `project/{key}/role`: an object of role name to
/// the role's URL, whose last segment is its id.
pub fn roles_from_json(v: &Value) -> Vec<ProjectRole> {
    let Some(map) = v.as_object() else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(name, url)| {
            let id = url.as_str()?.trim_end_matches('/').rsplit('/').next()?;
            (!id.is_empty()).then(|| ProjectRole {
                id: id.to_string(),
                name: name.clone(),
                description: None,
            })
        })
        .collect()
}

/// The groups a picker search found.
pub fn groups_from_json(v: &Value) -> Vec<GroupRef> {
    v.get("groups")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|g| {
                    Some(GroupRef {
                        name: text(g.get("name"))?,
                        id: text(g.get("groupId")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// One user, from either deployment's `user` lookup.
pub fn user_from_json(v: &Value) -> Option<HolderUser> {
    Some(HolderUser {
        id: text(v.get("name")).or_else(|| text(v.get("accountId")))?,
        key: text(v.get("key")),
        display_name: text(v.get("displayName")),
    })
}

/// Granting one permission to one holder.
pub fn add_grant(d: Deployment, scheme_id: &str, grant: &GrantInput) -> Call {
    let mut holder = Map::new();
    holder.insert("type".into(), Value::from(grant.kind.as_str()));
    if let Some(p) = &grant.parameter {
        holder.insert("parameter".into(), Value::from(p.as_str()));
    }
    if let Some(v) = &grant.value {
        holder.insert("value".into(), Value::from(v.as_str()));
    }
    let route = &routes::CREATE_PERMISSION_GRANT;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("schemeId", scheme_id)], &[]),
        body: serde_json::json!({ "holder": holder, "permission": grant.permission }),
    }
}

/// Revoking one grant, by its own id.
pub fn delete_grant(d: Deployment, scheme_id: &str, grant_id: &str) -> Call {
    let route = &routes::DELETE_PERMISSION_GRANT;
    Call {
        method: route.method,
        path: route.url(
            d.api_prefix(),
            &[("schemeId", scheme_id), ("permissionId", grant_id)],
            &[],
        ),
        body: Value::Null,
    }
}

// ---- The calls that make, change and assign a scheme ------------------------
//
// That a `POST` with `permissions` creates the scheme with those grants, and
// that a `PUT` without them leaves the grants alone, is Atlassian's reference
// rather than a recording. The commands read the scheme back after either,
// which is what would catch it being wrong.

/// The members a create accepts of a grant's holder; the rest of what a read
/// shows — the role's name, the group, the user — is the server's decoration.
const HOLDER_MEMBERS: &[&str] = &["type", "parameter", "value"];

/// A new scheme; `grants` are the raw `permissions` entries of the scheme it
/// copies, each sent with its holder stripped to what a create takes and
/// without the grant's own id. Sorted, so the same copy is the same body.
pub fn create_scheme(
    d: Deployment,
    name: &str,
    description: Option<&str>,
    grants: &[Value],
) -> Call {
    let mut body = Map::new();
    body.insert("name".into(), Value::from(name));
    if let Some(text) = description {
        body.insert("description".into(), Value::from(text));
    }
    if !grants.is_empty() {
        let mut copied: Vec<Value> = grants
            .iter()
            .map(|g| {
                let holder: Map<String, Value> = g
                    .get("holder")
                    .and_then(Value::as_object)
                    .map(|h| {
                        h.iter()
                            .filter(|(k, _)| HOLDER_MEMBERS.contains(&k.as_str()))
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                serde_json::json!({ "holder": holder, "permission": g.get("permission") })
            })
            .collect();
        let key = |g: &Value| {
            let field = |p: &str| {
                g.pointer(p)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            (
                field("/permission"),
                field("/holder/type"),
                field("/holder/parameter"),
            )
        };
        copied.sort_by_key(key);
        body.insert("permissions".into(), Value::Array(copied));
    }
    let route = &routes::CREATE_PERMISSION_SCHEME;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[], &[]),
        body: Value::Object(body),
    }
}

/// Name and description, and nothing else: a `permissions` member here would
/// replace every grant the scheme has. Both are always sent — the server wants
/// the name — and a description is cleared by sending it empty.
pub fn update_scheme(d: Deployment, id: &str, name: &str, description: Option<&str>) -> Call {
    let route = &routes::UPDATE_PERMISSION_SCHEME;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("schemeId", id)], &[]),
        body: serde_json::json!({ "name": name, "description": description.unwrap_or("") }),
    }
}

pub fn delete_scheme(d: Deployment, id: &str) -> Call {
    let route = &routes::DELETE_PERMISSION_SCHEME;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("schemeId", id)], &[]),
        body: Value::Null,
    }
}

/// The scheme's id goes out as a number: Cloud's schema says `int64`, and an
/// id that is not one did not come from a server.
pub fn assign_scheme(d: Deployment, project: &str, id: &str) -> Call {
    let number: u64 = id
        .parse()
        .expect("scheme ids come from the server and are numbers");
    let route = &routes::ASSIGN_PERMISSION_SCHEME;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("projectKeyOrId", project)], &[]),
        body: serde_json::json!({ "id": number }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data_center_scheme() -> Value {
        json!({
            "id": 10000,
            "name": "Default software scheme",
            "description": "The scheme new software projects are given.",
            "permissions": [
                {"id": 10004, "permission": "ADMINISTER_PROJECTS",
                 "holder": {"type": "projectRole", "parameter": "10002",
                            "projectRole": {"id": 10002, "name": "Administrators"}}},
                {"id": 10005, "permission": "ASSIGNABLE_USER",
                 "holder": {"type": "user", "parameter": "JIRAUSER10101",
                            "user": {"name": "jane", "key": "JIRAUSER10101", "displayName": "Jane D"}}},
                {"id": 10006, "permission": "EDIT_ISSUES",
                 "holder": {"type": "group", "parameter": "dc-ops", "group": {"name": "dc-ops"}}},
                {"id": 10007, "permission": "EDIT_ISSUES", "holder": {"type": "reporter"}},
                {"id": 10008, "permission": "BROWSE_PROJECTS",
                 "holder": {"type": "applicationRole", "parameter": "jira-software"}}
            ]
        })
    }

    #[test]
    fn a_data_center_scheme_is_spelled_by_names() {
        let s = scheme_from_json(&data_center_scheme()).unwrap();
        assert_eq!(s.id, "10000");
        assert_eq!(s.name, "Default software scheme");
        let spelled: Vec<(String, String)> = s
            .grants
            .iter()
            .map(|g| (g.permission.clone(), g.holder.spelling()))
            .collect();
        assert_eq!(
            spelled,
            [
                ("ADMINISTER_PROJECTS", "projectRole:Administrators"),
                ("ASSIGNABLE_USER", "user:jane"),
                ("EDIT_ISSUES", "group:dc-ops"),
                ("EDIT_ISSUES", "reporter"),
                ("BROWSE_PROJECTS", "applicationRole:jira-software"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        assert_eq!(s.grants[1].holder.label.as_deref(), Some("Jane D"));
        assert_eq!(
            s.grants[1].holder.parameter.as_deref(),
            Some("JIRAUSER10101")
        );
        assert_eq!(s.grants[0].id, "10004");
    }

    #[test]
    fn a_cloud_scheme_names_a_user_by_account_id() {
        let s = scheme_from_json(&json!({
            "id": "10000", "name": "Default",
            "permissions": [
                {"id": "1", "permission": "ASSIGNABLE_USER",
                 "holder": {"type": "user", "parameter": "5b10a2ilya", "value": "5b10a2ilya",
                            "user": {"accountId": "5b10a2ilya", "displayName": "Ilya A"}}},
                {"id": "2", "permission": "EDIT_ISSUES",
                 "holder": {"type": "group", "parameter": "dc-ops", "value": "g-1"}}
            ]
        }))
        .unwrap();
        assert_eq!(s.grants[0].holder.spelling(), "user:5b10a2ilya");
        assert_eq!(s.grants[0].holder.label.as_deref(), Some("Ilya A"));
        // Not expanded: the parameter is what there is to go by.
        assert_eq!(s.grants[1].holder.spelling(), "group:dc-ops");
    }

    #[test]
    fn an_unexpanded_holder_falls_back_to_its_parameter() {
        let s = scheme_from_json(&json!({
            "id": 1, "name": "S",
            "permissions": [
                {"id": 3, "permission": "BROWSE_PROJECTS",
                 "holder": {"type": "projectRole", "parameter": "10001"}},
                {"id": 4, "permission": "BROWSE_PROJECTS", "holder": {"type": "anyone"}},
                {"id": 5, "permission": "BROWSE_PROJECTS"}
            ]
        }))
        .unwrap();
        let spelled: Vec<String> = s.grants.iter().map(|g| g.holder.spelling()).collect();
        assert_eq!(spelled, ["projectRole:10001", "anyone"]);
    }

    #[test]
    fn the_catalog_tells_project_permissions_from_global_ones() {
        let defs = catalog_from_json(&json!({"permissions": {
            "BROWSE_PROJECTS": {"key": "BROWSE_PROJECTS", "name": "Browse Projects", "type": "PROJECT"},
            "ADMINISTER": {"key": "ADMINISTER", "name": "Jira Administrators", "type": "GLOBAL"},
            "OLD": {"name": "Old"}
        }}));
        let keys: Vec<(&str, bool)> = defs.iter().map(|d| (d.key.as_str(), d.project)).collect();
        assert_eq!(
            keys,
            [
                ("ADMINISTER", false),
                ("BROWSE_PROJECTS", true),
                ("OLD", true)
            ]
        );
    }

    #[test]
    fn a_role_takes_its_id_from_its_url() {
        let roles = roles_from_json(&json!({
            "Developers": "https://jira.corp.example/jira/rest/api/2/project/10200/role/10001",
        }));
        assert_eq!(
            roles,
            [ProjectRole {
                id: "10001".into(),
                name: "Developers".into(),
                description: None,
            }]
        );
    }

    #[test]
    fn a_grant_and_a_revoke_are_one_call_each() {
        let grant = GrantInput {
            permission: "EDIT_ISSUES".into(),
            kind: "projectRole".into(),
            parameter: Some("10001".into()),
            value: None,
        };
        let call = add_grant(Deployment::DataCenter, "10000", &grant);
        assert_eq!(call.method, "POST");
        assert_eq!(call.path, "/rest/api/2/permissionscheme/10000/permission");
        assert_eq!(
            call.body,
            json!({"holder": {"type": "projectRole", "parameter": "10001"}, "permission": "EDIT_ISSUES"})
        );
        let cloud = add_grant(
            Deployment::Cloud,
            "10000",
            &GrantInput {
                kind: "group".into(),
                parameter: Some("qa".into()),
                value: Some("g-3".into()),
                ..grant.clone()
            },
        );
        assert_eq!(cloud.path, "/rest/api/3/permissionscheme/10000/permission");
        assert_eq!(
            cloud.body["holder"],
            json!({"type": "group", "parameter": "qa", "value": "g-3"})
        );
        // A holder that names nothing says nothing more.
        let bare = add_grant(
            Deployment::DataCenter,
            "1",
            &GrantInput {
                kind: "reporter".into(),
                parameter: None,
                ..grant
            },
        );
        assert_eq!(bare.body["holder"], json!({"type": "reporter"}));

        let revoke = delete_grant(Deployment::DataCenter, "10000", "10011");
        assert_eq!(revoke.method, "DELETE");
        assert_eq!(
            revoke.path,
            "/rest/api/2/permissionscheme/10000/permission/10011"
        );
        assert!(revoke.body.is_null());
    }

    #[test]
    fn groups_and_users_parse_on_either_deployment() {
        let groups = groups_from_json(
            &json!({"groups": [{"name": "qa", "groupId": "g-2"}, {"name": "ops"}]}),
        );
        assert_eq!(groups[0].id.as_deref(), Some("g-2"));
        assert_eq!(groups[1].id, None);
        let dc = user_from_json(
            &json!({"name": "jane", "key": "JIRAUSER10101", "displayName": "Jane D"}),
        )
        .unwrap();
        assert_eq!(
            (dc.id.as_str(), dc.key.as_deref()),
            ("jane", Some("JIRAUSER10101"))
        );
        let cloud = user_from_json(&json!({"accountId": "5b10a2ilya"})).unwrap();
        assert_eq!((cloud.id.as_str(), cloud.key), ("5b10a2ilya", None));
    }

    #[test]
    fn global_permissions_read_have_permission() {
        let v = json!({"permissions": {
            "ADMINISTER": {"id": "0", "key": "ADMINISTER", "havePermission": true},
            "SYSTEM_ADMIN": {"id": "44", "key": "SYSTEM_ADMIN", "havePermission": false}}});
        let p = global_permissions_from_json(&v);
        assert!(p.administer && !p.system_admin);
        assert_eq!(p.administers(), "jira");
        assert_eq!(
            global_permissions_from_json(&json!({})).administers(),
            "none"
        );
    }

    /// Either administrator may silence an edit; the project's other
    /// permissions, however many, do not.
    #[test]
    fn a_quiet_edit_needs_an_administrator() {
        let have = |key: &str, yes: bool| {
            json!({"permissions": {
                key: {"key": key, "havePermission": yes},
                "EDIT_ISSUES": {"key": "EDIT_ISSUES", "havePermission": true}}})
        };
        assert!(may_edit_quietly(&have("ADMINISTER", true)));
        assert!(may_edit_quietly(&have("ADMINISTER_PROJECTS", true)));
        assert!(!may_edit_quietly(&have("ADMINISTER_PROJECTS", false)));
        assert!(!may_edit_quietly(&have("BROWSE_PROJECTS", true)));
        assert!(!may_edit_quietly(&json!({})));
    }

    #[test]
    fn the_scheme_list_parses_sorted_with_ids_of_either_kind() {
        let v = json!({"permissionSchemes": [
            {"id": 10400, "name": "Support", "self": "…"},
            {"id": "0", "name": "default permission scheme", "description": "The first"},
            {"id": 10000, "name": "Default software scheme", "description": ""}
        ]});
        let list = scheme_list_from_json(&v);
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "default permission scheme",
                "Default software scheme",
                "Support"
            ]
        );
        assert_eq!(list[0].id, "0");
        assert_eq!(list[0].description.as_deref(), Some("The first"));
        assert_eq!(list[2].description, None);
        assert!(scheme_list_from_json(&json!({})).is_empty());
    }

    #[test]
    fn an_update_carries_the_name_and_the_description_and_never_the_grants() {
        let call = update_scheme(Deployment::DataCenter, "10400", "Helpdesk", None);
        assert_eq!(
            (call.method, call.path.as_str()),
            ("PUT", "/rest/api/2/permissionscheme/10400")
        );
        assert_eq!(call.body, json!({"name": "Helpdesk", "description": ""}));
        assert_eq!(call.body.as_object().unwrap().len(), 2);
        let cloud = update_scheme(Deployment::Cloud, "10400", "Helpdesk", Some("Desk"));
        assert_eq!(cloud.path, "/rest/api/3/permissionscheme/10400");
        assert_eq!(cloud.body["description"], "Desk");
    }

    #[test]
    fn an_assignment_sends_the_id_as_a_number() {
        let call = assign_scheme(Deployment::DataCenter, "DC", "10400");
        assert_eq!(
            (call.method, call.path.as_str()),
            ("PUT", "/rest/api/2/project/DC/permissionscheme")
        );
        assert_eq!(call.body, json!({"id": 10400}));
        assert!(call.body["id"].is_u64());
        assert_eq!(
            assign_scheme(Deployment::Cloud, "PROJ", "0").body,
            json!({"id": 0})
        );
    }

    #[test]
    fn a_copied_grant_keeps_what_a_create_takes_and_nothing_else() {
        let grants = [
            json!({"id": 20101, "permission": "BROWSE_PROJECTS",
                   "holder": {"type": "projectRole", "parameter": "10001",
                              "projectRole": {"id": 10001, "name": "Developers"}}}),
            json!({"id": 20102, "permission": "ADMINISTER_PROJECTS",
                   "holder": {"type": "group", "parameter": "qa", "value": "g-qa",
                              "group": {"name": "qa"}}}),
        ];
        let call = create_scheme(Deployment::Cloud, "QA", Some("Testers"), &grants);
        assert_eq!(
            (call.method, call.path.as_str()),
            ("POST", "/rest/api/3/permissionscheme")
        );
        assert_eq!(
            call.body,
            json!({"name": "QA", "description": "Testers", "permissions": [
                {"holder": {"type": "group", "parameter": "qa", "value": "g-qa"},
                 "permission": "ADMINISTER_PROJECTS"},
                {"holder": {"type": "projectRole", "parameter": "10001"},
                 "permission": "BROWSE_PROJECTS"}
            ]})
        );
    }

    #[test]
    fn an_empty_scheme_has_no_permissions_member() {
        let call = create_scheme(Deployment::DataCenter, "QA", None, &[]);
        assert_eq!(call.body, json!({"name": "QA"}));
        let call = delete_scheme(Deployment::DataCenter, "10400");
        assert_eq!(
            (call.method, call.path.as_str()),
            ("DELETE", "/rest/api/2/permissionscheme/10400")
        );
    }
}
