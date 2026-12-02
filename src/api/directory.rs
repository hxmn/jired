//! The user directory: people and groups, read and changed by an administrator.
//!
//! Laid out as [`crate::api::filter`] and [`crate::api::permissions`] are: the
//! payload parsers live here, shared by the REST client and the fixture one.
//!
//! The two deployments name things differently, and every function below says
//! which way it goes: Data Center names a user by username and a group by its
//! name; Cloud names a user by account id and prefers a group's id, because
//! group names are not unique there.

use crate::api::model::{DirectoryUser, GroupPage};
use serde_json::Value;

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
}
