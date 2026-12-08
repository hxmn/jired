//! Jira Cloud specifics [M1.6].
//!
//! Cloud runs REST v3, stores rich text as ADF, and identifies users by GDPR
//! account ids. The request/response plumbing itself is shared with Data Center
//! in [`crate::api::rest`]; only the facts that differ live here.

use crate::api::client::SpecModule;
use crate::api::datacenter::routes::{Module, Route};
use crate::api::http::HttpClient;
use crate::api::rest::Rest;
use serde_json::{json, Value};

pub fn client(http: HttpClient) -> Rest {
    Rest::new(http)
}

// The routes Cloud has and Data Center does not.
//
// They are `Route`s so that Cloud's paths are built the same way as everything
// else, and they are here rather than in the shared table because the contract
// test would look for them in a Data Center description and not find them.
// Nothing checks these: Cloud publishes no description a test could read — see
// `PUBLISHED_OPENAPI`, a document Atlassian hosts rather than one the site
// serves.

/// Cloud's issue search. The offset-paged `search` it shares with Data
/// Center is being withdrawn on Cloud; this one pages by token and reports
/// no total.
pub const SEARCH_JQL: Route = Route {
    id: "searchAndReconsileIssuesUsingJqlPost",
    method: "POST",
    module: Module::Api,
    path: "search/jql",
    query: &[],
};

/// How many issues a JQL matches, which [`SEARCH_JQL`] no longer says.
pub const APPROXIMATE_COUNT: Route = Route {
    id: "countIssues",
    method: "POST",
    module: Module::Api,
    path: "search/approximate-count",
    query: &[],
};

/// Cloud paginates its project listing; Data Center answers `project` with the
/// whole array.
pub const PROJECT_SEARCH: Route = Route {
    id: "searchProjects",
    method: "GET",
    module: Module::Api,
    path: "project/search",
    query: &["startAt", "maxResults"],
};

/// Cloud's worklog endpoint pages, where Data Center's declares no paging and
/// answers with every worklog at once.
pub const GET_WORKLOGS: Route = Route {
    id: "getIssueWorklog",
    method: "GET",
    module: Module::Api,
    path: "issue/{issueIdOrKey}/worklog",
    query: &["startAt", "maxResults"],
};

/// Cloud searches users by `query`, where Data Center takes a `username`.
pub const FIND_USERS: Route = Route {
    id: "findUsers",
    method: "GET",
    module: Module::Api,
    path: "user/search",
    query: &["query", "maxResults"],
};

/// The same difference on the assignable search: `query`, not `username`.
pub const FIND_ASSIGNABLE_USERS: Route = Route {
    id: "findAssignableUsers",
    method: "GET",
    module: Module::Api,
    path: "user/assignable/search",
    query: &["query", "project", "issueKey", "maxResults"],
};

/// Cloud names the watcher to remove by `accountId`, where Data Center's own
/// description declares `username`.
pub const REMOVE_WATCHER: Route = Route {
    id: "removeWatcher",
    method: "DELETE",
    module: Module::Api,
    path: "issue/{issueIdOrKey}/watchers",
    query: &["accountId"],
};

/// Cloud lists filters by owner and by name, pages and all; Data Center has no
/// route that does either, and lists only the account's favourites.
pub const FILTER_SEARCH: Route = Route {
    id: "getFiltersPaginated",
    method: "GET",
    module: Module::Api,
    path: "filter/search",
    query: &["filterName", "accountId", "expand", "startAt", "maxResults"],
};

/// Cloud stars a filter with its own call; Data Center takes `favourite` in
/// the filter's body.
pub const SET_FAVOURITE_FILTER: Route = Route {
    id: "setFavouriteForFilter",
    method: "PUT",
    module: Module::Api,
    path: "filter/{id}/favourite",
    query: &[],
};

pub const DELETE_FAVOURITE_FILTER: Route = Route {
    id: "deleteFavouriteForFilter",
    method: "DELETE",
    module: Module::Api,
    path: "filter/{id}/favourite",
    query: &[],
};

/// One user by account id. Data Center's takes a `username` instead; see
/// [`crate::api::datacenter::routes::GET_USER`].
pub const GET_USER: Route = Route {
    id: "getUser",
    method: "GET",
    module: Module::Api,
    path: "user",
    query: &["accountId", "expand"],
};

/// A group's members. Cloud names a group by id as well as by name, and
/// prefers the id: names are not unique there.
pub const GROUP_MEMBERS: Route = Route {
    id: "getUsersFromGroup",
    method: "GET",
    module: Module::Api,
    path: "group/member",
    query: &[
        "groupname",
        "groupId",
        "includeInactiveUsers",
        "startAt",
        "maxResults",
    ],
};

/// The directory's writes, where Cloud names a user by account id and a group
/// by id as well as by name.
pub const REMOVE_USER: Route = Route {
    id: "removeUser",
    method: "DELETE",
    module: Module::Api,
    path: "user",
    query: &["accountId"],
};

pub const REMOVE_GROUP: Route = Route {
    id: "removeGroup",
    method: "DELETE",
    module: Module::Api,
    path: "group",
    query: &["groupname", "groupId", "swapGroup", "swapGroupId"],
};

