//! The user directory: people and groups, read and changed by an administrator.
//!
//! Laid out as [`crate::api::filter`] and [`crate::api::permissions`] are: the
//! payload parsers live here, shared by the REST client and the fixture one.
//!
//! The two deployments name things differently, and every function below says
//! which way it goes: Data Center names a user by username and a group by its
//! name; Cloud names a user by account id and prefers a group's id, because
//! group names are not unique there.

use crate::api::cloud;
use crate::api::datacenter::routes;
use crate::api::filter::Call;
use crate::api::model::{DirectoryUser, GroupPage, GroupRef, NewUser, UserUpdate};
use crate::api::Deployment;
use serde_json::{json, Map, Value};

/// What a single user is read with. Without it the answer says nothing of the
/// user's groups or product access, which is half of what `user show` is for.
pub const USER_EXPAND: &str = "groups,applicationRoles";

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// The `name` of each entry of an expanded `{"size", "items": [...]}` list.
fn item_names(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.get("items"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(|i| text(i.get("name"))).collect())
        .unwrap_or_default()
}

/// One user, from either deployment's `user` lookup, search, or member page.
///
/// `active` defaults to true when absent: older servers leave it out of a
/// search result, and reading that as "deactivated" would mark everyone so.
pub fn user_from_json(v: &Value) -> Option<DirectoryUser> {
    let id = text(v.get("name")).or_else(|| text(v.get("accountId")))?;
    Some(DirectoryUser {
        display_name: text(v.get("displayName")).unwrap_or_else(|| id.clone()),
        key: text(v.get("key")),
        email: text(v.get("emailAddress")),
        active: v.get("active").and_then(Value::as_bool).unwrap_or(true),
        groups: item_names(v.get("groups")),
        application_roles: item_names(v.get("applicationRoles")),
        id,
    })
}

/// A search's answer — a bare array — or a page with its users in `values`.
pub fn users_from_json(v: &Value) -> Vec<DirectoryUser> {
    let list = v
        .as_array()
        .or_else(|| v.get("values").and_then(Value::as_array));
    list.map(|a| a.iter().filter_map(user_from_json).collect())
        .unwrap_or_default()
}

/// One page of `group/member`.
pub fn group_page_from_json(v: &Value) -> GroupPage {
    let members = users_from_json(v);
    let total = v
        .get("total")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(members.len());
    GroupPage { members, total }
}

// ---- The calls that change the directory ----------------------------------
//
// Planned here, as data, so that `--dry-run` prints the very request a write
// then sends. Three of the bodies come from Atlassian's reference rather than a
// recording — `createUser`'s members, `updateUser`'s `active`, and
// `addUserToGroup`'s `name` — and every command reads back what it wrote, which
// is what would catch one of them being wrong.

/// What a dry run writes for the account id an invitation has not been given.
pub const NEW_ACCOUNT: &str = "{accountId}";

/// Making a user: an account on Data Center, an invitation on Cloud.
pub fn create_user(d: Deployment, user: &NewUser) -> Call {
    let route = &routes::CREATE_USER;
    let body = match d {
        Deployment::DataCenter => json!({
            "name": user.username,
            "displayName": user.display_name,
            "emailAddress": user.email,
            "notification": user.notify,
        }),
        // Product access is asked for by name: without it the invitation makes
        // a site member who cannot open Jira.
        Deployment::Cloud => json!({
            "emailAddress": user.email,
            "products": ["jira-software"],
        }),
    };
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[], &[]),
        body,
    }
}

/// Changing a Data Center user. Only what is set is sent, so a change to the
/// display name cannot reset an e-mail address read a minute earlier.
pub fn update_user(d: Deployment, id: &str, update: &UserUpdate) -> Call {
    let mut body = Map::new();
    if let Some(v) = &update.username {
        body.insert("name".into(), json!(v));
    }
    if let Some(v) = &update.display_name {
        body.insert("displayName".into(), json!(v));
    }
    if let Some(v) = &update.email {
        body.insert("emailAddress".into(), json!(v));
    }
    if let Some(v) = update.active {
        body.insert("active".into(), json!(v));
    }
    let route = &routes::UPDATE_USER;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[], &[("username", id)]),
        body: Value::Object(body),
    }
}

pub fn remove_user(d: Deployment, id: &str) -> Call {
    let path = match d {
        Deployment::DataCenter => routes::REMOVE_USER.url(d.api_prefix(), &[], &[("username", id)]),
        Deployment::Cloud => cloud::REMOVE_USER.url(d.api_prefix(), &[], &[("accountId", id)]),
    };
    Call {
        method: "DELETE",
        path,
        body: Value::Null,
    }
}

pub fn create_group(d: Deployment, name: &str) -> Call {
    let route = &routes::CREATE_GROUP;
    Call {
        method: route.method,
        path: route.url(d.api_prefix(), &[], &[]),
        body: json!({ "name": name }),
    }
}

