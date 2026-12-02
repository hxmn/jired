//! Data Center's Move wizard: re-parenting a sub-task through the web action
//! behind the Move dialog [M1.6, M6.2].
//!
//! Everything here reads and posts HTML rather than JSON, which is why it is
//! its own file: the REST client next door has no business knowing what a
//! form control is, and this has no business knowing what a route table is.

use crate::api::datacenter::web::{complaint, Form};
use crate::api::http::HttpClient;
use crate::error::{JiredError, Result};

/// Where the Move wizard starts for a sub-task.
const WIZARD_ENTRY: &str = "/secure/MoveSubTaskParent!default.jspa?id=";

/// What every step of that wizard has in its `action`, and nothing else on a
/// Jira page does.
const WIZARD: &str = "MoveSubTask";

/// The form field holding the new parent.
const PARENT_FIELD: &str = "parentIssue";

/// How many steps to follow before deciding the wizard is not one.
///
/// Jira's is two — choose the parent, confirm — and a version that adds one
/// still finishes well inside this. The bound is what stops a page that keeps
/// answering with a form from becoming a loop.
const MAX_STEPS: usize = 4;

/// Re-parent a sub-task by driving the wizard the Move dialog drives.
///
/// Data Center has no REST call for this. `PUT /issue` accepts a sub-task's
/// `parent`, answers 204 and leaves the parent where it was
/// ([JRASERVER-68763], open since 2018), and the only other route Atlassian
/// offers is a ScriptRunner endpoint — an app, not something jired can assume.
/// So this posts the same forms a browser would: fetch the step, send back
/// every field it declared with `parentIssue` filled in, and follow Jira's
/// redirect to the next one.
///
/// It is a web action, so it is unversioned and undocumented, and an upgrade
/// can move it. Two things make that survivable. The forms are read rather
/// than assumed — jired sends what the page says it wants, including the
/// `atl_token` that its XSRF check is made of — and success is never taken on
/// the wizard's word: `push` re-reads the issue afterwards and fails the
/// operation if the parent did not actually move.
///
/// [JRASERVER-68763]: https://jira.atlassian.com/browse/JRASERVER-68763
pub async fn move_subtask_parent(
    http: &HttpClient,
    key: &str,
    issue_id: &str,
    parent: &str,
) -> Result<()> {
    let mut page = http.get_page(&format!("{WIZARD_ENTRY}{issue_id}")).await?;
    // The first reply has to be the wizard. Only once a step has been posted
    // does a page without a form mean the wizard is over — before that it means
    // jired never reached one, and 0.4.0 read the difference the wrong way
    // round: an unauthenticated request lands on the session-timeout page,
    // Jira serves it as HTTP 200, and "no form here" was taken for "finished".
    if Form::find(&page.html, WIZARD).is_none() {
        return Err(not_the_wizard(key, &page.url));
    }

    // The new parent goes in on the step that asks for it; the steps after it
    // are confirmations, which carry the answer along in their hidden fields.
    let mut answer = Some(parent);
    let mut posted: Vec<String> = Vec::new();

    for _ in 0..MAX_STEPS {
        let Some(form) = Form::find(&page.html, WIZARD) else {
            // No wizard form left on the page: Jira has sent us back to the
            // issue, which is what finishing looks like.
            return Ok(());
        };
        // A step that answers with itself is Jira re-rendering the form around
        // its own complaint — the parent it will not accept, most often.
        if posted.contains(&form.action) {
            return Err(refused(key, parent, complaint(&page.html)));
        }
        let fields = form.submission(answer.take().map(|p| (PARENT_FIELD, p)));
        posted.push(form.action.clone());
        // The action is the form's, relative to the page it is on: joined to
        // the configured URL instead, `MoveSubTaskParent.jspa` named a host
        // `jira.corp.exampleMoveSubTaskParent.jspa`.
        let target = reqwest::Url::parse(&page.url)
            .and_then(|at| at.join(&form.action))
            .map_err(|e| {
                JiredError::unsupported_server(format!(
                    "{key}: the Move wizard's form posts to `{}`, which is not a URL: {e}",
                    form.action
                ))
            })?;
        page = http.post_form(target.as_str(), &fields).await?;
    }

    Err(
        JiredError::unsupported_server(format!("{key}: Jira's Move wizard did not finish"))
            .with_detail("issue", key.to_string())
            .with_detail("parent", parent.to_string())
            .with_detail("steps", MAX_STEPS)
            .with_hint("move the sub-task in Jira and run `jired pull`"),
    )
}

