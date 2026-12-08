//! Deployment-neutral shapes the sync engine works with.
//!
//! Every timestamp is normalized to UTC on ingest (decision D22) so diffs are
//! stable regardless of the server's timezone. UTC is what jired *keeps*;
//! [`format_local`] is what it *shows*, and the two must not be confused —
//! a record that moves with whoever reads it is not a record.

use crate::api::Markup;
pub use crate::value::{
    format_local, format_local_iso, format_timestamp, jql_timestamp, names_a_zone,
    parse_local_timestamp, parse_timestamp, UserRef,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Myself {
    pub account_id: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ServerInfo {
    pub deployment: Option<crate::api::Deployment>,
    pub version: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub project_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub board_type: String,
    #[serde(default)]
    pub project_key: Option<String>,
}

/// Where a sprint is in its life, as the agile API spells it.
///
/// Compared without regard to case: Data Center has spelled it `ACTIVE` in
/// places, and a comparison against `"active"` that a server's spelling can
/// slip past is how a closed sprint ends up offered as an open one. A state
/// no one has seen yet is kept as it came, so it still round-trips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SprintState {
    Future,
    Active,
    Closed,
    Other(String),
}

impl SprintState {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "future" => Self::Future,
            "active" => Self::Active,
            "closed" => Self::Closed,
            _ => Self::Other(s.to_string()),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Future => "future",
            Self::Active => "active",
            Self::Closed => "closed",
            Self::Other(s) => s,
        }
    }

    /// Where the state puts a sprint in a list: the running one first, then
    /// the ones to come, then the finished — the order someone choosing a
    /// sprint wants, and what a name shared by several resolves to.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Active => 0,
            Self::Future => 1,
            Self::Closed | Self::Other(_) => 2,
        }
    }

    pub fn is_closed(&self) -> bool {
        *self == Self::Closed
    }
}

/// No state at all: what a sprint built in a test or read from an empty column
/// has, and what the plain string these replaced defaulted to.
impl Default for SprintState {
    fn default() -> Self {
        Self::Other(String::new())
    }
}

impl From<&str> for SprintState {
    fn from(s: &str) -> Self {
        Self::parse(s)
    }
}

impl std::fmt::Display for SprintState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for SprintState {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SprintState {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::parse(&String::deserialize(d)?))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sprint {
    pub id: String,
    pub name: String,
    pub state: SprintState,
    #[serde(default)]
    pub board_id: Option<String>,
    #[serde(default)]
    pub start_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub end_date: Option<DateTime<Utc>>,
    /// What the team said the sprint is for. Optional on every instance.
    #[serde(default)]
    pub goal: Option<String>,
}

/// A sprint on its way to the server.
///
/// There is no state here: Jira decides it, and a sprint that has just been
/// created is always `future` until someone starts it.
#[derive(Debug, Clone, Default)]
pub struct SprintInput {
    pub name: String,
    /// The board the sprint belongs to, which the agile API calls its origin.
    pub board_id: String,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    pub goal: Option<String>,
}

impl SprintInput {
    /// The request body a sprint creation sends, on either deployment.
    pub fn to_body(&self) -> serde_json::Value {
        // `originBoardId` is a number on the wire. A board id that is not one
        // is not something jired can invent, so it goes out as written and the
        // server says what it makes of it.
        let board: serde_json::Value = match self.board_id.parse::<i64>() {
            Ok(n) => n.into(),
            Err(_) => self.board_id.clone().into(),
        };
        let mut body = serde_json::json!({
            "name": self.name,
            "originBoardId": board,
        });
        if let Some(start) = &self.start {
            body["startDate"] = serde_json::json!(format_timestamp(start));
        }
        if let Some(end) = &self.end {
            body["endDate"] = serde_json::json!(format_timestamp(end));
        }
        if let Some(goal) = self.goal.as_deref().filter(|g| !g.trim().is_empty()) {
            body["goal"] = serde_json::json!(goal);
        }
        body
    }
}

/// A change to a sprint that already exists.
///
/// Every field is optional because the endpoint behind it merges: what is not
/// sent is what the sprint keeps. That is also why clearing a goal is
/// `Some(String::new())` and leaving it alone is `None` — the two are different
/// requests, and only the caller knows which was meant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SprintUpdate {
    pub name: Option<String>,
    pub goal: Option<String>,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    /// `Active` to start the sprint, `Closed` to finish it.
    pub state: Option<SprintState>,
}

