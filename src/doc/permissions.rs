//! `permission-scheme.toml` — a project's permission scheme as a file.
//!
//! One entry per project permission, listing who holds it. A holder is Jira's
//! own holder type, and after a `:` the thing it names, spelled the way a
//! person names it: `projectRole:Developers`, not the role's id. Which is the
//! whole reason for the file — the scheme's own screen names roles and groups,
//! and a list of ids is nobody's idea of a permission scheme.
//!
//! The comments are output only. The renderer writes the permission's name
//! above it and a user's display name beside them, and the parser never reads
//! either: a comment that went stale could otherwise say one person and mean
//! another. What identifies a grant is the pair of permission and holder, so a
//! file reformatted by hand is the same file.

use crate::error::{JiredError, Result};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{DocumentMut, Item, Value};

pub const FILE_NAME: &str = "permission-scheme.toml";

/// The file, as far as it means anything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SchemeDoc {
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Permission key → the holders it lists. An empty set is a permission
    /// nobody holds, which is not the same as a key that is absent.
    pub permissions: BTreeMap<String, BTreeSet<String>>,
}

/// What the renderer writes as comments and the parser never reads.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    pub project: String,
    /// Permission key → what the instance calls it: `Browse Projects`.
    pub permission_names: BTreeMap<String, String>,
    /// Holder string → who that is: `Jane D`.
    pub holder_labels: BTreeMap<String, String>,
}

fn invalid(message: impl Into<String>) -> JiredError {
    JiredError::usage(format!("{FILE_NAME}: {}", message.into()))
        .with_detail("file", FILE_NAME)
        .with_hint("fix the file, or delete it and run `jired pull` to write it again")
}

impl SchemeDoc {
    pub fn parse(text: &str) -> Result<Self> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| invalid(format!("not valid TOML: {e}")))?;
        let mut out = SchemeDoc::default();
        let mut permissions = None;
        for (key, item) in doc.as_table().iter() {
            match key {
                "scheme" => {
                    let table = item
                        .as_table_like()
                        .ok_or_else(|| invalid("`scheme` must be a table, `[scheme]`"))?;
                    out.id = match table.get("id") {
                        None => None,
                        Some(Item::Value(Value::String(s))) => Some(s.value().trim().to_string()),
                        Some(Item::Value(Value::Integer(i))) => Some(i.value().to_string()),
                        Some(_) => return Err(invalid("`[scheme].id` must be a string")),
                    };
                    let text = |name: &str| -> Result<Option<String>> {
                        match table.get(name) {
                            None => Ok(None),
                            Some(Item::Value(Value::String(s))) => Ok(Some(s.value().clone())),
                            Some(_) => Err(invalid(format!("`[scheme].{name}` must be a string"))),
                        }
                    };
                    out.name = text("name")?;
                    out.description = text("description")?;
                }
                "permissions" => permissions = Some(item),
                other => {
                    return Err(invalid(format!(
                        "`{other}` is not part of the format: only `[scheme]` and \
                         `[permissions]` are read"
                    )))
                }
            }
        }
        let table = permissions
            .ok_or_else(|| invalid("there is no `[permissions]` table"))?
            .as_table_like()
            .ok_or_else(|| invalid("`permissions` must be a table, `[permissions]`"))?;
        for (key, item) in table.iter() {
            let wrong = || {
                invalid(format!(
                    "`{key}` must be a list of holders, such as `{key} = [\"group:qa\"]`, \
                     or `{key} = []` for nobody"
                ))
            };
            let array = item.as_array().ok_or_else(wrong)?;
            let mut holders = BTreeSet::new();
            for value in array.iter() {
                let holder = value.as_str().ok_or_else(wrong)?;
                let holder = normalise(holder);
                if holder.is_empty() {
                    return Err(invalid(format!("`{key}` lists an empty holder")));
                }
                holders.insert(holder);
            }
            out.permissions.insert(key.to_string(), holders);
        }
        Ok(out)
    }

    /// The file's text: the same scheme always renders to the same bytes, so a
    /// pull that changed nothing on the server changes nothing in the file.
    pub fn render(&self, notes: &Notes) -> String {
        let mut s = String::new();
        let project = if notes.project.is_empty() {
            "this project"
        } else {
            notes.project.as_str()
        };
        s.push_str(&format!(
            "# Permission scheme of {project} — written by `jired pull`, sent back by `jired push`.\n"
        ));
        s.push_str(HEADER);

        if self.id.is_some() || self.name.is_some() || self.description.is_some() {
            s.push_str("\n[scheme]\n");
            for (name, value) in [
                ("id", &self.id),
                ("name", &self.name),
                ("description", &self.description),
            ] {
                if let Some(value) = value {
                    s.push_str(&format!("{name} = {}\n", quote(value)));
                }
            }
        }

        s.push_str("\n[permissions]\n");
        let mut first = true;
        for (key, holders) in &self.permissions {
            if !first {
                s.push('\n');
            }
            first = false;
            if let Some(name) = notes.permission_names.get(key) {
                s.push_str(&format!("# {}\n", one_line(name)));
            }
            let key = bare_or_quoted(key);
            if holders.is_empty() {
                s.push_str(&format!("{key} = []\n"));
                continue;
            }
            s.push_str(&format!("{key} = [\n"));
            for holder in holders {
                s.push_str(&format!("    {},", quote(holder)));
                if let Some(label) = notes.holder_labels.get(holder) {
                    s.push_str(&format!("  # {}", one_line(label)));
                }
                s.push('\n');
            }
            s.push_str("]\n");
        }
        s
    }

    /// Every (permission, holder) pair: what a grant is, as far as comparing
    /// two of these goes.
    pub fn grants(&self) -> BTreeSet<(String, String)> {
        self.permissions
            .iter()
            .flat_map(|(key, holders)| holders.iter().map(move |h| (key.clone(), h.clone())))
            .collect()
    }
}

