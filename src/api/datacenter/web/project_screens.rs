//! Which screens a project uses, read out of its settings page.
//!
//! No REST route on a Data Center says which screen an issue type gets for
//! creating, editing and viewing an issue: that wiring lives in the issue type
//! screen scheme, which REST does not describe. The project settings page
//! does, in its markup, and on a 10.7.4 it opened with a personal access token
//! and asked for no secure administrator session.
//!
//! Only what the table below names is read, and by class or id — never by
//! position — and anything unexpected is an error rather than a guess: a page
//! that changed shape would otherwise write a wrong file.
//!
//! | What | Where |
//! |---|---|
//! | that this is the page | an element with `id="project-config-panel-screens"` |
//! | the issue type screen scheme | `data-id` of `#project-config-screens-scheme-edit`; the text of `#project-config-scheme-name` |
//! | each screen scheme | each element with the class `project-config-screenScheme` |
//! | its id and name | `input.project-config-screens-field-screen-scheme-id`; `.project-config-screenscheme-name` |
//! | the default one | an `.aui-lozenge` in its header, before its content |
//! | its issue types | each `.project-config-issuetype-name` |
//! | each operation | each `tr.project-config-screens-screen`: `input.project-config-screens-field-screen-id`, and `data-operation-id` (0 create, 1 edit, 2 view) and text of `a.project-config-screen` |

use super::{attr, strip_tags};
use crate::api::model::{NamedId, ScreenSchemeUse, ScreenWiring};
use std::collections::BTreeMap;

/// The page, under the instance's base URL.
pub(crate) const PATH: &str = "/plugins/servlet/project-config/{key}/screens";

/// One start tag: its name, its text between `<` and `>`, and where it ends.
struct Tag<'a> {
    name: String,
    raw: &'a str,
    end: usize,
}

impl Tag<'_> {
    /// Whether `name` is one of its classes: a whole, case-sensitive token,
    /// since `project-config-screenScheme` and `project-config-screenscheme-name`
    /// differ by case and a suffix, and a row's class is a prefix of its cells'.
    fn has_class(&self, name: &str) -> bool {
        attr(self.raw, "class").is_some_and(|c| c.split_whitespace().any(|t| t == name))
    }

    fn id_is(&self, id: &str) -> bool {
        attr(self.raw, "id").as_deref() == Some(id)
    }
}

/// Every start tag of the page, outside scripts and comments: a script's
/// string that happens to hold a class name is not markup.
#[expect(clippy::string_slice, reason = "ADR-0088")]
fn tags(html: &str) -> Vec<Tag<'_>> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = lower[at..].find('<').map(|i| i + at) {
        if lower[open..].starts_with("<!--") {
            at = lower[open..]
                .find("-->")
                .map_or(html.len(), |i| open + i + 3);
            continue;
        }
        let Some(close) = lower[open..].find('>').map(|i| i + open) else {
            break;
        };
        let raw = &html[open..close];
        let name: String = raw[1..]
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        at = close + 1;
        if name.is_empty() {
            continue;
        }
        if name == "script" || name == "style" {
            at = lower[at..]
                .find(&format!("</{name}"))
                .map_or(html.len(), |i| at + i);
        }
        out.push(Tag {
            name,
            raw,
            end: close,
        });
    }
    out
}

/// The text of an element: what is between its start tag and its own close
/// tag, tags stripped and entities read.
#[expect(clippy::string_slice, reason = "ADR-0088")]
fn text(html: &str, tag: &Tag) -> String {
    let rest = &html[tag.end + 1..];
    let close = format!("</{}", tag.name);
    let stop = rest.to_ascii_lowercase().find(&close).unwrap_or(rest.len());
    strip_tags(&rest[..stop])
}

/// The page's own title, for saying what answered instead.
#[expect(clippy::string_slice, reason = "ADR-0088")]
fn title(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    lower
        .find("<title")
        .and_then(|i| lower[i..].find('>').map(|j| i + j + 1))
        .map_or_default(|from| {
            let to = lower[from..]
                .find("</title")
                .map_or(html.len(), |j| from + j);
            strip_tags(&html[from..to])
        })
}