impl SprintUpdate {
    /// Nothing to send. A caller that has this has been given no flags at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The request body, carrying only the fields that were actually set.
    pub fn to_body(&self) -> serde_json::Value {
        // A map built in order rather than `json!` with nulls stripped: an
        // absent key and a null are different to this endpoint, and `null` on
        // `goal` is how a sprint loses one by accident.
        let mut body = serde_json::Map::new();
        if let Some(name) = &self.name {
            body.insert("name".into(), serde_json::json!(name));
        }
        if let Some(goal) = &self.goal {
            body.insert("goal".into(), serde_json::json!(goal));
        }
        if let Some(start) = &self.start {
            body.insert(
                "startDate".into(),
                serde_json::json!(format_timestamp(start)),
            );
        }
        if let Some(end) = &self.end {
            body.insert("endDate".into(), serde_json::json!(format_timestamp(end)));
        }
        if let Some(state) = &self.state {
            body.insert("state".into(), serde_json::json!(state));
        }
        serde_json::Value::Object(body)
    }
}

/// A project version — the thing `fix_versions:` and `affects_versions:` name.
///
/// Its dates are days, not instants: Jira stores a version's start and release
/// as a calendar date with no time and no zone, and turning one into a
/// timestamp would invent an hour the server does not have and a zone that
/// moves the day for whoever reads it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Version {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub released: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub release_date: Option<NaiveDate>,
}

impl Version {
    /// The one word a listing shows. Archived wins over released because it is
    /// the one that changes what can be done with the version: Jira hides an
    /// archived one from every picker, released or not.
    pub fn state(&self) -> &'static str {
        if self.archived {
            "archived"
        } else if self.released {
            "released"
        } else {
            "unreleased"
        }
    }
}

/// A version on its way to the server.
#[derive(Debug, Clone, Default)]
pub struct VersionInput {
    pub name: String,
    pub project_id: String,
    pub description: Option<String>,
    pub start: Option<NaiveDate>,
    pub release: Option<NaiveDate>,
}

impl VersionInput {
    /// The request body a version creation sends, on either deployment.
    pub fn to_body(&self) -> serde_json::Value {
        // A number on the wire, as `originBoardId` is for a sprint, and passed
        // through as written when it is not one.
        let project: serde_json::Value = match self.project_id.parse::<i64>() {
            Ok(n) => n.into(),
            Err(_) => self.project_id.clone().into(),
        };
        let mut body = serde_json::json!({ "name": self.name, "projectId": project });
        if let Some(text) = self.description.as_deref().filter(|d| !d.trim().is_empty()) {
            body["description"] = serde_json::json!(text);
        }
        if let Some(start) = &self.start {
            body["startDate"] = serde_json::json!(format_day(start));
        }
        if let Some(release) = &self.release {
            body["releaseDate"] = serde_json::json!(format_day(release));
        }
        body
    }
}

/// A change to a version that already exists.
///
/// The endpoint merges, as the sprint one does, so every field is optional and
/// only what was set is sent: `description: Some("")` clears it and `None`
/// leaves it alone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VersionUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub start: Option<NaiveDate>,
    pub release: Option<NaiveDate>,
    pub released: Option<bool>,
    pub archived: Option<bool>,
}

impl VersionUpdate {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn to_body(&self) -> serde_json::Value {
        let mut body = serde_json::Map::new();
        if let Some(name) = &self.name {
            body.insert("name".into(), serde_json::json!(name));
        }
        if let Some(text) = &self.description {
            body.insert("description".into(), serde_json::json!(text));
        }
        if let Some(start) = &self.start {
            body.insert("startDate".into(), serde_json::json!(format_day(start)));
        }
        if let Some(release) = &self.release {
            body.insert("releaseDate".into(), serde_json::json!(format_day(release)));
        }
        if let Some(released) = self.released {
            body.insert("released".into(), serde_json::json!(released));
        }
        if let Some(archived) = self.archived {
            body.insert("archived".into(), serde_json::json!(archived));
        }
        serde_json::Value::Object(body)
    }
}

/// A saved filter: a name, a JQL, and who else can run it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Filter {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub owner: Option<UserRef>,
    #[serde(default)]
    pub jql: String,
    /// Whether the account jired runs as has it starred — not the owner.
    #[serde(default)]
    pub favourite: bool,
    #[serde(default)]
    pub share_permissions: Vec<SharePermission>,
}

/// One way a filter is shared.
///
/// `spec` is the same spelling `--share` takes, so what `filter show` prints
/// can be handed back to `filter share --remove` as it stands.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharePermission {
    #[serde(default)]
    pub id: Option<String>,
    /// `project`, `project_role`, `group`, `user`, `authenticated`, `global`.
    #[serde(rename = "type")]
    pub kind: String,
    pub spec: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub user: Option<UserRef>,
}

