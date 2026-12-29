//! Jira's own web pages, read and posted as a browser would.
//!
//! What the REST API does not offer, a Data Center does through the forms of
//! its web actions: the Move wizard behind a sub-task's parent today, the admin
//! screens later. Three rules keep that honest across versions, and every
//! caller keeps them:
//!
//! - **The form is read rather than assumed.** What goes back is every field
//!   the page declared — its XSRF token among them — with the caller's answer
//!   written over the one field it names.
//! - **A page that is not the expected form is an error naming where the
//!   request landed**: a login page, a session-timeout page or a secure
//!   administrator prompt all answer HTTP 200, so the URL is the diagnosis.
//! - **A step that answers with itself is a refusal**, carrying the page's own
//!   complaint ([`complaint`]).
//!
//! This holds the markup half — finding a form, reading its controls, pulling
//! text out of a page. The requests are [`crate::api::http::HttpClient`]'s.

pub(crate) mod project_screens;

/// One HTML form, as the page declared it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Form {
    pub(crate) action: String,
    /// Every named control, in the order they appeared.
    pub(crate) fields: Vec<(String, String)>,
}

impl Form {
    /// The first form on the page whose `action` names `wanted`.
    ///
    /// Jira pages carry forms jired has no business in — the header's search
    /// box, the dashboard's gadgets — so the wizard is found by what it posts
    /// to rather than by being first.
    #[expect(clippy::string_slice, reason = "ADR-0088")]
    pub(crate) fn find(html: &str, wanted: &str) -> Option<Self> {
        // ASCII-only, so offsets stay in step with the original (SPEC-0005).
        let lower = html.to_ascii_lowercase();
        let mut at = 0;
        while let Some(start) = lower[at..].find("<form").map(|i| i + at) {
            let tag_end = lower[start..].find('>').map(|i| i + start)?;
            at = tag_end;
            let action = attr(&html[start..tag_end], "action").unwrap_or_default();
            if action.contains(wanted) {
                let end = lower[tag_end..]
                    .find("</form>")
                    .map_or(html.len(), |i| i + tag_end);
                return Some(Self {
                    action,
                    fields: controls(&html[tag_end..end]),
                });
            }
        }
        None
    }

    /// What to post back: everything the form declared, with `answer` written
    /// over the field it names.
    ///
    /// Sending the whole form rather than a hand-written payload is what keeps
    /// this working across versions: the `atl_token` the XSRF check wants, the
    /// issue id, and whatever else a given Jira threads through its wizard all
    /// travel because the page asked for them, not because jired knew to.
    pub(crate) fn submission(&self, answer: Option<(&str, &str)>) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.fields.clone();
        if let Some((name, value)) = answer {
            match out.iter_mut().find(|(n, _)| n == name) {
                Some(field) => field.1 = value.to_string(),
                None => out.push((name.to_string(), value.to_string())),
            }
        }
        out
    }
}

/// The named controls of a form body: inputs and buttons, submit included.
///
/// The submit button matters as much as the hidden fields do — a webwork action
/// dispatches on which one was pressed, so a payload without it is a step Jira
/// does not recognize. Only one is taken, and never a cancel: a form that
/// offers both would otherwise be submitted as both at once.
#[expect(clippy::string_slice, reason = "ADR-0088")]
pub(crate) fn controls(body: &str) -> Vec<(String, String)> {
    let lower = body.to_ascii_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut submitted = false;
    let mut at = 0;
    while let Some(start) = next_control(&lower, at) {
        let end = lower[start..].find('>').map_or(body.len(), |i| i + start);
        let tag = &body[start..end];
        at = end;

        let Some(name) = attr(tag, "name").filter(|n| !n.is_empty()) else {
            continue;
        };
        let kind = attr(tag, "type").unwrap_or_default().to_ascii_lowercase();
        let value = attr(tag, "value").unwrap_or_default();
        match kind.as_str() {
            "submit" | "button" if submitted || name.eq_ignore_ascii_case("cancel") => {}
            "submit" | "button" => {
                submitted = true;
                out.push((name, value));
            }
            // Browsers leave an unticked box out; sending it would turn it on (SPEC-0005).
            "checkbox" | "radio" if attr(tag, "checked").is_none() => {}
            _ => out.push((name, value)),
        }
    }
    out
}

/// The value of one attribute of an HTML tag.
///
/// Attribute names are matched on a word boundary, so `action` does not find
/// itself inside `formaction`.
#[expect(clippy::string_slice, reason = "ADR-0088")]
pub(crate) fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|i| i + from) {
        from = at + name.len();
        let before_ok = tag[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
        let after = tag[from..].trim_start();
        if !before_ok {
            continue;
        }
        let Some(after) = after.strip_prefix('=') else {
            return Some(String::new());
        };
        let after = after.trim_start();
        let value = match after.chars().next() {
            Some(quote @ ('"' | '\'')) => after[1..].split(quote).next().unwrap_or_default(),
            _ => after.split_whitespace().next().unwrap_or_default(),
        };
        return Some(unescape(value));
    }
    None
}