const HEADER: &str = "#
# Each permission lists who holds it. Add a holder to grant it, remove one to
# revoke it, and `KEY = []` leaves it to nobody; `jired push --dry-run` shows
# the calls first. A scheme can be shared: every project that uses this one
# changes with it. `[scheme]` says which scheme this is and is read-only.
#
# Holders: anyone, reporter, assignee, projectLead, applicationRole[:KEY],
# group:NAME, projectRole:NAME, user:USERNAME (an account id on Cloud),
# userCustomField:FIELD_ID, groupCustomField:FIELD_ID. The comments here are
# jired's and are rewritten with the file: yours are not kept.
";

/// A holder as it is compared: trimmed, and a user in the mention form
/// `jired users` prints taken down to the id it carries.
fn normalise(holder: &str) -> String {
    let holder = holder.trim();
    match split_holder(holder) {
        ("user", Some(rest)) => match crate::value::parse_user(rest) {
            Some(id) => format!("user:{id}"),
            None => "user:".to_string(),
        },
        _ => holder.to_string(),
    }
}

/// Whether a command-line argument names this file: its last path component.
pub fn names_file(arg: &str) -> bool {
    arg.trim().rsplit(['/', '\\']).next() == Some(FILE_NAME)
}

/// `("group", Some("dc-ops"))`. Split at the first `:` only: a group's name
/// may have one in it, and the type never does.
pub fn split_holder(holder: &str) -> (&str, Option<&str>) {
    match holder.split_once(':') {
        Some((kind, parameter)) => (kind, Some(parameter)),
        None => (holder, None),
    }
}

/// A comment is one line; a name with a newline in it would end it.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn bare_or_quoted(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if bare {
        key.to_string()
    } else {
        quote(key)
    }
}

/// A TOML basic string.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Data Center fixture, as the milestone plan shows the file.
    const EXAMPLE: &str = r#"# Permission scheme of DC — written by `jired pull`, sent back by `jired push`.
#
# Each permission lists who holds it. Add a holder to grant it, remove one to
# revoke it, and `KEY = []` leaves it to nobody; `jired push --dry-run` shows
# the calls first. A scheme can be shared: every project that uses this one
# changes with it. `[scheme]` says which scheme this is and is read-only.
#
# Holders: anyone, reporter, assignee, projectLead, applicationRole[:KEY],
# group:NAME, projectRole:NAME, user:USERNAME (an account id on Cloud),
# userCustomField:FIELD_ID, groupCustomField:FIELD_ID. The comments here are
# jired's and are rewritten with the file: yours are not kept.

[scheme]
id = "10000"
name = "Default software scheme"
description = "The scheme new software projects are given."

[permissions]
# Administer Projects
ADMINISTER_PROJECTS = [
    "projectRole:Administrators",
]

# Assignable User
ASSIGNABLE_USER = [
    "projectRole:Developers",
    "user:jane",  # Jane D
]

# Browse Projects
BROWSE_PROJECTS = [
    "applicationRole:jira-software",
    "projectRole:Developers",
]

# Create Issues
CREATE_ISSUES = [
    "projectRole:Developers",
]

# Edit Issues
EDIT_ISSUES = [
    "group:dc-ops",
    "reporter",
]