/// A filter on its way to the server.
#[derive(Debug, Clone, Default)]
pub struct FilterInput {
    pub name: String,
    pub jql: String,
    pub description: Option<String>,
    pub favourite: bool,
}

/// A change to a filter that already exists: `None` leaves a field alone, and
/// `description: Some("")` clears it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilterUpdate {
    pub name: Option<String>,
    pub jql: Option<String>,
    pub description: Option<String>,
    pub favourite: Option<bool>,
}

impl FilterUpdate {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Who a share is for, resolved to the ids the server takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareInput {
    /// The project's id, and its key for saying so.
    Project {
        id: String,
        key: String,
    },
    Group(String),
    /// The account id on Cloud, the username on Data Center.
    User(String),
    Authenticated,
    Global,
}

impl ShareInput {
    /// The `--share` spelling, compared against [`SharePermission::spec`] to
    /// tell a share the filter already has from a new one.
    pub fn spec(&self) -> String {
        match self {
            ShareInput::Project { key, .. } => format!("project:{key}"),
            ShareInput::Group(group) => format!("group:{group}"),
            ShareInput::User(user) => format!("user:{user}"),
            ShareInput::Authenticated => "authenticated".to_string(),
            ShareInput::Global => "global".to_string(),
        }
    }
}

/// Which filters a listing asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterListing<'a> {
    Favourites,
    /// Owned by this account id.
    Owned(&'a str),
    /// Named this, without regard to case, whoever owns them.
    Named(&'a str),
}

/// The permission scheme a project is assigned: which holders each project
/// permission is granted to.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionScheme {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub grants: Vec<PermissionGrant>,
    /// The payload as the server sent it: what the snapshot keeps, so a later
    /// version of jired can read more out of it than this one did.
    pub raw: serde_json::Value,
}

/// A scheme as the list names it: without its grants.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SchemeSummary {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

/// One permission granted to one holder, under the id the server gave it —
/// the id a revoke has to name.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionGrant {
    pub id: String,
    pub permission: String,
    pub holder: PermissionHolder,
}

/// Who a grant is for, as the server describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionHolder {
    /// The server's `type`, verbatim: one jired has never heard of round-trips.
    pub kind: String,
    /// As the wire has it: a role's id, a user's key, a group's name.
    pub parameter: Option<String>,
    /// What a person calls it, where that is not `parameter`: the role's name,
    /// the username. The file spells a holder by this.
    pub name: Option<String>,
    /// For a comment beside the holder only: a user's display name, a custom
    /// field's name.
    pub label: Option<String>,
}

impl PermissionHolder {
    /// The file's spelling: `kind`, or `kind:<name, else parameter>`.
    pub fn spelling(&self) -> String {
        match self.name.as_deref().or(self.parameter.as_deref()) {
            Some(p) if !p.is_empty() => format!("{}:{p}", self.kind),
            _ => self.kind.clone(),
        }
    }
}

/// One permission the instance defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionDef {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// A project permission, which a scheme grants; `false` for a global one,
    /// which no scheme can.
    pub project: bool,
}

/// A project role: what a `projectRole` holder names by id on the wire.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRole {
    pub id: String,
    pub name: String,
    /// What the instance's role listing says it is for; a project's listing,
    /// which names roles by URL, says nothing.
    pub description: Option<String>,
}

/// Who holds one role in one project.
#[derive(Debug, Clone, PartialEq)]
pub struct RoleMembers {
    pub role: ProjectRole,
    pub members: Vec<RoleMember>,
    /// The payload as the server sent it: what the snapshot keeps.
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoleMemberKind {
    User,
    Group,
}

/// One holder of a role in a project.
#[derive(Debug, Clone, PartialEq)]
pub struct RoleMember {
    pub kind: RoleMemberKind,
    /// What the file spells them by: a username or an account id; a group's
    /// name.
    pub name: String,
    /// Cloud's group id, when the payload carries it.
    pub group_id: Option<String>,
    /// A user's display name, for the comment beside them.
    pub label: Option<String>,
}

impl RoleMember {
    /// `user:jane`, `group:dc-ops` — the spelling `permission-scheme.toml` uses
    /// for the same people.
    pub fn spelling(&self) -> String {
        match self.kind {
            RoleMemberKind::User => format!("user:{}", self.name),
            RoleMemberKind::Group => format!("group:{}", self.name),
        }
    }
}

/// A group, with the id Cloud also names it by.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRef {
    pub name: String,
    pub id: Option<String>,
}

/// The two global permissions that make an account an administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GlobalPermissions {
    /// *Administer Jira*.
    pub administer: bool,
    /// *System administrators*: the one that can import a workflow's XML.
    pub system_admin: bool,
}