/// The wizard was asked for and something else answered.
///
/// The page jired landed on is the whole diagnosis, so it goes in the message
/// rather than into a debug log nobody has running when it happens: Jira
/// redirects an unauthenticated web request to its session-timeout page and
/// answers 200, so the status line says nothing and the URL says everything.
fn not_the_wizard(key: &str, landed: &str) -> JiredError {
    let signed_out = ["sessiontimeout", "login.jsp", "/login?", "os_destination"]
        .iter()
        .any(|marker| landed.to_ascii_lowercase().contains(marker));

    if signed_out {
        return JiredError::auth(format!(
            "{key}: the credential does not authenticate Jira's web pages — the \
             Move wizard answered with {landed}"
        ))
        .with_detail("issue", key.to_string())
        .with_detail("landed_on", landed.to_string())
        .with_hint(
            "a personal access token authenticates the REST API only; \
             re-authenticate with `jired init --force --auth basic` if the \
             instance allows it, or move the sub-task in Jira and run `jired pull`",
        );
    }

    JiredError::unsupported_server(format!(
        "{key}: Jira did not serve the Move wizard — the request for it answered \
         with {landed}"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("landed_on", landed.to_string())
    .with_hint(
        "the account may lack the Move Issues permission, or this Jira spells \
         the wizard differently; move the sub-task in Jira and run `jired pull`",
    )
}

fn refused(key: &str, parent: &str, why: Option<String>) -> JiredError {
    let message = match &why {
        Some(why) => format!("{key}: Jira would not move it under {parent}: {why}"),
        None => format!("{key}: Jira would not move it under {parent}"),
    };
    JiredError::usage(message)
        .with_detail("issue", key.to_string())
        .with_detail("parent", parent.to_string())
        .with_hint(
            "check that the parent exists, is in the same project, and is not \
             itself a sub-task",
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page shaped like the one Jira serves: a header form jired must not
    /// touch, then the wizard step.
    const STEP_ONE: &str = r##"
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
        </body></html>"##;

    /// The reported failure: a PAT reaches Jira, Jira bounces the web action to
    /// its session-timeout page, and serves that as HTTP 200. What names the
    /// cause is where the request landed, so that is what the error carries.
    #[test]
    fn a_session_timeout_page_is_named_as_the_credential_it_is() {
        let e = not_the_wizard(
            "TSK-148",
            "https://jira.example/secure/SessionTimeoutMessage.jspa",
        );
        assert_eq!(e.kind.as_str(), "auth");
        assert!(e.message.contains("SessionTimeoutMessage.jspa"), "{e}");
        assert!(e.message.contains("web pages"), "{e}");
        assert!(e.hint.as_deref().unwrap().contains("--auth basic"), "{e}");

        // Anything else that is not the wizard is a different problem, and
        // guessing "sign in again" at it would send the reader the wrong way.
        let other = not_the_wizard("TSK-148", "https://jira.example/browse/TSK-148");
        assert_eq!(other.kind.as_str(), "unsupported_server");
        assert!(other.message.contains("/browse/TSK-148"), "{other}");
    }

    /// The form's action is relative to the page it is on, which on a Jira
    /// with a context path is under it: joined to the configured URL, it named
    /// another host.
    #[tokio::test]
    async fn a_relative_action_is_posted_beside_the_page() {
        use crate::api::loopback::{self, Reply};
        let (url, seen) = loopback::serve(|r| {
            let html = if r.method == "GET" {
                STEP_ONE
            } else {
                "<html><body>done</body></html>"
            };
            Reply::With(
                200,
                vec!["Content-Type: text/html".into()],
                html.to_string(),
            )
        });
        let http = loopback::client(&format!("{url}/jira"), crate::api::Deployment::DataCenter);
        move_subtask_parent(&http, "DC-78", "10412", "DC-80")
            .await
            .unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[1].method, "POST");
        assert_eq!(seen[1].path, "/jira/secure/MoveSubTaskParent.jspa");
        assert!(String::from_utf8_lossy(&seen[1].body).contains("parentIssue=DC-80"));
    }

    /// A form that posts to another site is not followed.
    #[tokio::test]
    async fn a_form_aimed_at_another_site_is_refused() {
        use crate::api::loopback::{self, Reply};
        let (url, seen) = loopback::serve(|_| {
            let html = STEP_ONE.replace(
                "\"MoveSubTaskParent.jspa\"",
                "\"https://elsewhere.example/MoveSubTaskParent.jspa\"",
            );
            Reply::With(200, vec!["Content-Type: text/html".into()], html)
        });
        let http = loopback::client(&url, crate::api::Deployment::DataCenter);
        let err = move_subtask_parent(&http, "DC-78", "10412", "DC-80")
            .await
            .unwrap_err();
        assert!(err.message.contains("elsewhere.example"), "{}", err.message);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