# Manage Sprints
MANAGE_SPRINTS_PERMISSION = []
"#;

    fn example() -> (SchemeDoc, Notes) {
        let mut doc = SchemeDoc {
            id: Some("10000".into()),
            name: Some("Default software scheme".into()),
            description: Some("The scheme new software projects are given.".into()),
            permissions: BTreeMap::new(),
        };
        for (key, holders) in [
            ("ADMINISTER_PROJECTS", &["projectRole:Administrators"][..]),
            ("ASSIGNABLE_USER", &["projectRole:Developers", "user:jane"]),
            (
                "BROWSE_PROJECTS",
                &["applicationRole:jira-software", "projectRole:Developers"],
            ),
            ("CREATE_ISSUES", &["projectRole:Developers"]),
            ("EDIT_ISSUES", &["group:dc-ops", "reporter"]),
            ("MANAGE_SPRINTS_PERMISSION", &[]),
        ] {
            doc.permissions
                .insert(key.into(), holders.iter().map(|h| h.to_string()).collect());
        }
        let mut notes = Notes {
            project: "DC".into(),
            ..Default::default()
        };
        for (key, name) in [
            ("ADMINISTER_PROJECTS", "Administer Projects"),
            ("ASSIGNABLE_USER", "Assignable User"),
            ("BROWSE_PROJECTS", "Browse Projects"),
            ("CREATE_ISSUES", "Create Issues"),
            ("EDIT_ISSUES", "Edit Issues"),
            ("MANAGE_SPRINTS_PERMISSION", "Manage Sprints"),
        ] {
            notes.permission_names.insert(key.into(), name.into());
        }
        notes
            .holder_labels
            .insert("user:jane".into(), "Jane D".into());
        (doc, notes)
    }

    #[test]
    fn the_example_renders_byte_for_byte() {
        let (doc, notes) = example();
        assert_eq!(doc.render(&notes), EXAMPLE);
        assert_eq!(doc.render(&notes), doc.render(&notes));
    }

    #[test]
    fn what_is_rendered_parses_back_to_the_same_scheme() {
        let (doc, notes) = example();
        assert_eq!(SchemeDoc::parse(&doc.render(&notes)).unwrap(), doc);

        let mut odd = doc.clone();
        odd.description = Some("Quote \" back\\slash\nnew line — «ünïcode»\t\u{1}".into());
        odd.permissions.insert(
            "app.custom key".into(),
            ["group:ops \"night\"", "group:a\\b"]
                .map(String::from)
                .into(),
        );
        let text = odd.render(&notes);
        assert!(text.contains("\"app.custom key\" = ["), "{text}");
        assert_eq!(SchemeDoc::parse(&text).unwrap(), odd);
    }

    #[test]
    fn a_reformatted_file_with_comments_of_its_own_is_the_same_scheme() {
        let text = r#"
# mine
[permissions]
EDIT_ISSUES = ["reporter",   "group:dc-ops" ] # also mine
BROWSE_PROJECTS = [ " projectRole:Developers ", "projectRole:Developers" ]
[scheme]
id = 10000
"#;
        let doc = SchemeDoc::parse(text).unwrap();
        assert_eq!(doc.id.as_deref(), Some("10000"));
        assert_eq!(
            doc.grants(),
            [
                ("BROWSE_PROJECTS", "projectRole:Developers"),
                ("EDIT_ISSUES", "group:dc-ops"),
                ("EDIT_ISSUES", "reporter"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into()
        );
    }

    #[test]
    fn a_user_mention_is_taken_down_to_its_id() {
        let doc = SchemeDoc::parse("[permissions]\nASSIGNABLE_USER = [\"user:@[Jane D](jane)\"]\n")
            .unwrap();
        assert_eq!(
            doc.permissions["ASSIGNABLE_USER"],
            BTreeSet::from(["user:jane".to_string()])
        );
    }

    #[test]
    fn each_structural_mistake_says_what_it_is() {
        for (text, says) in [
            ("[permissions\n", "not valid TOML"),
            (
                "[permissions]\n[other]\n",
                "`other` is not part of the format",
            ),
            ("[scheme]\nid = \"1\"\n", "no `[permissions]` table"),
            ("permissions = 3\n", "must be a table"),
            (
                "[permissions]\nEDIT_ISSUES = \"reporter\"\n",
                "must be a list of holders",
            ),
            (
                "[permissions]\nEDIT_ISSUES = [3]\n",
                "must be a list of holders",
            ),
            ("[permissions]\nEDIT_ISSUES = [\"  \"]\n", "empty holder"),
            (
                "[scheme]\nid = true\n[permissions]\n",
                "`[scheme].id` must be a string",
            ),
            (
                "[scheme]\nname = 1\n[permissions]\n",
                "`[scheme].name` must be a string",
            ),
        ] {
            let err = SchemeDoc::parse(text).unwrap_err();
            assert!(err.message.contains(says), "{text:?}: {}", err.message);
            assert!(err.message.starts_with(FILE_NAME), "{}", err.message);
            assert_eq!(err.exit_code().as_i32(), 2);
        }
    }

    #[test]
    fn the_file_is_recognised_by_its_name_alone() {
        assert!(names_file("permission-scheme.toml"));
        assert!(names_file("./permission-scheme.toml"));
        assert!(names_file("/ws/permission-scheme.toml"));
        assert!(!names_file("PROJ-142"));
        assert!(!names_file("permission-scheme.toml.bak"));
    }

    #[test]
    fn a_holder_splits_at_its_first_colon() {
        assert_eq!(split_holder("group:a:b"), ("group", Some("a:b")));
        assert_eq!(split_holder("reporter"), ("reporter", None));
    }
}
