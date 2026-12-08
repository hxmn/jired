//! Every REST route jired calls, named as the server names it [M6.3, D27].
//!
//! Atlassian publishes no OpenAPI document for Data Center, but a Jira
//! describes itself: Jersey serves a WADL beside each REST module it mounts,
//! listing every resource, method and query parameter. `jired fetch-spec`
//! fetches those; `specs/datacenter/10.7.4/` carries a recorded set; and
//! `tests/dc_spec_contract.rs` checks this table against it, so a route that
//! does not exist, a method spelled wrong, or a parameter the server never
//! declared fails the build rather than a user's push.
//!
//! Written by hand rather than generated, because there is nothing to generate
//! from: the WADL carries no grammars and no `element=` attributes, so it
//! describes paths and parameters and not one payload. A table a reader can
//! search is worth more than a build step that produces the same strings.
//!
//! Two things to know before concluding the server lacks a route. The WADL
//! Jersey serves by default is the *simplified* one — "user and core resources
//! only" — which omits the generated `OPTIONS` and `HEAD` methods and the
//! `application.wadl` resource itself; `…/application.wadl?detail=true` is the
//! full listing. And `expand` is a Jira-wide parameter that Jersey does not
//! declare per method even where the server honours it, which is why the
//! contract test carries a small, justified allowlist for it.
//!
//! Cloud is served from the same table wherever the two agree, which is
//! everywhere but a handful of routes; those live in [`crate::api::cloud`] and
//! are not contract-tested, there being no Cloud description to test against.

/// Which REST module a route is mounted on. The prefix differs per deployment
/// — `/rest/api/2` on Data Center, `/rest/api/3` on Cloud — while the Agile
/// API is `/rest/agile/1.0` on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Api,
    Agile,
}

/// One route, as the server's own description declares it.
#[derive(Debug, Clone, Copy)]
pub struct Route {
    /// The WADL `method id` — `editIssue`, `findAssignableUsers`. Documentation
    /// for a reader, and the contract test's secondary check: a path that still
    /// exists under a method that has been renamed is a change worth seeing.
    pub id: &'static str,
    pub method: &'static str,
    pub module: Module,
    /// Module-relative, spelled with the WADL's own template names so the two
    /// can be compared without translation: `issue/{issueIdOrKey}/comment/{id}`.
    pub path: &'static str,
    /// The query parameters the server declares for this method. Sending one
    /// that is not here is a bug in jired, and [`Route::url`] says so.
    pub query: &'static [&'static str],
}

impl Route {
    /// The path to request: `prefix` (`/rest/api/2`), the template with every
    /// `{name}` replaced by its argument, and the query string.
    ///
    /// Arguments and query values are percent-encoded, since an issue key is
    /// whatever the project's administrator made it and a JQL query is
    /// whatever the user typed.
    ///
    /// A missing argument or an undeclared query name is a programming error
    /// rather than a condition a caller could handle — the names are fixed at
    /// compile time — so it trips a `debug_assert!` and shows up under `cargo
    /// test`, instead of putting a `?` on every call site for an error no user
    /// can act on.
    ///
    /// Query pairs are emitted in the order given, never sorted: the tests that
    /// pin Cloud's URLs read them as strings.
    pub fn url(&self, prefix: &str, args: &[(&str, &str)], query: &[(&str, &str)]) -> String {
        let mut path = String::with_capacity(prefix.len() + self.path.len() + 16);
        path.push_str(prefix);
        for segment in self.path.split('/') {
            path.push('/');
            match segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                Some(name) => {
                    let value = args.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
                    debug_assert!(
                        value.is_some(),
                        "{}: no argument for {{{name}}} in {}",
                        self.id,
                        self.path
                    );
                    path.push_str(&escape(value.unwrap_or_default()));
                }
                None => path.push_str(segment),
            }
        }
        for (i, (name, value)) in query.iter().enumerate() {
            debug_assert!(
                self.query.contains(name),
                "{}: the server does not declare a `{name}` parameter on {} {} \
                 (it declares {:?})",
                self.id,
                self.method,
                self.path,
                self.query
            );
            path.push(if i == 0 { '?' } else { '&' });
            path.push_str(name);
            path.push('=');
            path.push_str(&escape(value));
        }
        path
    }
}