/// The wiring on the page, or what the page was instead.
#[expect(
    clippy::too_many_lines,
    reason = "one case after another, over the same state"
)]
#[expect(clippy::indexing_slicing, reason = "ADR-0088")]
pub(crate) fn parse(html: &str) -> Result<ScreenWiring, String> {
    let all = tags(html);
    if !all.iter().any(|t| t.id_is("project-config-panel-screens")) {
        return Err(format!(
            "the page is not a project's screens: it is titled `{}`",
            title(html)
        ));
    }
    let scheme_id = all
        .iter()
        .find(|t| t.id_is("project-config-screens-scheme-edit"))
        .and_then(|t| attr(t.raw, "data-id"))
        .ok_or("the page names no issue type screen scheme")?;
    let scheme_name = all
        .iter()
        .find(|t| t.id_is("project-config-scheme-name"))
        .map(|t| text(html, t))
        .ok_or("the page names no issue type screen scheme")?;

    let starts: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, t)| t.has_class("project-config-screenScheme"))
        .map(|(i, _)| i)
        .collect();
    if starts.is_empty() {
        return Err("the page lists no screen schemes".into());
    }
    let mut screen_schemes = Vec::new();
    let mut screen_names = BTreeMap::new();
    for (n, &first) in starts.iter().enumerate() {
        let last = starts.get(n + 1).copied().unwrap_or(all.len());
        let item = &all[first..last];
        let id = item
            .iter()
            .find(|t| t.has_class("project-config-screens-field-screen-scheme-id"))
            .and_then(|t| attr(t.raw, "value"))
            .ok_or("a screen scheme without its id")?;
        let name = item
            .iter()
            .find(|t| t.has_class("project-config-screenscheme-name"))
            .map(|t| text(html, t))
            .ok_or_else(|| format!("screen scheme {id} without its name"))?;
        // An issue type's own "Default" lozenge is inside the content (SPEC-0005).
        let content = item
            .iter()
            .position(|t| t.has_class("project-config-scheme-item-content"))
            .unwrap_or(item.len());
        let default = item[..content].iter().any(|t| t.has_class("aui-lozenge"));
        let mut issue_types: Vec<String> = item
            .iter()
            .filter(|t| t.has_class("project-config-issuetype-name"))
            .map(|t| text(html, t))
            .collect();
        issue_types.sort();

        let mut operations: [Option<String>; 3] = [None, None, None];
        let rows: Vec<usize> = item
            .iter()
            .enumerate()
            .filter(|(_, t)| t.name == "tr" && t.has_class("project-config-screens-screen"))
            .map(|(i, _)| i)
            .collect();
        for (r, &row) in rows.iter().enumerate() {
            let until = rows.get(r + 1).copied().unwrap_or(item.len());
            let cells = &item[row..until];
            let screen = cells
                .iter()
                .find(|t| t.has_class("project-config-screens-field-screen-id"))
                .and_then(|t| attr(t.raw, "value"))
                .ok_or_else(|| format!("screen scheme {id}: a row without its screen"))?;
            let link = cells
                .iter()
                .find(|t| t.name == "a" && t.has_class("project-config-screen"))
                .ok_or_else(|| format!("screen scheme {id}: a row without its link"))?;
            let op = attr(link.raw, "data-operation-id").unwrap_or_default();
            let slot = match op.as_str() {
                "0" => 0,
                "1" => 1,
                "2" => 2,
                other => {
                    return Err(format!(
                        "screen scheme {id}: an operation `{other}`, where 0, 1 and 2 were expected"
                    ))
                }
            };
            screen_names.insert(screen.clone(), text(html, link));
            operations[slot] = Some(screen);
        }
        let [Some(create), Some(edit), Some(view)] = operations else {
            return Err(format!(
                "screen scheme {id} does not name a screen for each of create, edit and view \
                 ({} row(s))",
                rows.len()
            ));
        };
        screen_schemes.push(ScreenSchemeUse {
            id,
            name,
            default,
            issue_types,
            create,
            edit,
            view,
        });
    }
    Ok(ScreenWiring {
        scheme: NamedId {
            id: scheme_id,
            name: scheme_name,
        },
        screen_schemes,
        screen_names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/web/10.7.4/project-screens.html"),
        )
        .unwrap()
    }

    #[test]
    fn the_fixture_page_is_the_wiring_of_the_example() {
        let w = parse(&fixture()).unwrap();
        assert_eq!(w.scheme.id, "10300");
        assert_eq!(w.scheme.name, "DC: Issue Type Screen Scheme");
        assert_eq!(w.screen_schemes.len(), 2);
        let first = &w.screen_schemes[0];
        assert_eq!(
            (first.id.as_str(), first.name.as_str(), first.default),
            ("10200", "DC: Default Screen Scheme", true)
        );
        assert_eq!(first.issue_types, ["Story", "Task"]);
        assert_eq!(
            (
                first.create.as_str(),
                first.edit.as_str(),
                first.view.as_str()
            ),
            ("10100", "10100", "10100")
        );
        let bug = &w.screen_schemes[1];
        assert!(!bug.default);
        assert_eq!(bug.issue_types, ["Bug"]);
        assert_eq!((bug.create.as_str(), bug.edit.as_str()), ("10101", "10100"));
        assert_eq!(w.screen_names["10100"], "DC Default Issue Screen");
        assert_eq!(w.screen_names["10101"], "DC Bug Create Screen");
    }

    fn page(rows: &str) -> String {
        format!(
            r#"<html><head><title>Screens - DC - Jira</title></head><body>
            <div id="project-config-panel-screens">
            <a id="project-config-screens-scheme-edit" data-id="1">e</a>
            <h4 id="project-config-scheme-name">S</h4>
            <div class="project-config-scheme-item project-config-screenScheme">
              <div class="project-config-scheme-item-header">
                <span class="project-config-screenscheme-name">One</span>
                <input class="project-config-screens-field-screen-scheme-id" value="2"/>
              </div>
              <div class="project-config-scheme-item-content">{rows}</div>
            </div></div></body></html>"#
        )
    }

    fn row(op: &str, id: &str, name: &str) -> String {
        format!(
            r#"<tr class="project-config-screens-screen">
                 <td class="project-config-screens-screen-name">
                   <input class="project-config-screens-field-screen-id" value="{id}"/>
                   <a class="project-config-screen" data-operation-id="{op}">{name}</a>
                 </td></tr>"#
        )
    }

    #[test]
    fn a_name_with_an_entity_comes_out_read() {
        let rows = format!(
            "{}{}{}",
            row("0", "7", "R&amp;D Screen"),
            row("1", "7", "R&amp;D Screen"),
            row("2", "7", "R&amp;D Screen")
        );
        let w = parse(&page(&rows)).unwrap();
        assert_eq!(w.screen_names["7"], "R&D Screen");
        assert!(!w.screen_schemes[0].default);
    }

    #[test]
    fn a_login_page_is_named_by_its_title() {
        let err =
            parse("<html><head><title>Log in - Jira</title></head><body/></html>").unwrap_err();
        assert!(err.contains("Log in - Jira"), "{err}");
    }

    #[test]
    fn a_scheme_without_all_three_operations_is_an_error() {
        let err = parse(&page(&format!(
            "{}{}",
            row("0", "7", "A"),
            row("1", "7", "A")
        )))
        .unwrap_err();
        assert!(err.contains("2 row(s)"), "{err}");
    }

    #[test]
    fn an_operation_jired_does_not_know_is_an_error() {
        let rows = format!(
            "{}{}{}",
            row("0", "7", "A"),
            row("1", "7", "A"),
            row("3", "7", "A")
        );
        assert!(parse(&page(&rows)).unwrap_err().contains("`3`"));
    }

    #[test]
    fn a_cell_whose_class_starts_like_a_row_is_not_a_row() {
        let rows = format!(
            "{}{}{}",
            row("0", "7", "A"),
            row("1", "8", "B"),
            row("2", "9", "C")
        );
        let w = parse(&page(&rows)).unwrap();
        assert_eq!(w.screen_names.len(), 3);
        assert_eq!(w.screen_schemes[0].view, "9");
    }
}