impl GlobalPermissions {
    /// `system`, `jira` or `none`, as `whoami --json` says it.
    pub fn administers(self) -> &'static str {
        match (self.system_admin, self.administer) {
            (true, _) => "system",
            (false, true) => "jira",
            _ => "none",
        }
    }
}

/// What the server's web pages make of the stored credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebAccess {
    /// Whether a second page request is still in the session the first one
    /// was given. A server that answers each with a new session holds no
    /// state for this credential: no wizard and no admin form can work.
    pub keeps_session: bool,
    /// What an admin page did, when one was asked for.
    pub admin_page: Option<AdminPage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminPage {
    /// It answered with itself.
    Open,
    /// It asked for secure administrator access (WebSudo).
    WebSudo,
    /// It sent the request to a login or session-timeout page.
    Bounced,
}

/// Something the server names by an id and a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedId {
    pub id: String,
    pub name: String,
}

/// One screen scheme a project uses: which issue types it serves, and the
/// screen it gives each operation, by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenSchemeUse {
    pub id: String,
    pub name: String,
    pub default: bool,
    pub issue_types: Vec<String>,
    pub create: String,
    pub edit: String,
    pub view: String,
}

/// Which screens a project uses, for which issue types and operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenWiring {
    /// The issue type screen scheme.
    pub scheme: NamedId,
    pub screen_schemes: Vec<ScreenSchemeUse>,
    /// Screen id → name, for every screen the schemes reach.
    pub screen_names: BTreeMap<String, String>,
}

/// One screen: its tabs in order, each with its fields in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub tabs: Vec<ScreenTab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenTab {
    pub id: String,
    pub name: String,
    pub fields: Vec<ScreenField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenField {
    pub id: String,
    pub name: Option<String>,
}

/// Everything about a project's screens a pull writes: the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectScreens {
    pub scheme: NamedId,
    pub screen_schemes: Vec<ScreenSchemeUse>,
    pub screens: Vec<Screen>,
}

/// One user as the directory holds them.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectoryUser {
    /// What the deployment names a person by: a username, or an account id.
    pub id: String,
    /// Data Center's user key (`JIRAUSER10101`); Cloud has none.
    pub key: Option<String>,
    pub display_name: String,
    pub email: Option<String>,
    pub active: bool,
    /// Filled only by a lookup of one user, which is the one read that says.
    pub groups: Vec<String>,
    pub application_roles: Vec<String>,
}

/// A user to be made. On Cloud this is an invitation, which carries the e-mail
/// address and nothing else: the person names themselves when they accept.
#[derive(Debug, Clone, PartialEq)]
pub struct NewUser {
    /// Data Center only.
    pub username: Option<String>,
    pub display_name: String,
    pub email: String,
    /// Ask Jira to send its own "set your password" mail.
    pub notify: bool,
}

/// A change to a user: only what is `Some` is sent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserUpdate {
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub active: Option<bool>,
}

impl UserUpdate {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// One page of a group's members, and how many there are in all.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupPage {
    pub members: Vec<DirectoryUser>,
    pub total: usize,
}

/// A user as a `user` holder needs them.
#[derive(Debug, Clone, PartialEq)]
pub struct HolderUser {
    /// What the file names them by: the username on Data Center, the account
    /// id on Cloud.
    pub id: String,
    /// Data Center's user key, which is what a grant stores; `None` on Cloud.
    pub key: Option<String>,
    pub display_name: Option<String>,
}

/// A grant on its way to the server: the holder as the wire spells it, its
/// role an id and its user a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantInput {
    pub permission: String,
    pub kind: String,
    pub parameter: Option<String>,
    /// Cloud's other name for a holder — a group's id — which it prefers to
    /// the name in `parameter`.
    pub value: Option<String>,
}