/// Percent-encode a path segment or a query value.
///
/// RFC 3986's unreserved set, plus `*`. The asterisk is exempt because
/// `fields=*all` is how every Jira client asks for the whole issue and how
/// jired has always asked: it is a sub-delimiter, legal unencoded in a query,
/// and sending `%2A` instead would be a change to the wire format for no gain.
/// Everything else is escaped, because the values reaching here include issue
/// keys an administrator chose and search terms a user typed.
fn escape(value: &str) -> std::borrow::Cow<'_, str> {
    if value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'*'))
    {
        return std::borrow::Cow::Borrowed(value);
    }
    let mut out = String::with_capacity(value.len() + 8);
    for byte in value.bytes() {
        match byte {
            b if b.is_ascii_alphanumeric() => out.push(byte as char),
            b'-' | b'.' | b'_' | b'~' | b'*' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Shorthand for a table entry. The field order is the order a reader wants to
/// read them in: what it is called, how it is called, and what it takes.
macro_rules! route {
    ($(#[$doc:meta])* $name:ident, $id:literal, $method:literal, $module:ident, $path:literal $(, $query:literal)* $(,)?) => {
        $(#[$doc])*
        pub const $name: Route = Route {
            id: $id,
            method: $method,
            module: Module::$module,
            path: $path,
            query: &[$($query),*],
        };
    };
}

// ---- The platform API ----------------------------------------------------

route!(SERVER_INFO, "getServerInfo", "GET", Api, "serverInfo");
route!(MYSELF, "getUser", "GET", Api, "myself");
route!(
    /// What the signed-in account may do; with no project or issue named, its
    /// global permissions — whether it administers Jira.
    MY_PERMISSIONS,
    "getPermissions",
    "GET",
    Api,
    "mypermissions",
    "projectKey",
    "projectId",
    "issueKey",
    "issueId",
);
route!(FIELDS, "getFields", "GET", Api, "field");
route!(
    PROJECTS,
    "getAllProjects",
    "GET",
    Api,
    "project",
    "expand",
    "recent",
    "includeArchived",
    "browseArchive",
);
route!(
    /// One project by key. Its id is what a version is created against: Cloud
    /// documents the `project` key in that body as deprecated, and `projectId`
    /// is the spelling both deployments take.
    GET_PROJECT,
    "getProject",
    "GET",
    Api,
    "project/{projectIdOrKey}",
);

// ---- What the built-in fields may hold ------------------------------------
//
// `jired issue-types`, `statuses`, `priorities` and `resolutions`. Each has a
// paged `…/page` sibling on Data Center too, but the instance-wide lists run
// to tens or hundreds and come back whole from these.

route!(ISSUE_TYPES, "getIssueAllTypes", "GET", Api, "issuetype");
route!(STATUSES, "getStatuses", "GET", Api, "status");
route!(
    /// Each issue type of a project, with its workflow's statuses.
    PROJECT_STATUSES,
    "getAllStatuses",
    "GET",
    Api,
    "project/{projectIdOrKey}/statuses",
);
route!(PRIORITIES, "getPriorities", "GET", Api, "priority");
route!(RESOLUTIONS, "getResolutions", "GET", Api, "resolution");

// ---- Versions ------------------------------------------------------------
//
// What `fix_versions:` and `affects_versions:` name. A project's whole list is
// one unpaged array; `version` beside it pages across projects, which is not a
// question jired asks.

route!(
    PROJECT_VERSIONS,
    "getProjectVersions",
    "GET",
    Api,
    "project/{projectIdOrKey}/versions",
);
route!(CREATE_VERSION, "createVersion", "POST", Api, "version");
route!(GET_VERSION, "getVersion", "GET", Api, "version/{id}");
route!(
    /// Renaming, re-dating, releasing and archiving are all this one call, and
    /// it merges: a field the body leaves out is one the version keeps.
    UPDATE_VERSION,
    "updateVersion",
    "PUT",
    Api,
    "version/{id}",
);

// ---- Saved filters ---------------------------------------------------------
//
// A filter is a name, a JQL and the people it is shared with. Data Center
// serves no way to list the filters an account owns — there is no `filter/my`
// and no `filter/search` in its description — so `filter/favourite` is the only
// listing, and the one a name is looked up in.

route!(CREATE_FILTER, "createFilter", "POST", Api, "filter");
route!(GET_FILTER, "getFilter", "GET", Api, "filter/{id}");
route!(
    /// Renaming, re-querying and starring are this one call.
    EDIT_FILTER,
    "editFilter",
    "PUT",
    Api,
    "filter/{id}",
);
route!(DELETE_FILTER, "deleteFilter", "DELETE", Api, "filter/{id}");
route!(
    FAVOURITE_FILTERS,
    "getFavouriteFilters",
    "GET",
    Api,
    "filter/favourite",
);
route!(
    /// One share per call. Sharing with everyone drops every other share, on
    /// both deployments: a filter that is public needs nothing else.
    ADD_FILTER_SHARE,
    "addSharePermission",
    "POST",
    Api,
    "filter/{id}/permission",
);
route!(
    DELETE_FILTER_SHARE,
    "deleteSharePermission",
    "DELETE",
    Api,
    "filter/{id}/permission/{permission-id}",
);

// ---- Permission schemes ----------------------------------------------------
//
// Who may do what in a project. The scheme is read through the project, since
// that is the one a workspace knows; the grants are written through the scheme,
// since that is what holds them — and a scheme can be shared, so writing one
// changes every project that uses it.

route!(
    PROJECT_PERMISSION_SCHEME,
    "getAssignedPermissionScheme",
    "GET",
    Api,
    "project/{projectKeyOrId}/permissionscheme",
    "expand",
);
route!(
    /// Every scheme the instance has. Read without `expand`: with it the answer
    /// carries every grant of every scheme, megabytes on an instance of fifty.
    PERMISSION_SCHEMES,
    "getPermissionSchemes",
    "GET",
    Api,
    "permissionscheme",
    "expand",
);
route!(
    /// One scheme by id, with its grants: what `permission-scheme show` and a
    /// copy read, for a scheme no project of this workspace uses.
    PERMISSION_SCHEME,
    "getPermissionScheme",
    "GET",
    Api,
    "permissionscheme/{schemeId}",
    "expand",
);
route!(
    /// A new scheme, empty or with the grants the body lists.
    CREATE_PERMISSION_SCHEME,
    "createPermissionScheme",
    "POST",
    Api,
    "permissionscheme",
    "expand",
);
route!(
    /// A `permissions` member in the body replaces every grant the scheme has,
    /// so jired never sends one here: the name and description only.
    UPDATE_PERMISSION_SCHEME,
    "updatePermissionScheme",
    "PUT",
    Api,
    "permissionscheme/{schemeId}",
    "expand",
);
route!(
    DELETE_PERMISSION_SCHEME,
    "deletePermissionScheme",
    "DELETE",
    Api,
    "permissionscheme/{schemeId}",
);
route!(
    /// Who may do what in the project changes the moment this answers.
    ASSIGN_PERMISSION_SCHEME,
    "assignPermissionScheme",
    "PUT",
    Api,
    "project/{projectKeyOrId}/permissionscheme",
    "expand",
);
route!(
    /// Every permission the instance defines, global ones too, by key: what a
    /// permission in the file is checked against and named by.
    ALL_PERMISSIONS,
    "getAllPermissions",
    "GET",
    Api,
    "permissions",
);
route!(
    /// The project's roles by name, each with a URL ending in its id: a grant
    /// names a role by id, the file by name.
    PROJECT_ROLES,
    "getProjectRoles",
    "GET",
    Api,
    "project/{projectIdOrKey}/role",
);
route!(
    /// Groups by part of a name. There is no lookup by exact name that every
    /// account may call, so the exact match is picked out of the answer.
    FIND_GROUPS,
    "findGroups",
    "GET",
    Api,
    "groups/picker",
    "query",
    "exclude",
    "maxResults",
    "userName",
);
route!(
    /// One user by username: a grant stores the user *key*, which is not what
    /// anybody types.
    GET_USER,
    "getUser",
    "GET",
    Api,
    "user",
    "username",
    "key",
    "includeDeleted",
    "expand",
);

route!(
    /// One grant per call: a permission and who holds it.
    CREATE_PERMISSION_GRANT,
    "createPermissionGrant",
    "POST",
    Api,
    "permissionscheme/{schemeId}/permission",
    "expand",
);
route!(
    /// By the grant's own id, which only the snapshot the grant was last seen
    /// in still knows: the file spells a grant as a permission and a holder.
    DELETE_PERMISSION_GRANT,
    "deletePermissionSchemeEntity",
    "DELETE",
    Api,
    "permissionscheme/{schemeId}/permission/{permissionId}",
);

// ---- Project roles ----------------------------------------------------------
//
// A role is instance-wide — Administrators, Developers — and who holds it is
// per project. Holders are named by username, not by user key: a grant and a
// role member spell the same person differently on the wire.

route!(
    /// Every role the instance defines, with its description.
    ALL_ROLES,
    "getProjectRoles",
    "GET",
    Api,
    "role"
);
route!(
    /// One role in one project, with who holds it. Not `PROJECT_ROLE`: one
    /// letter from [`PROJECT_ROLES`] is a typo waiting.
    PROJECT_ROLE_MEMBERS,
    "getProjectRole",
    "GET",
    Api,
    "project/{projectIdOrKey}/role/{id}",
);
route!(CREATE_ROLE, "createProjectRole", "POST", Api, "role");
route!(
    /// Only the members sent are changed: `fullyUpdateProjectRole`, the `PUT`,
    /// would clear a description an edit of the name did not mention.
    UPDATE_ROLE,
    "partialUpdateProjectRole",
    "POST",
    Api,
    "role/{id}",
);
route!(
    /// `swap` hands the role's place in permission schemes and the like to
    /// another role, rather than leaving references to nothing.
    DELETE_ROLE,
    "deleteProjectRole",
    "DELETE",
    Api,
    "role/{id}",
    "swap",
);
route!(
    /// Adds the users and groups the body names; those already there stay.
    ADD_ROLE_ACTORS,
    "addActorUsers",
    "POST",
    Api,
    "project/{projectIdOrKey}/role/{id}",
);
route!(
    /// One user or one group per call.
    DELETE_ROLE_ACTOR,
    "deleteActor",
    "DELETE",
    Api,
    "project/{projectIdOrKey}/role/{id}",
    "user",
    "group",
);

// ---- Screens ----------------------------------------------------------------
//
// A screen's tabs and the fields on them are public REST on both deployments;
// which screen a project uses for what is not, on a Data Center, and is read
// from the project settings page instead (`OUTSIDE_THE_SPEC`).

route!(
    SCREEN_TABS,
    "getAllTabs",
    "GET",
    Api,
    "screens/{screenId}/tabs",
    "projectKey",
);
route!(
    SCREEN_TAB_FIELDS,
    "getAllFields",
    "GET",
    Api,
    "screens/{screenId}/tabs/{tabId}/fields",
    "projectKey",
);
route!(
    /// The fields that could be put on the screen: what an addition is
    /// checked against before anything is sent.
    SCREEN_AVAILABLE_FIELDS,
    "getFieldsToAdd",
    "GET",
    Api,
    "screens/{screenId}/availableFields",
);
route!(
    /// A new tab lands last; its id is in the answer.
    ADD_SCREEN_TAB,
    "addTab",
    "POST",
    Api,
    "screens/{screenId}/tabs"
);
route!(
    RENAME_SCREEN_TAB,
    "renameTab",
    "PUT",
    Api,
    "screens/{screenId}/tabs/{tabId}"
);
route!(
    /// The fields on it go with it: a field to keep is moved off first.
    DELETE_SCREEN_TAB,
    "deleteTab",
    "DELETE",
    Api,
    "screens/{screenId}/tabs/{tabId}"
);
route!(
    /// `pos` counts from 0.
    MOVE_SCREEN_TAB,
    "moveTab",
    "POST",
    Api,
    "screens/{screenId}/tabs/{tabId}/move/{pos}"
);
route!(
    /// A new field lands last on its tab.
    ADD_SCREEN_FIELD,
    "addField",
    "POST",
    Api,
    "screens/{screenId}/tabs/{tabId}/fields"
);
route!(
    REMOVE_SCREEN_FIELD,
    "removeField",
    "DELETE",
    Api,
    "screens/{screenId}/tabs/{tabId}/fields/{id}"
);
route!(
    /// To the top of the tab, or after a field already on it.
    MOVE_SCREEN_FIELD,
    "moveField",
    "POST",
    Api,
    "screens/{screenId}/tabs/{tabId}/fields/{id}/move"
);

// ---- The directory: users and groups ----------------------------------------
//
// What an administrator reads and changes about people and groups. A user is
// named by username here and by account id on Cloud; a group by its name here
// and by its id on Cloud, where names can repeat.

route!(
    /// One page of a group's members. Inactive accounts are asked for: an
    /// administrator looking at a group wants to see who is still in it.
    GROUP_MEMBERS,
    "getUsersFromGroup",
    "GET",
    Api,
    "group/member",
    "groupname",
    "includeInactiveUsers",
    "startAt",
    "maxResults",
);
route!(
    /// Made without a password: `notification` asks Jira to mail the person
    /// a link to set one, which is the only way jired hands out access.
    CREATE_USER,
    "createUser",
    "POST",
    Api,
    "user"
);
route!(
    /// Only the members sent are changed; `active` is how an account is
    /// deactivated, there being no route of its own for it.
    UPDATE_USER,
    "updateUser",
    "PUT",
    Api,
    "user",
    "username",
    "key",
);
route!(
    REMOVE_USER,
    "removeUser",
    "DELETE",
    Api,
    "user",
    "username",
    "key"
);
route!(CREATE_GROUP, "createGroup", "POST", Api, "group");
route!(
    /// `swapGroup` hands the deleted group's place in schemes and comment
    /// visibility to another, rather than leaving references to nothing.
    REMOVE_GROUP,
    "removeGroup",
    "DELETE",
    Api,
    "group",
    "groupname",
    "swapGroup",
);
route!(
    ADD_USER_TO_GROUP,
    "addUserToGroup",
    "POST",
    Api,
    "group/user",
    "groupname",
);
route!(
    REMOVE_USER_FROM_GROUP,
    "removeUserFromGroup",
    "DELETE",
    Api,
    "group/user",
    "groupname",
    "username",
);

route!(
    /// Search is a POST because a JQL naming a few dozen issue keys does not fit in
    /// a query string, and `fetch` builds exactly that.
    SEARCH,
    "searchUsingSearchRequest",
    "POST",
    Api,
    "search"
);

route!(
    GET_ISSUE,
    "getIssue",
    "GET",
    Api,
    "issue/{issueIdOrKey}",
    "fields",
    "expand",
    "properties",
    "updateHistory",
);
route!(
    EDIT_ISSUE,
    "editIssue",
    "PUT",
    Api,
    "issue/{issueIdOrKey}",
    "notifyUsers",
);
route!(
    CREATE_ISSUE,
    "createIssue",
    "POST",
    Api,
    "issue",
    "updateHistory"
);

route!(
    /// The fields an issue's edit screen carries, which is not the same as the
    /// fields the issue has.
    EDIT_META,
    "getEditIssueMeta",
    "GET",
    Api,
    "issue/{issueIdOrKey}/editmeta",
);
route!(
    CREATE_META_TYPES,
    "getCreateIssueMetaProjectIssueTypes",
    "GET",
    Api,
    "issue/createmeta/{projectIdOrKey}/issuetypes",
    "startAt",
    "maxResults",
);
route!(
    CREATE_META_FIELDS,
    "getCreateIssueMetaFields",
    "GET",
    Api,
    "issue/createmeta/{projectIdOrKey}/issuetypes/{issueTypeId}",
    "startAt",
    "maxResults",
);

route!(
    /// Assigning has a route of its own, and it is not the field edit: an assignee
    /// missing from the edit screen is still assignable through this one.
    ASSIGN,
    "assign",
    "PUT",
    Api,
    "issue/{issueIdOrKey}/assignee"
);

route!(
    /// `expand` is not declared here — see the module doc and the contract test's
    /// allowlist — but `expand=transitions.fields` is what carries which fields a
    /// transition demands, and the server honours it.
    TRANSITIONS,
    "getTransitions",
    "GET",
    Api,
    "issue/{issueIdOrKey}/transitions",
    "transitionId",
    "expand",
);
route!(
    DO_TRANSITION,
    "doTransition",
    "POST",
    Api,
    "issue/{issueIdOrKey}/transitions",
);

route!(
    GET_COMMENTS,
    "getComments",
    "GET",
    Api,
    "issue/{issueIdOrKey}/comment",
    "startAt",
    "maxResults",
    "orderBy",
    "expand",
);
route!(
    ADD_COMMENT,
    "addComment",
    "POST",
    Api,
    "issue/{issueIdOrKey}/comment",
    "expand",
);
route!(
    UPDATE_COMMENT,
    "updateComment",
    "PUT",
    Api,
    "issue/{issueIdOrKey}/comment/{id}",
    "expand",
);
route!(
    DELETE_COMMENT,
    "deleteComment",
    "DELETE",
    Api,
    "issue/{issueIdOrKey}/comment/{id}",
);

route!(
    /// Data Center declares no paging on this one and answers with every worklog,
    /// which is why the Data Center client asks once and Cloud's loops.
    GET_WORKLOGS,
    "getIssueWorklog",
    "GET",
    Api,
    "issue/{issueIdOrKey}/worklog",
);
route!(
    ADD_WORKLOG,
    "addWorklog",
    "POST",
    Api,
    "issue/{issueIdOrKey}/worklog",
    "adjustEstimate",
    "newEstimate",
    "reduceBy",
);
route!(
    UPDATE_WORKLOG,
    "updateWorklog",
    "PUT",
    Api,
    "issue/{issueIdOrKey}/worklog/{id}",
    "adjustEstimate",
    "newEstimate",
);
route!(
    DELETE_WORKLOG,
    "deleteWorklog",
    "DELETE",
    Api,
    "issue/{issueIdOrKey}/worklog/{id}",
    "adjustEstimate",
    "newEstimate",
    "increaseBy",
);

route!(
    /// The instance's link types, asked for once per push and only when a
    /// `links:` line changed: the directed descriptions a file spells a link
    /// with are per instance, not a fixed vocabulary.
    ISSUE_LINK_TYPES,
    "getIssueLinkTypes",
    "GET",
    Api,
    "issueLinkType",
);
route!(CREATE_ISSUE_LINK, "linkIssues", "POST", Api, "issueLink");
route!(
    /// By the link's own id — the one each `issuelinks` entry carries — which
    /// is why deleting needs the snapshot the link was last seen in.
    DELETE_ISSUE_LINK,
    "deleteIssueLink",
    "DELETE",
    Api,
    "issueLink/{linkId}",
);
route!(
    /// An issue's web links: a resource of their own rather than a field of the
    /// issue, so the reads that need them ask for them separately.
    REMOTE_LINKS,
    "getRemoteIssueLinks",
    "GET",
    Api,
    "issue/{issueIdOrKey}/remotelink",
);
route!(
    CREATE_REMOTE_LINK,
    "createOrUpdateRemoteIssueLink",
    "POST",
    Api,
    "issue/{issueIdOrKey}/remotelink",
);
route!(
    /// By the link's own id, which only the snapshot the link was last seen in
    /// still knows: the file spells a web link as its URL.
    DELETE_REMOTE_LINK,
    "deleteRemoteIssueLinkById",
    "DELETE",
    Api,
    "issue/{issueIdOrKey}/remotelink/{linkId}",
);

route!(
    /// Write one of an issue's entity properties: a JSON document an app keeps
    /// beside the issue rather than in a field. Smart Checklist's own storage on
    /// Data Center, and the one route to a checklist that does not depend on
    /// the field being on the issue's edit screen.
    SET_ISSUE_PROPERTY,
    "setProperty",
    "PUT",
    Api,
    "issue/{issueIdOrKey}/properties/{propertyKey}",
);

route!(
    ADD_ATTACHMENT,
    "addAttachment",
    "POST",
    Api,
    "issue/{issueIdOrKey}/attachments",
);

route!(
    /// Adding a watcher is a POST whose whole body is the user's identifier as
    /// a bare JSON string — `"jane"` on Data Center, an account id on Cloud.
    ADD_WATCHER,
    "addWatcher",
    "POST",
    Api,
    "issue/{issueIdOrKey}/watchers",
);
route!(
    /// Removing one names the user in the query string, and this is where the
    /// two deployments part: Data Center declares `username`, Cloud takes
    /// `accountId` — see [`crate::api::cloud::REMOVE_WATCHER`].
    REMOVE_WATCHER,
    "removeWatcher",
    "DELETE",
    Api,
    "issue/{issueIdOrKey}/watchers",
    "username",
);

route!(
    FIND_USERS,
    "findUsers",
    "GET",
    Api,
    "user/search",
    "username",
    "startAt",
    "maxResults",
    "includeActive",
    "includeInactive",
);
route!(
    /// Who can be assigned this issue, which is a smaller set than who exists.
    FIND_ASSIGNABLE_USERS,
    "findAssignableUsers",
    "GET",
    Api,
    "user/assignable/search",
    "username",
    "project",
    "issueKey",
    "maxResults",
    "actionDescriptorId",
);

// ---- The Agile API -------------------------------------------------------

route!(
    BOARDS,
    "getAllBoards",
    "GET",
    Agile,
    "board",
    "startAt",
    "maxResults",
    "type",
    "name",
    "projectKeyOrId",
);
route!(
    BOARD_CONFIGURATION,
    "getConfiguration",
    "GET",
    Agile,
    "board/{boardId}/configuration",
);
route!(
    BOARD_PROJECTS,
    "getProjects",
    "GET",
    Agile,
    "board/{boardId}/project",
    "startAt",
    "maxResults",
);
route!(
    BOARD_SPRINTS,
    "getAllSprints",
    "GET",
    Agile,
    "board/{boardId}/sprint",
    "startAt",
    "maxResults",
    "state",
);
route!(CREATE_SPRINT, "createSprint", "POST", Agile, "sprint");
route!(GET_SPRINT, "getSprint", "GET", Agile, "sprint/{sprintId}");
route!(
    /// Starting, closing, renaming and re-goaling a sprint are all this one
    /// call: the endpoint merges, so what is not sent is what the sprint keeps.
    /// `PUT updateSprint` beside it replaces instead, which would silently drop
    /// the fields a caller did not know to resend.
    UPDATE_SPRINT,
    "partiallyUpdateSprint",
    "POST",
    Agile,
    "sprint/{sprintId}",
);
route!(
    /// Moving an issue into a sprint is a board call, not a field edit: the Sprint
    /// field is read-only on most instances.
    SPRINT_ISSUES,
    "moveIssuesToSprint",
    "POST",
    Agile,
    "sprint/{sprintId}/issue",
);
route!(
    BACKLOG_ISSUES,
    "moveIssuesToBacklog",
    "POST",
    Agile,
    "backlog/issue",
);

/// Every route above, for the contract test to check and for a reader to count.
pub const ALL: &[&Route] = &[
    &SERVER_INFO,
    &MYSELF,
    &MY_PERMISSIONS,
    &FIELDS,
    &PROJECTS,
    &GET_PROJECT,
    &ISSUE_TYPES,
    &STATUSES,
    &PROJECT_STATUSES,
    &PRIORITIES,
    &RESOLUTIONS,
    &PROJECT_VERSIONS,
    &CREATE_VERSION,
    &GET_VERSION,
    &UPDATE_VERSION,
    &CREATE_FILTER,
    &GET_FILTER,
    &EDIT_FILTER,
    &DELETE_FILTER,
    &FAVOURITE_FILTERS,
    &ADD_FILTER_SHARE,
    &DELETE_FILTER_SHARE,
    &PROJECT_PERMISSION_SCHEME,
    &PERMISSION_SCHEMES,
    &PERMISSION_SCHEME,
    &CREATE_PERMISSION_SCHEME,
    &UPDATE_PERMISSION_SCHEME,
    &DELETE_PERMISSION_SCHEME,
    &ASSIGN_PERMISSION_SCHEME,
    &ALL_PERMISSIONS,
    &PROJECT_ROLES,
    &FIND_GROUPS,
    &GET_USER,
    &CREATE_PERMISSION_GRANT,
    &DELETE_PERMISSION_GRANT,
    &ALL_ROLES,
    &PROJECT_ROLE_MEMBERS,
    &CREATE_ROLE,
    &UPDATE_ROLE,
    &DELETE_ROLE,
    &ADD_ROLE_ACTORS,
    &DELETE_ROLE_ACTOR,
    &SCREEN_TABS,
    &SCREEN_TAB_FIELDS,
    &SCREEN_AVAILABLE_FIELDS,
    &ADD_SCREEN_TAB,
    &RENAME_SCREEN_TAB,
    &DELETE_SCREEN_TAB,
    &MOVE_SCREEN_TAB,
    &ADD_SCREEN_FIELD,
    &REMOVE_SCREEN_FIELD,
    &MOVE_SCREEN_FIELD,
    &GROUP_MEMBERS,
    &CREATE_USER,
    &UPDATE_USER,
    &REMOVE_USER,
    &CREATE_GROUP,
    &REMOVE_GROUP,
    &ADD_USER_TO_GROUP,
    &REMOVE_USER_FROM_GROUP,
    &SEARCH,
    &GET_ISSUE,
    &EDIT_ISSUE,
    &CREATE_ISSUE,
    &EDIT_META,
    &CREATE_META_TYPES,
    &CREATE_META_FIELDS,
    &ASSIGN,
    &TRANSITIONS,
    &DO_TRANSITION,
    &GET_COMMENTS,
    &ADD_COMMENT,
    &UPDATE_COMMENT,
    &DELETE_COMMENT,
    &GET_WORKLOGS,
    &ADD_WORKLOG,
    &UPDATE_WORKLOG,
    &DELETE_WORKLOG,
    &ISSUE_LINK_TYPES,
    &CREATE_ISSUE_LINK,
    &DELETE_ISSUE_LINK,
    &REMOTE_LINKS,
    &CREATE_REMOTE_LINK,
    &DELETE_REMOTE_LINK,
    &SET_ISSUE_PROPERTY,
    &ADD_ATTACHMENT,
    &ADD_WATCHER,
    &REMOVE_WATCHER,
    &FIND_USERS,
    &FIND_ASSIGNABLE_USERS,
    &BOARDS,
    &BOARD_CONFIGURATION,
    &BOARD_PROJECTS,
    &BOARD_SPRINTS,
    &CREATE_SPRINT,
    &GET_SPRINT,
    &UPDATE_SPRINT,
    &SPRINT_ISSUES,
    &BACKLOG_ISSUES,
];

/// What jired reaches that is not in the REST API, and why each one is.
///
/// Listed here rather than only in the code that calls them, so that a reader
/// comparing this table against the server's description finds the exceptions
/// in the same place as the rule. The contract test asserts none of these is
/// a route — if Atlassian ever gives one a REST equivalent, that test is where
/// the news arrives.
pub const OUTSIDE_THE_SPEC: &[(&str, &str)] = &[
    (
        "/secure/MoveSubTaskParent!default.jspa",
        "re-parenting a sub-task: a web action, because REST has never offered \
         one (JRASERVER-68763)",
    ),
    (
        "/secure/attachment/",
        "attachment bytes: the payload's own `content` URL, since \
         `GET attachment/{id}` returns metadata only",
    ),
    (
        "/plugins/servlet/project-config/",
        "which screens a project uses: the project settings page, since no REST \
         route says",
    ),
    (
        "/rest/api/2/application.wadl",
        "the description itself: an extended resource the simplified WADL \
         Jersey serves by default leaves out",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_substitutes_and_encodes_its_arguments() {
        assert_eq!(
            GET_ISSUE.url(
                "/rest/api/2",
                &[("issueIdOrKey", "DC-77")],
                &[("fields", "*all")]
            ),
            "/rest/api/2/issue/DC-77?fields=*all"
        );
        assert_eq!(
            UPDATE_COMMENT.url(
                "/rest/api/2",
                &[("issueIdOrKey", "DC-77"), ("id", "10500")],
                &[],
            ),
            "/rest/api/2/issue/DC-77/comment/10500"
        );
        // Several parameters keep the order they were given, because the tests
        // that pin these URLs read them as strings.
        assert_eq!(
            BOARD_SPRINTS.url(
                "/rest/agile/1.0",
                &[("boardId", "12")],
                &[("startAt", "0"), ("maxResults", "50")],
            ),
            "/rest/agile/1.0/board/12/sprint?startAt=0&maxResults=50"
        );
        // A key is whatever an administrator made it, and a JQL is whatever the
        // user typed; neither may end the path early or start a parameter.
        assert_eq!(
            GET_ISSUE.url("/rest/api/2", &[("issueIdOrKey", "A B/C")], &[]),
            "/rest/api/2/issue/A%20B%2FC"
        );
        assert_eq!(
            FIND_USERS.url("/rest/api/2", &[], &[("username", "a&b=c")]),
            "/rest/api/2/user/search?username=a%26b%3Dc"
        );
    }

    #[test]
    #[should_panic(expected = "the server does not declare")]
    fn an_undeclared_query_parameter_is_a_programming_error() {
        // `getIssue` takes `fields`; `field` is the mistake this catches.
        GET_ISSUE.url(
            "/rest/api/2",
            &[("issueIdOrKey", "DC-77")],
            &[("field", "*all")],
        );
    }

    #[test]
    #[should_panic(expected = "no argument for")]
    fn a_missing_path_argument_is_a_programming_error() {
        GET_ISSUE.url("/rest/api/2", &[], &[]);
    }

    /// A route nothing lists is a route the contract never checks, which is the
    /// one way this table could quietly stop describing what jired sends.
    #[test]
    fn every_route_is_in_the_table() {
        let listed: Vec<&str> = ALL.iter().map(|r| r.id).collect();
        for id in [
            "getServerInfo",
            "getUser",
            "getPermissions",
            "getFields",
            "getAllProjects",
            "getProject",
            "getIssueAllTypes",
            "getStatuses",
            "getAllStatuses",
            "getPriorities",
            "getResolutions",
            "getProjectVersions",
            "createVersion",
            "getVersion",
            "updateVersion",
            "createFilter",
            "getFilter",
            "editFilter",
            "deleteFilter",
            "getFavouriteFilters",
            "addSharePermission",
            "deleteSharePermission",
            "getAssignedPermissionScheme",
            "getPermissionSchemes",
            "getPermissionScheme",
            "createPermissionScheme",
            "updatePermissionScheme",
            "deletePermissionScheme",
            "assignPermissionScheme",
            "getAllPermissions",
            "getProjectRoles",
            "findGroups",
            "createPermissionGrant",
            "deletePermissionSchemeEntity",
            "getProjectRole",
            "createProjectRole",
            "partialUpdateProjectRole",
            "deleteProjectRole",
            "addActorUsers",
            "deleteActor",
            "getAllTabs",
            "getAllFields",
            "getFieldsToAdd",
            "addTab",
            "renameTab",
            "deleteTab",
            "moveTab",
            "addField",
            "removeField",
            "moveField",
            "getUsersFromGroup",
            "createUser",
            "updateUser",
            "removeUser",
            "createGroup",
            "removeGroup",
            "addUserToGroup",
            "removeUserFromGroup",
            "searchUsingSearchRequest",
            "getIssue",
            "editIssue",
            "createIssue",
            "getEditIssueMeta",
            "getCreateIssueMetaProjectIssueTypes",
            "getCreateIssueMetaFields",
            "assign",
            "getTransitions",
            "doTransition",
            "getComments",
            "addComment",
            "updateComment",
            "deleteComment",
            "getIssueWorklog",
            "addWorklog",
            "updateWorklog",
            "deleteWorklog",
            "getIssueLinkTypes",
            "linkIssues",
            "deleteIssueLink",
            "getRemoteIssueLinks",
            "createOrUpdateRemoteIssueLink",
            "deleteRemoteIssueLinkById",
            "setProperty",
            "addAttachment",
            "addWatcher",
            "removeWatcher",
            "findUsers",
            "findAssignableUsers",
            "getAllBoards",
            "getConfiguration",
            "getProjects",
            "getAllSprints",
            "createSprint",
            "getSprint",
            "partiallyUpdateSprint",
            "moveIssuesToSprint",
            "moveIssuesToBacklog",
        ] {
            assert!(listed.contains(&id), "{id} is missing from ALL");
        }
        assert_eq!(ALL.len(), 99, "a route was added without a test naming it");

        // `getIssue` is a method id in both modules, so nothing may key on the
        // id alone — the contract test keys on (method, path).
        assert_eq!(
            ALL.iter().filter(|r| r.module == Module::Agile).count(),
            9,
            "the Agile routes: boards, configuration, projects, sprints, \
             create, get one, update one, sprint issues, backlog issues"
        );
    }
}