/// The entities an attribute value can carry. Jira writes `&#39;` for an
/// apostrophe and `&amp;` for the ampersand in a query string, and a token that
/// arrived with either intact is a token the server will not recognize.
pub(crate) fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Where the next `<input>` or `<button>` starts, whichever comes first.
#[expect(clippy::string_slice, reason = "ADR-0088")]
pub(crate) fn next_control(lower: &str, from: usize) -> Option<usize> {
    let find = |tag: &str| lower[from..].find(tag).map(|i| i + from);
    match (find("<input"), find("<button")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// What a re-rendered wizard step is complaining about.
///
/// Best effort by design: the message is the difference between "Jira would not
/// move it" and "Jira would not move it: the parent must be in the same
/// project", and a version whose markup this does not recognize still gets the
/// first half.
#[expect(clippy::string_slice, reason = "ADR-0088")]
pub(crate) fn complaint(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("error").map(|i| i + from) {
        from = at + "error".len();
        let Some(open) = html[..at].rfind('<') else {
            continue;
        };
        let Some(tag_end) = html[at..].find('>').map(|i| i + at) else {
            continue;
        };
        if !html[open..at].contains("class") {
            continue;
        }
        let text = strip_tags(&html[tag_end + 1..]);
        if !text.is_empty() {
            return Some(crate::project::naming::truncate(&text, 200));
        }
    }
    None
}

/// The first line of readable text in a fragment of HTML.
pub(crate) fn strip_tags(html: &str) -> String {
    let mut text = String::new();
    let mut depth = 0usize;
    for c in html.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
        if text.len() > 400 {
            break;
        }
    }
    unescape(text.split_whitespace().collect::<Vec<_>>().join(" ").trim())
}

/// Where a request for a web page was sent instead, when it was sent to sign
/// in: Jira answers a web action it will not serve this credential with the
/// login or the session-timeout page, as HTTP 200.
pub(crate) fn signed_out(landed: &str) -> bool {
    let landed = landed.to_ascii_lowercase();
    ["sessiontimeout", "login.jsp", "/login?", "os_destination"]
        .iter()
        .any(|marker| landed.contains(marker))
}

/// What an admin page did with the request: answered, asked for secure
/// administrator access, or sent it to sign in.
pub(crate) fn admin_page(page: &crate::api::http::WebPage) -> crate::api::model::AdminPage {
    use crate::api::model::AdminPage;
    if page.html.contains("WebSudoAuthenticate") {
        AdminPage::WebSudo
    } else if signed_out(&page.url) {
        AdminPage::Bounced
    } else {
        AdminPage::Open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// A proxy can answer with any page, cut off anywhere.
        #[test]
        fn no_page_panics_the_readers(
            pieces in prop::collection::vec(prop::sample::select(vec![
                "<", ">", "</", "<form", "</form", "<input ", "<select ", "<textarea", "<option", "<title",
                "<!--", "-->", " action=", " name=", " value=", " class=", "error", "aui-lozenge", "\"", "'",
                "é", "İ", "&amp;", "&#", ";", " ", "x", "project-config-panel-screens", " id=", "<tr", "<div",
                "project-config-screenScheme",
            ]), 0..32)
        ) {
            let html = pieces.concat();
            let _ = Form::find(&html, "x");
            let _ = controls(&html);
            let _ = attr(&html, "name");
            let _ = complaint(&html);
            let _ = strip_tags(&html);
            let _ = unescape(&html);
            let _ = project_screens::parse(&html);
        }
    }

    /// A page shaped like the ones Jira serves: a header form nothing here may
    /// touch, then the one wanted.
    const STEP_ONE: &str = r#"
        <html><body>
        <form action="/secure/QuickSearch.jspa" method="get">
          <input type="text" name="searchString" value="">
          <input type="submit" name="Search" value="Search">
        </form>
        <form name="jiraform" action="MoveSubTaskParent.jspa" method="post">
          <input type="hidden" name="atl_token" value="BXTU-9RCF-BJLC-QQ7M|3f2&amp;b|lout">
          <input type="hidden" name="id" value="10412">
          <input type="text" name="parentIssue" id="parentIssue" value="DC-77">
          <input type="checkbox" name="sendMail" value="true">
          <input type="submit" name="Next" id="next_submit" value="Next &gt;&gt;">
          <input type="submit" name="cancel" value="Cancel">
        </form>
        </body></html>"#;

    #[test]
    fn the_wizard_form_is_found_past_the_ones_around_it() {
        let form = Form::find(STEP_ONE, "MoveSubTask").expect("the wizard form");
        assert_eq!(form.action, "MoveSubTaskParent.jspa");
        assert_eq!(
            form.fields,
            vec![
                ("atl_token".into(), "BXTU-9RCF-BJLC-QQ7M|3f2&b|lout".into()),
                ("id".into(), "10412".into()),
                ("parentIssue".into(), "DC-77".into()),
                ("Next".into(), "Next >>".into()),
            ]
        );
    }

    /// What actually goes out: the page's own fields, with the new parent
    /// written over the one it came with.
    #[test]
    fn the_answer_replaces_the_field_it_names() {
        let form = Form::find(STEP_ONE, "MoveSubTask").unwrap();
        let sent = form.submission(Some(("parentIssue", "DC-78")));
        assert!(
            sent.contains(&("parentIssue".into(), "DC-78".into())),
            "{sent:?}"
        );
        assert_eq!(
            sent.iter().filter(|(n, _)| n == "parentIssue").count(),
            1,
            "the old value is replaced, not accompanied: {sent:?}"
        );
        assert!(sent.iter().any(|(n, _)| n == "atl_token"), "{sent:?}");

        assert_eq!(form.submission(None), form.fields);
    }

    /// A step whose field the page does not declare still goes out: a version
    /// that renames the picker is a failure jired can see, not one it causes.
    #[test]
    fn an_undeclared_field_is_added_rather_than_dropped() {
        let html = r#"<form action="MoveSubTaskConfirm.jspa">
                        <input type="hidden" name="id" value="1">
                      </form>"#;
        let sent = Form::find(html, "MoveSubTask")
            .unwrap()
            .submission(Some(("parentIssue", "DC-78")));
        assert_eq!(
            sent,
            vec![
                ("id".into(), "1".into()),
                ("parentIssue".into(), "DC-78".into())
            ]
        );
    }

    #[test]
    fn a_page_without_the_wizard_is_the_end_of_it() {
        assert_eq!(
            Form::find("<html><body>DC-79</body></html>", "MoveSubTask"),
            None
        );
        let browse = r#"<form action="/secure/CommentAssignIssue!default.jspa"></form>"#;
        assert_eq!(Form::find(browse, "MoveSubTask"), None);
    }

    #[test]
    fn attributes_are_read_whole_and_on_word_boundaries() {
        let tag = r#"<input formaction="/other" name='parentIssue' value="DC-1" checked>"#;
        assert_eq!(attr(tag, "action").as_deref(), None);
        assert_eq!(attr(tag, "formaction").as_deref(), Some("/other"));
        assert_eq!(attr(tag, "name").as_deref(), Some("parentIssue"));
        assert_eq!(attr(tag, "checked").as_deref(), Some(""));
        assert_eq!(attr(tag, "type").as_deref(), None);
    }

    /// A ticked box is what the user's Jira has configured, and dropping it
    /// would quietly turn "notify watchers" off on every move.
    #[test]
    fn a_ticked_box_is_submitted() {
        let html = r#"<form action="MoveSubTaskParent.jspa">
            <input type="checkbox" name="sendMail" value="true" checked="checked">
        </form>"#;
        let form = Form::find(html, "MoveSubTask").unwrap();
        assert_eq!(form.fields, vec![("sendMail".into(), "true".into())]);
    }

    #[test]
    fn an_admin_page_is_told_from_the_prompt_and_the_login_page() {
        use crate::api::http::WebPage;
        use crate::api::model::AdminPage;
        let page = |url: &str, html: &str| WebPage {
            url: url.into(),
            html: html.into(),
            new_session: false,
        };
        let at = "https://jira.corp.example/secure/admin/ViewFieldScreens.jspa";
        assert_eq!(admin_page(&page(at, "<h2>Screens</h2>")), AdminPage::Open);
        assert_eq!(
            admin_page(&page(
                at,
                r#"<form action="/secure/admin/WebSudoAuthenticate.jspa">"#
            )),
            AdminPage::WebSudo
        );
        assert_eq!(
            admin_page(&page(
                "https://jira.corp.example/login.jsp?os_destination=x",
                ""
            )),
            AdminPage::Bounced
        );
    }

    #[test]
    fn the_servers_complaint_is_pulled_out_of_the_re_rendered_form() {
        let html = r#"<div class="aui-message error">
                        <p>The parent issue <b>DC-900</b> does not exist.</p>
                      </div>"#;
        assert_eq!(
            complaint(html).as_deref(),
            Some("The parent issue DC-900 does not exist.")
        );
        assert_eq!(complaint("<div>all fine</div>"), None);
    }
}
