//! `admin/screens/` — a project's screens as files.
//!
//! One file per screen, named `<id> <name>.toml`: its tabs in order, and the
//! fields on each in order, one field id per line with the field's name as a
//! comment jired writes and never reads. Beside them, `scheme.toml` says which
//! screen each issue type gets for create, edit and view; it is read-only —
//! that wiring is changed in Jira — and is never parsed, only written.
//!
//! A screen is its id, a tab is its id, and a field is its field id: a file
//! reformatted by hand, or with its comments gone, is the same file.

use crate::doc::holders::{invalid, one_line, quote};
use crate::error::Result;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use toml_edit::{DocumentMut, Item, Value};

pub const DIR: &str = "admin/screens";
pub const SCHEME_FILE: &str = "admin/screens/scheme.toml";

/// A screen's file, as far as it means anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenDoc {
    pub id: String,
    pub name: String,
    pub tabs: Vec<TabDoc>,
}

/// One tab. No id is a tab to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabDoc {
    pub id: Option<String>,
    pub name: String,
    pub fields: Vec<String>,
}

/// One screen scheme as `scheme.toml` shows it. `create`, `edit` and `view`
/// are file stems (`10100 DC Default Issue Screen`), computed by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeUseDoc {
    pub id: String,
    pub name: String,
    pub default: bool,
    pub issue_types: Vec<String>,
    pub create: String,
    pub edit: String,
    pub view: String,
}

fn string(item: &Item, what: &str, file: &str) -> Result<String> {
    match item {
        Item::Value(Value::String(s)) => Ok(s.value().clone()),
        Item::Value(Value::Integer(i)) => Ok(i.value().to_string()),
        _ => Err(invalid(file, format!("{what} must be a string"))),
    }
}

impl ScreenDoc {
    /// The file's structure. What it says about the screen — a tab the screen
    /// has not got, a field listed twice — is for `sync` to judge, against
    /// the synced copy.
    pub fn parse(text: &str, file: &str) -> Result<Self> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| invalid(file, "not valid TOML").with_source(e))?;
        let mut screen = None;
        let mut tabs = Vec::new();
        for (key, item) in doc.as_table() {
            match key {
                "screen" => {
                    let table = item
                        .as_table_like()
                        .ok_or_else(|| invalid(file, "`screen` must be a table, `[screen]`"))?;
                    let (mut id, mut name) = (None, None);
                    for (k, v) in table.iter() {
                        match k {
                            "id" => id = Some(string(v, "`[screen].id`", file)?),
                            "name" => name = Some(string(v, "`[screen].name`", file)?),
                            other => {
                                return Err(invalid(
                                    file,
                                    format!("`[screen].{other}` is not part of the format"),
                                ))
                            }
                        }
                    }
                    screen = Some((
                        id.ok_or_else(|| invalid(file, "`[screen]` has no `id`"))?,
                        name.ok_or_else(|| invalid(file, "`[screen]` has no `name`"))?,
                    ));
                }
                "tab" => {
                    let array = item
                        .as_array_of_tables()
                        .ok_or_else(|| invalid(file, "`tab` must be blocks of `[[tab]]`"))?;
                    for (n, t) in array.iter().enumerate() {
                        let (mut id, mut name, mut fields) = (None, None, Vec::new());
                        for (k, v) in t {
                            match k {
                                "id" => id = Some(string(v, "a tab's `id`", file)?),
                                "name" => name = Some(string(v, "a tab's `name`", file)?),
                                "fields" => {
                                    let wrong = || {
                                        invalid(
                                            file,
                                            format!(
                                                "tab {}: `fields` must be a list of field ids, \
                                                 such as `fields = [\"summary\"]`",
                                                n + 1
                                            ),
                                        )
                                    };
                                    for f in v.as_array().ok_or_else(wrong)? {
                                        let f = f.as_str().ok_or_else(wrong)?.trim();
                                        if f.is_empty() {
                                            return Err(wrong());
                                        }
                                        fields.push(f.to_string());
                                    }
                                }
                                other => {
                                    return Err(invalid(
                                        file,
                                        format!(
                                            "tab {}: `{other}` is not part of the format",
                                            n + 1
                                        ),
                                    ))
                                }
                            }
                        }
                        let name = name
                            .filter(|n| !n.trim().is_empty())
                            .ok_or_else(|| invalid(file, format!("tab {} has no name", n + 1)))?;
                        tabs.push(TabDoc { id, name, fields });
                    }
                }
                other => {
                    return Err(invalid(
                        file,
                        format!(
                            "`{other}` is not part of the format: only `[screen]` and \
                             `[[tab]]` are read"
                        ),
                    ))
                }
            }
        }
        let (id, name) = screen.ok_or_else(|| invalid(file, "there is no `[screen]` table"))?;
        if tabs.is_empty() {
            return Err(invalid(
                file,
                "there is no `[[tab]]`: a screen keeps at least one",
            ));
        }
        Ok(ScreenDoc { id, name, tabs })
    }

    /// The file's text: the same screen always renders to the same bytes.
    pub fn render(&self, field_names: &BTreeMap<String, String>) -> String {
        let mut s = format!(
            "# Screen {} — written by `jired pull`, sent back by `jired push`.\n",
            quote(&self.name)
        );
        s.push_str(SCREEN_HEADER);
        let _ = write!(
            s,
            "\n[screen]\nid = {}\nname = {}\n",
            quote(&self.id),
            quote(&self.name)
        );
        for tab in &self.tabs {
            s.push_str("\n[[tab]]\n");
            if let Some(id) = &tab.id {
                let _ = writeln!(s, "id = {}", quote(id));
            }
            let _ = writeln!(s, "name = {}", quote(&tab.name));
            if tab.fields.is_empty() {
                s.push_str("fields = []\n");
                continue;
            }
            s.push_str("fields = [\n");
            for f in &tab.fields {
                let _ = write!(s, "    {},", quote(f));
                if let Some(name) = field_names.get(f) {
                    let _ = write!(s, "  # {}", one_line(name));
                }
                s.push('\n');
            }
            s.push_str("]\n");
        }
        s
    }
}