/// How Cloud names a group in a query: by id when it is known, since names can
/// repeat there, and by name only when it is not.
fn cloud_group<'a>(
    g: &'a GroupRef,
    by_id: &'static str,
    by_name: &'static str,
) -> (&'static str, &'a str) {
    match &g.id {
        Some(id) => (by_id, id.as_str()),
        None => (by_name, g.name.as_str()),
    }
}

pub fn remove_group(d: Deployment, group: &GroupRef, swap: Option<&GroupRef>) -> Call {
    let path = match d {
        Deployment::DataCenter => {
            let mut query = vec![("groupname", group.name.as_str())];
            if let Some(s) = swap {
                query.push(("swapGroup", s.name.as_str()));
            }
            routes::REMOVE_GROUP.url(d.api_prefix(), &[], &query)
        }
        Deployment::Cloud => {
            let mut query = vec![cloud_group(group, "groupId", "groupname")];
            if let Some(s) = swap {
                query.push(cloud_group(s, "swapGroupId", "swapGroup"));
            }
            cloud::REMOVE_GROUP.url(d.api_prefix(), &[], &query)
        }
    };
    Call {
        method: "DELETE",
        path,
        body: Value::Null,
    }
}

pub fn add_member(d: Deployment, group: &GroupRef, user_id: &str) -> Call {
    let (path, body) = match d {
        Deployment::DataCenter => (
            routes::ADD_USER_TO_GROUP.url(d.api_prefix(), &[], &[("groupname", &group.name)]),
            json!({ "name": user_id }),
        ),
        Deployment::Cloud => (
            cloud::ADD_USER_TO_GROUP.url(
                d.api_prefix(),
                &[],
                &[cloud_group(group, "groupId", "groupname")],
            ),
            json!({ "accountId": user_id }),
        ),
    };
    Call {
        method: "POST",
        path,
        body,
    }
}

