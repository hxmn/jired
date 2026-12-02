//! Project roles: the instance's list, who holds each in a project, and the
//! calls that change either.
//!
//! Laid out as [`crate::api::permissions`] is: parsers and planned calls here,
//! shared by the REST client and the fixture one.
//!
//! A role member is spelled `user:NAME` or `group:NAME`, as a holder in
//! `permission-scheme.toml` is. On the wire it is not quite the same person: a
//! Data Center grant names a user by key, and a role member by username — seen
//! on a 10.7.4, where an actor carries the username and no key at all.

use crate::api::cloud;
use crate::api::datacenter::routes;
use crate::api::filter::{id_of, Call};
use crate::api::model::{ProjectRole, RoleMember, RoleMemberKind, RoleMembers};
use crate::api::Deployment;
use serde_json::{json, Map, Value};

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

fn role_of(v: &Value) -> Option<ProjectRole> {
    Some(ProjectRole {
        id: id_of(v.get("id")?)?,
        name: text(v.get("name"))?,
        description: text(v.get("description")),
    })
}

/// `GET role`: every role the instance defines, sorted by name.
pub fn role_list_from_json(v: &Value) -> Vec<ProjectRole> {
    let mut roles: Vec<ProjectRole> = v
        .as_array()
        .map(|a| a.iter().filter_map(role_of).collect())
        .unwrap_or_default();
    roles.sort_by(|a, b| a.name.cmp(&b.name));
    roles
}

/// `GET project/{key}/role/{id}`: one role and its actors.
///
/// An actor's `type` decides what it is. Cloud nests the account id and the
/// group's id under `actorUser` and `actorGroup`; Data Center has neither, and
/// its `name` is the username or the group. An actor of any other type — an
/// app's — is left out: the file has no way to spell it, and nothing it
/// leaves out is ever sent as removed, since the snapshot lacks it too.
pub fn role_members_from_json(v: &Value) -> Option<RoleMembers> {
    let role = role_of(v)?;
    let mut members: Vec<RoleMember> = v
        .get("actors")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(member_of).collect())
        .unwrap_or_default();
    members.sort_by_key(RoleMember::spelling);
    Some(RoleMembers {
        role,
        members,
        raw: v.clone(),
    })
}

fn member_of(actor: &Value) -> Option<RoleMember> {
    match actor.get("type")?.as_str()? {
        "atlassian-user-role-actor" => Some(RoleMember {
            kind: RoleMemberKind::User,
            name: text(actor.pointer("/actorUser/accountId"))
                .or_else(|| text(actor.get("name")))?,
            group_id: None,
            label: text(actor.get("displayName")),
        }),
        "atlassian-group-role-actor" => Some(RoleMember {
            kind: RoleMemberKind::Group,
            name: text(actor.pointer("/actorGroup/name")).or_else(|| text(actor.get("name")))?,
            group_id: text(actor.pointer("/actorGroup/groupId")),
            label: None,
        }),
        _ => None,
    }
}

// ---- The calls that change roles and who holds them ------------------------
//
// That a member is added by username in `{"user": [...]}` and taken out with
// `?user=` is Atlassian's reference, not a recording: no write has been sent to
// a live Jira yet. A push reads every role back afterwards, which is what would
// catch it being wrong.

pub fn create_role(d: Deployment, name: &str, description: Option<&str>) -> Call {
    let mut body = Map::new();
    body.insert("name".into(), json!(name));
    if let Some(text) = description {
        body.insert("description".into(), json!(text));
    }
    let route = &routes::CREATE_ROLE;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[], &[]),
        body: Value::Object(body),
    }
}

/// Only what is `Some` is sent: a rename leaves the description as it was.
pub fn update_role(d: Deployment, id: &str, name: Option<&str>, description: Option<&str>) -> Call {
    let mut body = Map::new();
    if let Some(name) = name {
        body.insert("name".into(), json!(name));
    }
    if let Some(text) = description {
        body.insert("description".into(), json!(text));
    }
    let route = &routes::UPDATE_ROLE;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("id", id)], &[]),
        body: Value::Object(body),
    }
}