const SCREEN_HEADER: &str = "#
# Its tabs in order, and the fields on each in order. Move a line to move a
# field, delete one to take the field off the screen, add one to put a field
# on it (`jired fields` lists the ids). A new tab is a [[tab]] block with a
# name and no id. A screen can serve other projects: they see every change.
#
# The comments are jired's and are rewritten with the file: yours are not kept.
";

/// The read-only wiring file. `scheme` is the issue type screen scheme's
/// (id, name).
pub fn render_scheme(project: &str, scheme: (&str, &str), uses: &[SchemeUseDoc]) -> String {
    let mut s = format!(
        "# Screens of {} — written by `jired pull`. Read-only: which screen an issue\n\
         # type uses for which operation is changed in Jira, not here.\n\
         #\n\
         # The screens themselves are the files beside this one, and those can be\n\
         # edited and pushed.\n",
        one_line(project)
    );
    let _ = write!(
        s,
        "\n[scheme]\nid = {}\nname = {}\n",
        quote(scheme.0),
        quote(scheme.1)
    );
    for u in uses {
        let _ = write!(
            s,
            "\n[[screen-scheme]]\nid = {}\nname = {}\n",
            quote(&u.id),
            quote(&u.name)
        );
        if u.default {
            s.push_str("default = true\n");
        }
        let mut types = u.issue_types.clone();
        types.sort();
        let _ = writeln!(
            s,
            "issue-types = [{}]",
            types
                .iter()
                .map(|t| quote(t))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for (op, stem) in [("create", &u.create), ("edit", &u.edit), ("view", &u.view)] {
            let _ = writeln!(s, "{op} = {}", quote(stem));
        }
    }
    s
}

/// The path components after a workspace root, or anything before them.
fn tail(arg: &str) -> Vec<&str> {
    arg.trim().rsplit(['/', '\\']).take(3).collect()
}

/// `Some(id)` when the path is a screen's file:
/// `admin/screens/<id> <anything>.toml`.
pub fn screen_id_of(arg: &str) -> Option<String> {
    let parts = tail(arg);
    let [file, "screens", "admin"] = parts.as_slice() else {
        return None;
    };
    let stem = file.strip_suffix(".toml")?;
    let id = stem.split(' ').next().unwrap_or_default();
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
}

/// Whether the path is the read-only `admin/screens/scheme.toml`.
pub fn names_scheme_file(arg: &str) -> bool {
    tail(arg) == ["scheme.toml", "screens", "admin"]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Data Center fixture's default screen, as the milestone plan shows it.
    const SCREEN_EXAMPLE: &str = r#"# Screen "DC Default Issue Screen" — written by `jired pull`, sent back by `jired push`.
#
# Its tabs in order, and the fields on each in order. Move a line to move a
# field, delete one to take the field off the screen, add one to put a field
# on it (`jired fields` lists the ids). A new tab is a [[tab]] block with a
# name and no id. A screen can serve other projects: they see every change.
#
# The comments are jired's and are rewritten with the file: yours are not kept.

[screen]
id = "10100"
name = "DC Default Issue Screen"

[[tab]]
id = "10200"
name = "Field Tab"
fields = [
    "summary",  # Summary
    "issuetype",  # Issue Type
    "description",  # Description
    "customfield_10100",  # Story Points
]

[[tab]]
id = "10201"
name = "Details"
fields = []
"#;

    const SCHEME_EXAMPLE: &str = r#"# Screens of DC — written by `jired pull`. Read-only: which screen an issue
# type uses for which operation is changed in Jira, not here.
#
# The screens themselves are the files beside this one, and those can be
# edited and pushed.

[scheme]
id = "10300"
name = "DC: Issue Type Screen Scheme"

[[screen-scheme]]
id = "10200"
name = "DC: Default Screen Scheme"
default = true
issue-types = ["Story", "Task"]
create = "10100 DC Default Issue Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"

[[screen-scheme]]
id = "10201"
name = "DC: Bug Screen Scheme"
issue-types = ["Bug"]
create = "10101 DC Bug Create Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"
"#;

    fn example() -> (ScreenDoc, BTreeMap<String, String>) {
        let doc = ScreenDoc {
            id: "10100".into(),
            name: "DC Default Issue Screen".into(),
            tabs: vec![
                TabDoc {
                    id: Some("10200".into()),
                    name: "Field Tab".into(),
                    fields: ["summary", "issuetype", "description", "customfield_10100"]
                        .map(String::from)
                        .to_vec(),
                },
                TabDoc {
                    id: Some("10201".into()),
                    name: "Details".into(),
                    fields: vec![],
                },
            ],
        };
        let names = [
            ("summary", "Summary"),
            ("issuetype", "Issue Type"),
            ("description", "Description"),
            ("customfield_10100", "Story Points"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        (doc, names)
    }

    #[test]
    fn both_examples_render_byte_for_byte() {
        let (doc, names) = example();
        assert_eq!(doc.render(&names), SCREEN_EXAMPLE);
        let stem = |id: &str, n: &str| format!("{id} {n}");
        let uses = [
            SchemeUseDoc {
                id: "10200".into(),
                name: "DC: Default Screen Scheme".into(),
                default: true,
                issue_types: vec!["Task".into(), "Story".into()],
                create: stem("10100", "DC Default Issue Screen"),
                edit: stem("10100", "DC Default Issue Screen"),
                view: stem("10100", "DC Default Issue Screen"),
            },
            SchemeUseDoc {
                id: "10201".into(),
                name: "DC: Bug Screen Scheme".into(),
                default: false,
                issue_types: vec!["Bug".into()],
                create: stem("10101", "DC Bug Create Screen"),
                edit: stem("10100", "DC Default Issue Screen"),
                view: stem("10100", "DC Default Issue Screen"),
            },
        ];
        assert_eq!(
            render_scheme("DC", ("10300", "DC: Issue Type Screen Scheme"), &uses),
            SCHEME_EXAMPLE
        );
    }

    #[test]
    fn what_renders_parses_back_and_a_new_tab_has_no_id() {
        let (mut doc, names) = example();
        doc.tabs.push(TabDoc {
            id: None,
            name: "Révision \"2\"".into(),
            fields: vec!["labels".into()],
        });
        let text = doc.render(&names);
        assert_eq!(ScreenDoc::parse(&text, "f.toml").unwrap(), doc);
        assert_eq!(doc.render(&names), text);
    }

    #[test]
    fn each_structural_error_names_what_is_wrong() {
        let screen = "[screen]\nid = \"1\"\nname = \"S\"\n";
        for (text, says) in [
            ("[screen\n".to_string(), "not valid TOML"),
            (
                format!("{screen}[[tab]]\nname = \"T\"\n[other]\n"),
                "`other` is not part",
            ),
            ("[[tab]]\nname = \"T\"\n".to_string(), "no `[screen]`"),
            (screen.to_string(), "no `[[tab]]`"),
            (
                format!("{screen}[[tab]]\nname = \"T\"\nfields = \"summary\"\n"),
                "`fields` must be a list",
            ),
            (
                format!("{screen}[[tab]]\nname = \"T\"\nfields = [\"\"]\n"),
                "`fields` must be a list",
            ),
            (
                format!("{screen}[[tab]]\nfields = []\n"),
                "tab 1 has no name",
            ),
            (
                format!("{screen}[[tab]]\nname = \"T\"\ncolor = 1\n"),
                "`color` is not part",
            ),
            (
                "[screen]\nid = \"1\"\n[[tab]]\nname = \"T\"\n".to_string(),
                "no `name`",
            ),
        ] {
            let err = ScreenDoc::parse(&text, "f.toml").unwrap_err();
            assert!(err.message.contains(says), "{text:?}: {}", err.message);
            assert!(err.message.starts_with("f.toml"), "{}", err.message);
        }
    }

    #[test]
    fn a_screens_file_is_known_by_its_place_and_its_id() {
        for (arg, id) in [
            ("admin/screens/10100 X.toml", Some("10100")),
            (
                "./admin/screens/10100 DC Default Issue Screen.toml",
                Some("10100"),
            ),
            ("/ws/admin/screens/10101 Bug.toml", Some("10101")),
            ("admin/screens/scheme.toml", None),
            ("admin/roles.toml", None),
            ("admin/screens/notes.toml", None),
        ] {
            assert_eq!(screen_id_of(arg).as_deref(), id, "{arg}");
        }
        assert!(names_scheme_file("admin/screens/scheme.toml"));
        assert!(names_scheme_file("/ws/admin/screens/scheme.toml"));
        assert!(!names_scheme_file("admin/roles.toml"));
    }
}