pub fn remove_member(d: Deployment, group: &GroupRef, user_id: &str) -> Call {
    let path = match d {
        Deployment::DataCenter => routes::REMOVE_USER_FROM_GROUP.url(
            d.api_prefix(),
            &[],
            &[("groupname", &group.name), ("username", user_id)],
        ),
        Deployment::Cloud => cloud::REMOVE_USER_FROM_GROUP.url(
            d.api_prefix(),
            &[],
            &[
                cloud_group(group, "groupId", "groupname"),
                ("accountId", user_id),
            ],
        ),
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

    #[test]
    fn a_data_center_user_parses_with_groups_and_access() {
        let v = json!({
            "self": "…", "key": "JIRAUSER10101", "name": "jane",
            "emailAddress": "jane@corp.example", "avatarUrls": {},
            "displayName": "Jane D", "active": true, "deleted": false,
            "groups": {"size": 2, "items": [{"name": "dc-ops", "self": "…"},
                                            {"name": "jira-users", "self": "…"}]},
            "applicationRoles": {"size": 1, "items": [{"key": "jira-software", "name": "Jira Software"}]},
            "expand": "groups,applicationRoles"
        });
        let u = user_from_json(&v).unwrap();
        assert_eq!(u.id, "jane");
        assert_eq!(u.key.as_deref(), Some("JIRAUSER10101"));
        assert_eq!(u.display_name, "Jane D");
        assert_eq!(u.email.as_deref(), Some("jane@corp.example"));
        assert!(u.active);
        assert_eq!(u.groups, ["dc-ops", "jira-users"]);
        assert_eq!(u.application_roles, ["Jira Software"]);
    }

    #[test]
    fn a_cloud_user_has_an_account_id_and_no_key() {
        let v = json!({"accountId": "5b10a2844c20165700ede21g", "displayName": "Jane D",
                       "active": false, "accountType": "atlassian"});
        let u = user_from_json(&v).unwrap();
        assert_eq!(u.id, "5b10a2844c20165700ede21g");
        assert_eq!(u.key, None);
        assert!(!u.active);
        assert!(u.groups.is_empty());
    }

    #[test]
    fn a_user_without_active_is_active_and_without_a_name_is_nobody() {
        let u = user_from_json(&json!({"name": "omar"})).unwrap();
        assert!(u.active);
        assert_eq!(
            u.display_name, "omar",
            "the id stands in for a missing name"
        );
        assert_eq!(user_from_json(&json!({"displayName": "Nobody"})), None);
    }

    #[test]
    fn a_member_page_parses_with_its_total() {
        let v = json!({"self": "…", "maxResults": 1, "startAt": 0, "total": 3, "isLast": false,
                       "values": [{"name": "jane", "displayName": "Jane D", "active": true}]});
        let page = group_page_from_json(&v);
        assert_eq!(page.total, 3);
        assert_eq!(page.members.len(), 1);
        assert_eq!(page.members[0].id, "jane");
    }

    #[test]
    fn a_bare_array_parses_and_a_page_without_total_counts_its_values() {
        let v = json!([{"name": "jane"}, {"name": "ilya"}]);
        assert_eq!(users_from_json(&v).len(), 2);
        let page = group_page_from_json(&json!({"values": [{"name": "jane"}]}));
        assert_eq!(page.total, 1);
    }

    fn dc_group(name: &str) -> GroupRef {
        GroupRef {
            name: name.into(),
            id: None,
        }
    }

    fn cloud_group_ref(name: &str, id: &str) -> GroupRef {
        GroupRef {
            name: name.into(),
            id: Some(id.into()),
        }
    }

    #[test]
    fn creating_a_user_is_an_account_on_data_center_and_an_invitation_on_cloud() {
        let user = NewUser {
            username: Some("nina".into()),
            display_name: "Nina P".into(),
            email: "nina@corp.example".into(),
            notify: false,
        };
        let dc = create_user(Deployment::DataCenter, &user);
        assert_eq!((dc.method, dc.path.as_str()), ("POST", "/rest/api/2/user"));
        assert_eq!(
            dc.body,
            json!({"name": "nina", "displayName": "Nina P",
                   "emailAddress": "nina@corp.example", "notification": false})
        );
        let cloud = create_user(Deployment::Cloud, &user);
        assert_eq!(cloud.path, "/rest/api/3/user");
        assert_eq!(
            cloud.body,
            json!({"emailAddress": "nina@corp.example", "products": ["jira-software"]})
        );
    }

    #[test]
    fn an_update_sends_only_what_is_set() {
        let one = UserUpdate {
            display_name: Some("Jane Doe".into()),
            ..Default::default()
        };
        let call = update_user(Deployment::DataCenter, "jane", &one);
        assert_eq!(
            (call.method, call.path.as_str()),
            ("PUT", "/rest/api/2/user?username=jane")
        );
        assert_eq!(call.body, json!({"displayName": "Jane Doe"}));
        let off = UserUpdate {
            active: Some(false),
            ..Default::default()
        };
        assert_eq!(
            update_user(Deployment::DataCenter, "jane", &off).body,
            json!({"active": false})
        );
    }

    #[test]
    fn removing_a_user_names_them_as_the_deployment_does() {
        assert_eq!(
            remove_user(Deployment::DataCenter, "jane").path,
            "/rest/api/2/user?username=jane"
        );
        assert_eq!(
            remove_user(Deployment::Cloud, "5b1af9jane").path,
            "/rest/api/3/user?accountId=5b1af9jane"
        );
    }

    #[test]
    fn groups_are_named_by_name_on_data_center_and_by_id_on_cloud() {
        let call = create_group(Deployment::DataCenter, "release-team");
        assert_eq!(
            (call.method, call.path.as_str()),
            ("POST", "/rest/api/2/group")
        );
        assert_eq!(call.body, json!({"name": "release-team"}));

        let qa = dc_group("qa");
        let ops = dc_group("dc-ops");
        assert_eq!(
            remove_group(Deployment::DataCenter, &qa, Some(&ops)).path,
            "/rest/api/2/group?groupname=qa&swapGroup=dc-ops"
        );
        let cqa = cloud_group_ref("qa", "g-qa");
        let cops = cloud_group_ref("dc-ops", "g-ops");
        assert_eq!(
            remove_group(Deployment::Cloud, &cqa, Some(&cops)).path,
            "/rest/api/3/group?groupId=g-qa&swapGroupId=g-ops"
        );
        // Without an id, Cloud is asked by name.
        assert_eq!(
            remove_group(Deployment::Cloud, &qa, None).path,
            "/rest/api/3/group?groupname=qa"
        );
    }

    #[test]
    fn membership_calls_name_the_group_and_the_user() {
        let add = add_member(Deployment::DataCenter, &dc_group("dc-ops"), "omar");
        assert_eq!(
            (add.method, add.path.as_str()),
            ("POST", "/rest/api/2/group/user?groupname=dc-ops")
        );
        assert_eq!(add.body, json!({"name": "omar"}));
        let cadd = add_member(
            Deployment::Cloud,
            &cloud_group_ref("dc-ops", "g-ops"),
            "5b2c41omar",
        );
        assert_eq!(cadd.path, "/rest/api/3/group/user?groupId=g-ops");
        assert_eq!(cadd.body, json!({"accountId": "5b2c41omar"}));

        let rm = remove_member(Deployment::DataCenter, &dc_group("dc-ops"), "jane");
        assert_eq!(
            (rm.method, rm.path.as_str()),
            (
                "DELETE",
                "/rest/api/2/group/user?groupname=dc-ops&username=jane"
            )
        );
        assert_eq!(rm.body, Value::Null);
        assert_eq!(
            remove_member(
                Deployment::Cloud,
                &cloud_group_ref("dc-ops", "g-ops"),
                "5b1af9jane"
            )
            .path,
            "/rest/api/3/group/user?groupId=g-ops&accountId=5b1af9jane"
        );
    }

    #[test]
    fn a_group_name_with_a_space_is_escaped() {
        assert_eq!(
            add_member(Deployment::DataCenter, &dc_group("release team"), "jane").path,
            "/rest/api/2/group/user?groupname=release%20team"
        );
    }
}