pub const ADD_USER_TO_GROUP: Route = Route {
    id: "addUserToGroup",
    method: "POST",
    module: Module::Api,
    path: "group/user",
    query: &["groupname", "groupId"],
};

pub const REMOVE_USER_FROM_GROUP: Route = Route {
    id: "removeUserFromGroup",
    method: "DELETE",
    module: Module::Api,
    path: "group/user",
    query: &["groupname", "groupId", "accountId"],
};

/// Taking a member out of a project role: Cloud also names a group by id.
pub const DELETE_ROLE_ACTOR: Route = Route {
    id: "deleteActor",
    method: "DELETE",
    module: Module::Api,
    path: "project/{projectIdOrKey}/role/{id}",
    query: &["user", "group", "groupId"],
};

/// What the account may do. Cloud wants the permissions asked about named,
/// where Data Center answers with every one.
pub const MY_PERMISSIONS: Route = Route {
    id: "getMyPermissions",
    method: "GET",
    module: Module::Api,
    path: "mypermissions",
    query: &["permissions", "projectKey"],
};

/// Which issue type screen scheme a project uses: REST on Cloud, where a
/// Data Center has only its settings page.
pub const ITSS_FOR_PROJECT: Route = Route {
    id: "getIssueTypeScreenSchemeProjectAssociations",
    method: "GET",
    module: Module::Api,
    path: "issuetypescreenscheme/project",
    query: &["startAt", "maxResults", "projectId"],
};

/// Which screen scheme each issue type of an issue type screen scheme gets.
pub const ITSS_MAPPINGS: Route = Route {
    id: "getIssueTypeScreenSchemeMappings",
    method: "GET",
    module: Module::Api,
    path: "issuetypescreenscheme/mapping",
    query: &["startAt", "maxResults", "issueTypeScreenSchemeId"],
};

/// Screen schemes by id, each with the screen it gives each operation.
pub const SCREEN_SCHEMES: Route = Route {
    id: "getScreenSchemes",
    method: "GET",
    module: Module::Api,
    path: "screenscheme",
    query: &["startAt", "maxResults", "id"],
};

/// Screens by id, for their names.
pub const SCREENS: Route = Route {
    id: "getScreens",
    method: "GET",
    module: Module::Api,
    path: "screens",
    query: &["startAt", "maxResults", "id"],
};

/// The issue types a project can use, by the project's id: Cloud's answer to
/// what Data Center reads from `createmeta`, and the one that includes a
/// team-managed project's own types.
pub const PROJECT_ISSUE_TYPES: Route = Route {
    id: "getIssueTypesForProject",
    method: "GET",
    module: Module::Api,
    path: "issuetype/project",
    query: &["projectId"],
};

/// Every status, paged. `GET status` still answers on Cloud, but this is the
/// listing Atlassian points to, and the one that covers team-managed
/// projects' statuses.
pub const STATUS_SEARCH: Route = Route {
    id: "search",
    method: "GET",
    module: Module::Api,
    path: "statuses/search",
    query: &["startAt", "maxResults"],
};

/// Priorities, paged; `GET priority` is deprecated on Cloud.
pub const PRIORITY_SEARCH: Route = Route {
    id: "searchPriorities",
    method: "GET",
    module: Module::Api,
    path: "priority/search",
    query: &["startAt", "maxResults"],
};

/// Resolutions, paged, with which one is the default.
pub const RESOLUTION_SEARCH: Route = Route {
    id: "searchResolutions",
    method: "GET",
    module: Module::Api,
    path: "resolution/search",
    query: &["startAt", "maxResults"],
};

/// Where Atlassian publishes the Cloud OpenAPI document.
///
/// Named here so the error a Cloud user gets can point at it, not fetched: it
/// lives on `developer.atlassian.com`, and the credential this client carries
/// belongs to the Jira site alone.
pub const PUBLISHED_OPENAPI: &str =
    "https://developer.atlassian.com/cloud/jira/platform/swagger-v3.v3.json";

/// A Cloud site describes none of its REST modules.
///
/// Jira Cloud does not serve a WADL — asking for one is a 404 — and the OpenAPI
/// document that covers it is published by Atlassian rather than by the site,
/// so there is nothing here to fetch from the server itself.
pub fn spec_modules() -> Vec<SpecModule> {
    Vec::new()
}

/// Assignee/reporter payload for Cloud: `accountId`, never a username.
pub fn user_field_value(user_id: Option<&str>) -> Value {
    match user_id {
        Some(id) => json!({ "accountId": id }),
        None => Value::Null,
    }
}

/// Cloud renders a mention from the account id.
pub fn mention_node(user_id: &str, display_name: &str) -> Value {
    json!({
        "type": "mention",
        "attrs": { "id": user_id, "text": format!("@{display_name}") }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignee_uses_account_id() {
        assert_eq!(
            user_field_value(Some("5b10a2")),
            json!({"accountId": "5b10a2"})
        );
        assert_eq!(user_field_value(None), Value::Null);
    }
}
