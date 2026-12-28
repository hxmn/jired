# SPEC-0005: Data Center web pages jired reads

Scope: the Move wizard and the project screens page, which are HTML and not REST.

## Moving a sub-task

- Cloud takes a new `parent` as an ordinary field edit. Data Center has no REST route for it, so
  `Rest::move_subtask_parent` drives the Move wizard there.
- The wizard needs cookies twice. The session cookie carries its state between the two steps, and the XSRF cookie is
  checked against the form's `atl_token`. `HttpClient::new` turns the cookie store on for this alone.
- An unauthenticated request lands on the session-timeout page, served as HTTP 200 and without the wizard's form.
  `wizard::move_subtask_parent` therefore requires the form in the first reply. Version 0.4.0 took "no form" for
  "finished".
- After a step is posted, a page without the wizard's form means the wizard is over. The issue page it ends on
  has other forms of its own.
- Jira answers a step it refuses with the same form again, around its complaint. The usual cause is a parent it will
  not accept. A form action seen twice is reported as a refusal.
- A form's `action` is relative to the page it is on. Joined to the configured URL, `MoveSubTaskParent.jspa` named the
  host `jira.corp.exampleMoveSubTaskParent.jspa`.
- The new parent goes in on the step that asks for it. Later steps are confirmations that carry it in hidden fields.
- Any other page is not reported as a sign-in problem, because "sign in again" would mislead the reader.

## Reading a form

- Tag and attribute names are case-insensitive and values are not. `Form::find` searches an ASCII-lowercased copy and
  reads values from the original, so the two must keep the same offsets.
- A browser does not submit an unticked checkbox. `web::controls` leaves it out, because sending it would turn a
  default off into a default on.
- An attribute without a value, such as `checked`, is reported as an empty one, so that it can be found.
- The XSRF check matches the token only when its HTML entities are unescaped.
- Jira marks its messages with a class that contains `error`. `web::complaint` looks there.

## Project screens page

- The page marks the default screen scheme with a lozenge in the scheme's header. An issue type has its own "Default"
  lozenge inside the content, which says nothing about the scheme. `project_screens::parse` looks only before the content.
- Cells have classes that begin with the row's class, `project-config-screens-screen`, so classes are matched whole.