/// A day as Jira writes a version's dates: `2026-10-29`.
pub fn format_day(day: &NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// A day out of a version payload or off the command line.
///
/// Only the date is read: a payload's `2026-10-29` and a typed `2026-10-29` are
/// the same day, and a timestamp's time of day is dropped rather than letting a
/// zone move the date.
pub fn parse_day(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    let head = text.get(..10).unwrap_or(text);
    NaiveDate::parse_from_str(head, "%Y-%m-%d").ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardColumn {
    pub name: String,
    /// Status ids mapped onto this column.
    pub status_ids: Vec<String>,
}

/// Rich text in whichever markup the server uses.
#[derive(Debug, Clone, PartialEq)]
pub enum RichText {
    Adf(serde_json::Value),
    Wiki(String),
    Empty,
}

impl RichText {
    pub fn markup(&self) -> Option<Markup> {
        match self {
            RichText::Adf(_) => Some(Markup::Adf),
            RichText::Wiki(_) => Some(Markup::Wiki),
            RichText::Empty => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            RichText::Empty => true,
            RichText::Wiki(s) => s.trim().is_empty(),
            RichText::Adf(v) => v
                .get("content")
                .and_then(|c| c.as_array())
                .is_none_or(|a| a.is_empty()),
        }
    }

    /// Serialized form stored in `state.db` and compared for change detection.
    pub fn to_storage(&self) -> String {
        match self {
            RichText::Adf(v) => v.to_string(),
            RichText::Wiki(s) => s.clone(),
            RichText::Empty => String::new(),
        }
    }

    pub fn from_storage(markup: Markup, raw: &str) -> Self {
        if raw.is_empty() {
            return RichText::Empty;
        }
        match markup {
            Markup::Adf => serde_json::from_str(raw)
                .map(RichText::Adf)
                .unwrap_or(RichText::Empty),
            Markup::Wiki => RichText::Wiki(raw.to_string()),
        }
    }

    /// The value to send in a field payload for this markup.
    pub fn to_field_value(&self) -> serde_json::Value {
        match self {
            RichText::Adf(v) => v.clone(),
            RichText::Wiki(s) => serde_json::Value::String(s.clone()),
            RichText::Empty => serde_json::Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IssueLink {
    /// Outward or inward description, e.g. `blocks` / `is blocked by`.
    pub link_type: String,
    pub other_key: String,
}

/// One of the instance's link types, with both directed descriptions.
///
/// A file spells a link by a description — `is blocked by` — and the create
/// call wants the type's registered name plus which side each issue is on;
/// this is the table that turns one into the other.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IssueLinkType {
    pub id: String,
    /// The registered name — `Blocks` — which is what the create call names.
    pub name: String,
    /// How the link reads on the issue at the outward end: `is blocked by`.
    pub inward: String,
    /// How it reads on the issue at the inward end: `blocks`.
    pub outward: String,
}

/// One of the instance's issue types: what a file's `type:` names.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IssueType {
    pub id: String,
    pub name: String,
    pub subtask: bool,
    /// Cloud's place in the hierarchy — 1 an epic, 0 a standard type, -1 a
    /// sub-task. Data Center has no such number.
    pub hierarchy_level: Option<i64>,
    /// The id of the team-managed project a Cloud type belongs to; `None` for
    /// a type any project's scheme may use.
    pub scope_project: Option<String>,
    pub description: Option<String>,
}

/// One workflow status, and the category every board and `list --category`
/// reads it by.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Status {
    pub id: String,
    pub name: String,
    /// `new`, `indeterminate` or `done` — the keys `list --category` takes —
    /// or `undefined` for a status the administrator left without one.
    pub category: Option<String>,
}

/// The statuses there are, and which issue type's workflow uses each when the
/// question was about one project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusListing {
    pub statuses: Vec<Status>,
    /// Issue type name → the ids of its workflow's statuses.
    pub by_issue_type: Option<BTreeMap<String, Vec<String>>>,
}

/// One priority. Listed in the server's order, which is the ranking.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Priority {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

/// One resolution.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Resolution {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// Whether Cloud fills this one in when a transition sets none; Data
    /// Center's listing does not say.
    pub default: Option<bool>,
}