pub fn delete_role(d: Deployment, id: &str, swap: Option<&str>) -> Call {
    let query: Vec<(&str, &str)> = swap.map(|s| ("swap", s)).into_iter().collect();
    let route = &routes::DELETE_ROLE;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[("id", id)], &query),
        body: Value::Null,
    }
}

/// Giving one user or one group a role in a project. Cloud prefers a group's
/// id, since its group names need not be unique.
pub fn add_member(d: Deployment, project: &str, role_id: &str, member: &RoleMember) -> Call {
    let body = match (member.kind, d, member.group_id.as_deref()) {
        (RoleMemberKind::User, _, _) => json!({ "user": [member.name] }),
        (RoleMemberKind::Group, Deployment::Cloud, Some(id)) => json!({ "groupId": [id] }),
        (RoleMemberKind::Group, _, _) => json!({ "group": [member.name] }),
    };
    let route = &routes::ADD_ROLE_ACTORS;
    Call {
        method: route.method,
        path: route.url(
            d.api_prefix(),
            &[("projectIdOrKey", project), ("id", role_id)],
            &[],
        ),
        body,
    }
}

pub fn remove_member(d: Deployment, project: &str, role_id: &str, member: &RoleMember) -> Call {
    let args = [("projectIdOrKey", project), ("id", role_id)];
    let path = match (member.kind, d, member.group_id.as_deref()) {
        (RoleMemberKind::User, _, _) => {
            routes::DELETE_ROLE_ACTOR.url(d.api_prefix(), &args, &[("user", &member.name)])
        }
        (RoleMemberKind::Group, Deployment::Cloud, Some(id)) => {
            cloud::DELETE_ROLE_ACTOR.url(d.api_prefix(), &args, &[("groupId", id)])
        }
        (RoleMemberKind::Group, _, _) => {
            routes::DELETE_ROLE_ACTOR.url(d.api_prefix(), &args, &[("group", &member.name)])
        }
    };
    Call {
        method: "DELETE",
        path,
        body: Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spellings(m: &RoleMembers) -> Vec<String> {
        m.members.iter().map(RoleMember::spelling).collect()
    }

    #[test]
    fn a_data_center_role_parses_to_usernames_and_groups() {
        let v = json!({
            "self": "…", "name": "Developers", "id": 10001, "description": "Devs",
            "actors": [
                {"id": 10200, "displayName": "Jane D", "type": "atlassian-user-role-actor",
                 "name": "jane", "avatarUrl": "…"},
                {"id": 10201, "displayName": "dc-ops", "type": "atlassian-group-role-actor",
                 "name": "dc-ops", "avatarUrl": "…"}
            ]
        });
        let m = role_members_from_json(&v).unwrap();
        assert_eq!(m.role.id, "10001");
        assert_eq!(m.role.name, "Developers");
        assert_eq!(spellings(&m), ["group:dc-ops", "user:jane"]);
        assert_eq!(m.members[1].label.as_deref(), Some("Jane D"));
        assert_eq!(m.raw, v);
    }

    #[test]
    fn a_cloud_role_parses_to_account_ids_and_group_ids() {
        let v = json!({
            "name": "Developers", "id": "10001",
            "actors": [
                {"id": 1, "displayName": "Jane D", "type": "atlassian-user-role-actor",
                 "actorUser": {"accountId": "5b1af9jane"}},
                {"id": 2, "displayName": "dc-ops", "type": "atlassian-group-role-actor",
                 "name": "dc-ops", "actorGroup": {"name": "dc-ops", "displayName": "dc-ops",
                 "groupId": "276f955c-63d7-42c8-9520-92d01dca0625"}}
            ]
        });
        let m = role_members_from_json(&v).unwrap();
        assert_eq!(m.role.id, "10001", "a string id parses as a number does");
        assert_eq!(spellings(&m), ["group:dc-ops", "user:5b1af9jane"]);
        assert_eq!(
            m.members[0].group_id.as_deref(),
            Some("276f955c-63d7-42c8-9520-92d01dca0625")
        );
    }

    #[test]
    fn an_actor_of_another_type_is_left_out() {
        let v = json!({"name": "Users", "id": 10000, "actors": [
            {"type": "app-role-actor", "name": "something"}]});
        assert!(role_members_from_json(&v).unwrap().members.is_empty());
    }

    #[test]
    fn the_instance_list_parses_with_descriptions_sorted_by_name() {
        let v = json!([
            {"self": "…", "name": "Users", "id": 10000, "description": "A project's users"},
            {"self": "…", "name": "Administrators", "id": 10002}
        ]);
        let roles = role_list_from_json(&v);
        assert_eq!(roles[0].name, "Administrators");
        assert_eq!(roles[0].description, None);
        assert_eq!(roles[1].description.as_deref(), Some("A project's users"));
    }

    fn member(kind: RoleMemberKind, name: &str, group_id: Option<&str>) -> RoleMember {
        RoleMember {
            kind,
            name: name.into(),
            group_id: group_id.map(str::to_string),
            label: None,
        }
    }

    #[test]
    fn a_role_is_created_renamed_and_deleted() {
        let c = create_role(Deployment::DataCenter, "QA", None);
        assert_eq!((c.method, c.path.as_str()), ("POST", "/rest/api/2/role"));
        assert_eq!(c.body, json!({"name": "QA"}));
        let c = create_role(Deployment::Cloud, "QA", Some("Testers"));
        assert_eq!(c.path, "/rest/api/3/role");
        assert_eq!(c.body, json!({"name": "QA", "description": "Testers"}));

        let u = update_role(Deployment::DataCenter, "10300", Some("Quality"), None);
        assert_eq!(
            (u.method, u.path.as_str()),
            ("POST", "/rest/api/2/role/10300")
        );
        assert_eq!(u.body, json!({"name": "Quality"}));

        let d = delete_role(Deployment::DataCenter, "10300", Some("10001"));
        assert_eq!(
            (d.method, d.path.as_str()),
            ("DELETE", "/rest/api/2/role/10300?swap=10001")
        );
        assert_eq!(
            delete_role(Deployment::Cloud, "10300", None).path,
            "/rest/api/3/role/10300"
        );
    }

    #[test]
    fn a_member_is_added_and_removed_by_the_name_the_file_spells() {
        let jane = member(RoleMemberKind::User, "jane", None);
        let add = add_member(Deployment::DataCenter, "DC", "10001", &jane);
        assert_eq!(
            (add.method, add.path.as_str()),
            ("POST", "/rest/api/2/project/DC/role/10001")
        );
        assert_eq!(add.body, json!({"user": ["jane"]}));
        let rm = remove_member(Deployment::DataCenter, "DC", "10001", &jane);
        assert_eq!(
            (rm.method, rm.path.as_str()),
            ("DELETE", "/rest/api/2/project/DC/role/10001?user=jane")
        );

        let qa = member(RoleMemberKind::Group, "qa", None);
        assert_eq!(
            add_member(Deployment::DataCenter, "DC", "10001", &qa).body,
            json!({"group": ["qa"]})
        );
        assert_eq!(
            remove_member(Deployment::DataCenter, "DC", "10001", &qa).path,
            "/rest/api/2/project/DC/role/10001?group=qa"
        );
    }

    #[test]
    fn a_cloud_group_goes_by_id_when_it_has_one() {
        let with = member(RoleMemberKind::Group, "qa", Some("g-qa"));
        assert_eq!(
            add_member(Deployment::Cloud, "PROJ", "10001", &with).body,
            json!({"groupId": ["g-qa"]})
        );
        assert_eq!(
            remove_member(Deployment::Cloud, "PROJ", "10001", &with).path,
            "/rest/api/3/project/PROJ/role/10001?groupId=g-qa"
        );
        let without = member(RoleMemberKind::Group, "qa", None);
        assert_eq!(
            add_member(Deployment::Cloud, "PROJ", "10001", &without).body,
            json!({"group": ["qa"]})
        );
        assert_eq!(
            remove_member(Deployment::Cloud, "PROJ", "10001", &without).path,
            "/rest/api/3/project/PROJ/role/10001?group=qa"
        );
        let user = member(RoleMemberKind::User, "5b1af9jane", None);
        assert_eq!(
            add_member(Deployment::Cloud, "PROJ", "10001", &user).body,
            json!({"user": ["5b1af9jane"]})
        );
    }
}