/// Normalized issue fields. `raw` on [`RemoteIssue`] remains the source of
/// truth for anything not modelled here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IssueFields {
    pub summary: String,
    pub issue_type: String,
    pub status: String,
    pub status_id: Option<String>,
    pub priority: Option<String>,
    pub labels: Vec<String>,
    pub components: Vec<String>,
    pub assignee: Option<UserRef>,
    pub reporter: Option<UserRef>,
    pub created: Option<DateTime<Utc>>,
    pub updated: Option<DateTime<Utc>>,
    /// Sprints the issue belongs to, oldest first. Jira's field is a list: an
    /// issue that rolls over stays in the sprint it came from.
    pub sprint: Vec<String>,
    pub parent: Option<String>,
    pub epic: Option<String>,
    pub fix_versions: Vec<String>,
    pub affects_versions: Vec<String>,
    pub links: Vec<IssueLink>,
    pub story_points: Option<f64>,
    /// Jira's own `duedate`, a date with no time: `2026-09-14`.
    pub due_date: Option<String>,
    pub subtasks: Vec<SubtaskRef>,
    /// The checklist plugin's list, if the instance has one [M5.4].
    pub checklist: Vec<crate::value::ChecklistEntry>,
    /// Custom fields with no well-known mapping, keyed by field id.
    pub custom: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtaskRef {
    pub key: String,
    pub summary: String,
    pub status: String,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct RemoteIssue {
    pub key: String,
    pub id: String,
    pub updated: DateTime<Utc>,
    pub description: RichText,
    pub fields: IssueFields,
    pub comments: Vec<RemoteComment>,
    /// How many comments the server says the issue has.
    ///
    /// Like [`RemoteIssue::worklog_total`]: an issue payload carries only the
    /// first page, so this is what says whether the list above is all of them.
    pub comment_total: usize,
    pub worklogs: Vec<RemoteWorklog>,
    /// How many worklogs the server says the issue has.
    ///
    /// An issue payload carries only the first page of them, so this is what
    /// says whether the list above is the whole story.
    pub worklog_total: usize,
    pub attachments: Vec<RemoteAttachment>,
    /// The untouched server payload, kept so unmodelled data round-trips.
    pub raw: serde_json::Value,
}

impl RemoteIssue {
    pub fn summary(&self) -> &str {
        &self.fields.summary
    }
    pub fn status(&self) -> &str {
        &self.fields.status
    }
    pub fn assignee_name(&self) -> Option<&str> {
        self.fields
            .assignee
            .as_ref()
            .map(|u| u.display_name.as_str())
    }

    /// Which of Jira's three buckets the status falls in: `new`,
    /// `indeterminate`, `done`, or empty when the server did not say.
    ///
    /// Read off the raw payload rather than modelled, because nothing but
    /// display has ever needed it and a field on [`IssueFields`] would join the
    /// set that change detection compares.
    pub fn status_category(&self) -> &str {
        self.raw
            .get("fields")
            .and_then(|f| f.get("status"))
            .and_then(|s| s.get("statusCategory"))
            .and_then(|c| c.get("key"))
            .and_then(|k| k.as_str())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct RemoteComment {
    pub id: String,
    pub author: Option<UserRef>,
    pub created: Option<DateTime<Utc>>,
    pub updated: Option<DateTime<Utc>>,
    pub body: RichText,
}

#[derive(Debug, Clone)]
pub struct RemoteWorklog {
    pub id: String,
    pub author: Option<UserRef>,
    /// When the work started, which is what a worklog is dated by.
    pub started: Option<DateTime<Utc>>,
    pub created: Option<DateTime<Utc>>,
    pub updated: Option<DateTime<Utc>>,
    /// Jira's own rendering of the duration — `2h 30m`.
    pub time_spent: String,
    pub time_spent_seconds: u64,
    pub comment: RichText,
}

/// A worklog on its way to the server.
///
/// `time_spent` goes out as the text it was written as: how long a day is is an
/// instance setting, and sending seconds would silently answer that question.
#[derive(Debug, Clone)]
pub struct WorklogInput {
    pub time_spent: String,
    pub started: Option<DateTime<Utc>>,
    pub comment: RichText,
}

impl WorklogInput {
    /// The request body a worklog write sends, on either deployment.
    pub fn to_body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({ "timeSpent": self.time_spent });
        if let Some(started) = &self.started {
            body["started"] = serde_json::json!(format_worklog_started(started));
        }
        if !self.comment.is_empty() {
            body["comment"] = self.comment.to_field_value();
        }
        body
    }
}

/// The timestamp format Jira's worklog endpoint insists on: milliseconds, and
/// a numeric offset with no colon in it.
pub fn format_worklog_started(dt: &DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.3f%z").to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteAttachment {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub mime: Option<String>,
    pub created: Option<DateTime<Utc>>,
    pub author: Option<String>,
    pub content_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transition {
    pub id: String,
    pub name: String,
    pub to_status: String,
    pub to_status_id: Option<String>,
    /// Field ids the transition screen requires.
    pub required_fields: Vec<String>,
}

/// One field as a screen offers it [M6.9].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldSchema {
    pub id: String,
    /// What a person calls it — "Priority", not `priority` — because that is
    /// what a refusal has to say to be worth reading.
    pub name: String,
    #[serde(default)]
    pub required: bool,
    /// What may be done to it: `set`, `add`, `remove`. Read but not yet acted
    /// on; a field that is on the screen and permits no `set` is a case worth
    /// naming separately when something needs it.
    #[serde(default)]
    pub operations: Vec<String>,
}

/// The fields one screen carries: an issue's edit screen, or the create screen
/// for a project and issue type.
///
/// Jira's field configuration is per project, per issue type and per screen, so
/// "this issue has a priority" and "this screen lets you set one" are different
/// questions, and only the second governs whether a write is accepted.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScreenMeta {
    pub fields: std::collections::BTreeMap<String, FieldSchema>,
}

impl ScreenMeta {
    pub fn carries(&self, id: &str) -> bool {
        self.fields.contains_key(id)
    }

    /// What a person calls this field, if the screen named it.
    pub fn display_name(&self, id: &str) -> Option<&str> {
        self.fields.get(id).map(|f| f.name.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldMeta {
    pub id: String,
    pub name: String,
    pub custom: bool,
    #[serde(default)]
    pub schema_type: Option<String>,
    /// Element type of an array field — `option`, `user`, `string`, … — which
    /// is what decides how one of its values has to be written back.
    #[serde(default)]
    pub items: Option<String>,
    /// The plugin type behind a custom field, `schema.custom`, such as
    /// `com.pyxis.greenhopper.jira:gh-lexo-rank`. Unlike the id it is the
    /// same on every instance.
    #[serde(default)]
    pub custom_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogEntry {
    pub id: String,
    pub author: Option<String>,
    pub created: Option<DateTime<Utc>>,
    pub items: Vec<ChangelogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogItem {
    pub field: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_normalize_to_utc() {
        let cloud = parse_timestamp("2026-08-16T14:03:00.000+0200").unwrap();
        assert_eq!(format_timestamp(&cloud), "2026-08-16T12:03:00Z");

        let rfc = parse_timestamp("2026-08-16T14:03:00+02:00").unwrap();
        assert_eq!(cloud, rfc);

        let zulu = parse_timestamp("2026-08-16T12:03:00Z").unwrap();
        assert_eq!(cloud, zulu);

        assert!(parse_timestamp("not a date").is_none());
    }

    /// The instant is unchanged; only the clock it is read off is.
    #[test]
    fn a_local_rendering_names_the_same_instant() {
        let t = parse_timestamp("2026-08-16T12:03:00Z").unwrap();
        assert_eq!(parse_timestamp(&format_local_iso(&t)), Some(t));
        // Display drops the zone marker, so it is the reader's own clock or
        // nothing — never UTC wearing a local face.
        assert!(!format_local(&t).ends_with('Z'));
        assert_eq!(format_local(&t).len(), "2026-08-16 12:03:00".len());
    }

    /// Whatever the form prints, someone can type back.
    #[test]
    fn a_time_typed_without_a_zone_is_read_as_the_readers_own() {
        let t = parse_timestamp("2026-08-16T12:03:00Z").unwrap();
        let shown = format_local(&t);
        assert_eq!(parse_local_timestamp(&shown), Some(t));

        // The same reading without seconds, which is how people write times.
        let to_the_minute = shown.rsplit_once(':').map(|(head, _)| head).unwrap();
        assert_eq!(parse_local_timestamp(to_the_minute), Some(t));
    }

    /// An explicit zone is never second-guessed.
    #[test]
    fn a_time_that_names_its_zone_keeps_it() {
        for text in [
            "2026-08-16T12:03:00Z",
            "2026-08-16T14:03:00+02:00",
            "2026-08-16T14:03:00.000+0200",
        ] {
            assert_eq!(
                parse_local_timestamp(text),
                parse_timestamp(text),
                "{text} should parse the same either way"
            );
        }
        assert!(parse_local_timestamp("not a date").is_none());
    }

    #[test]
    fn date_only_values_parse_as_midnight_utc() {
        let d = parse_timestamp("2026-08-16").unwrap();
        assert_eq!(format_timestamp(&d), "2026-08-16T00:00:00Z");
    }

    #[test]
    fn a_worklog_start_time_carries_milliseconds_and_a_bare_offset() {
        let dt = parse_timestamp("2026-08-15T09:00:00Z").unwrap();
        assert_eq!(format_worklog_started(&dt), "2026-08-15T09:00:00.000+0000");
    }

    /// A version's dates are days on the wire, and an update carries only
    /// what it was given — the endpoint merges, like the sprint one.
    #[test]
    fn a_version_body_carries_days_and_only_what_was_set() {
        let day = parse_day("2026-10-29").unwrap();
        assert_eq!(parse_day("2026-10-29T23:30:00+03:00"), Some(day));
        assert_eq!(parse_day("29/Oct/26"), None);

        let body = VersionInput {
            name: "0.5.0".to_string(),
            project_id: "10000".to_string(),
            release: Some(day),
            description: Some("  ".to_string()),
            ..Default::default()
        }
        .to_body();
        assert_eq!(
            body,
            serde_json::json!({ "name": "0.5.0", "projectId": 10000, "releaseDate": "2026-10-29" })
        );

        let update = VersionUpdate {
            released: Some(true),
            description: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            update.to_body(),
            serde_json::json!({ "description": "", "released": true })
        );
        assert!(VersionUpdate::default().is_empty());
    }

    /// The endpoint merges, so a key that is not in the body is a field the
    /// sprint keeps — and a `null` is a field it loses. Only what was asked for
    /// may appear.
    #[test]
    fn a_sprint_state_is_read_whatever_its_case() {
        assert_eq!(SprintState::parse("ACTIVE"), SprintState::Active);
        assert_eq!(SprintState::parse(" Closed "), SprintState::Closed);
        assert!(SprintState::parse("CLOSED").is_closed());
    }

    #[test]
    fn a_sprint_state_no_one_has_seen_round_trips() {
        let state: SprintState = serde_json::from_value(serde_json::json!("paused")).unwrap();
        assert_eq!(state, SprintState::Other("paused".into()));
        assert_eq!(serde_json::to_value(&state).unwrap(), "paused");
        assert_eq!(serde_json::to_value(SprintState::Active).unwrap(), "active");
    }

    #[test]
    fn sprints_rank_running_then_coming_then_finished() {
        let mut states = ["closed", "paused", "future", "active"].map(SprintState::parse);
        states.sort_by_key(SprintState::rank);
        assert_eq!(states[0], SprintState::Active);
        assert_eq!(states[1], SprintState::Future);
    }

    #[test]
    fn a_sprint_update_sends_only_the_fields_it_was_given() {
        let body = SprintUpdate {
            state: Some(SprintState::Active),
            ..Default::default()
        }
        .to_body();
        assert_eq!(body, serde_json::json!({ "state": "active" }));

        let body = SprintUpdate {
            name: Some("Sprint 44".to_string()),
            start: parse_timestamp("2026-09-01T09:00:00Z"),
            ..Default::default()
        }
        .to_body();
        assert_eq!(
            body,
            serde_json::json!({ "name": "Sprint 44", "startDate": "2026-09-01T09:00:00Z" })
        );

        // An empty goal is a goal being taken off, which is a different request
        // from one being left alone — so it is sent, and the other is not.
        let cleared = SprintUpdate {
            goal: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(cleared.to_body(), serde_json::json!({ "goal": "" }));
        assert!(!cleared.is_empty());
        assert!(SprintUpdate::default().is_empty());
        assert_eq!(SprintUpdate::default().to_body(), serde_json::json!({}));
    }

    #[test]
    fn jql_literal_has_minute_precision() {
        let dt = parse_timestamp("2026-08-16T12:03:45Z").unwrap();
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        assert_eq!(jql_timestamp(&dt, utc), "2026-08-16 12:03");
    }

    /// Jira reads a JQL date literal in the profile's zone, and renders
    /// timestamps in it too; the literal is written as that wall time. At
    /// UTC−8 a UTC literal was read eight hours late (live run F-010).
    #[test]
    fn jql_literal_is_the_wall_time_in_the_zone_jira_renders_in() {
        let offset = crate::value::timestamp_offset("2026-12-01T03:48:00.000-0800").unwrap();
        assert_eq!(offset.local_minus_utc(), -8 * 3600);
        let dt = parse_timestamp("2026-12-01T11:48:00Z").unwrap();
        assert_eq!(jql_timestamp(&dt, offset), "2026-12-01 03:48");

        let east = crate::value::timestamp_offset("2026-12-01T12:48:00+01:00").unwrap();
        assert_eq!(jql_timestamp(&dt, east), "2026-12-01 12:48");
        assert_eq!(
            crate::value::timestamp_offset("2026-12-01T11:48:00Z").map(|o| o.local_minus_utc()),
            Some(0)
        );
    }

    #[test]
    fn rich_text_storage_round_trips() {
        let adf = RichText::Adf(serde_json::json!({"type":"doc","content":[]}));
        let back = RichText::from_storage(Markup::Adf, &adf.to_storage());
        assert_eq!(adf, back);

        let wiki = RichText::Wiki("h1. Title".into());
        assert_eq!(
            RichText::from_storage(Markup::Wiki, &wiki.to_storage()),
            wiki
        );

        assert_eq!(RichText::from_storage(Markup::Adf, ""), RichText::Empty);
    }

    #[test]
    fn emptiness_is_markup_aware() {
        assert!(RichText::Empty.is_empty());
        assert!(RichText::Wiki("   ".into()).is_empty());
        assert!(RichText::Adf(serde_json::json!({"type":"doc","content":[]})).is_empty());
        assert!(
            !RichText::Adf(serde_json::json!({"type":"doc","content":[{"type":"paragraph"}]}))
                .is_empty()
        );
    }
}
