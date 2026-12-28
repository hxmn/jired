# ADR-0034: The HTTP client tells failures apart and repeats only what is safe

**Status:** accepted

## Context

Some failures look like success or like another failure. A body that breaks off can read as empty. A sign-in
page can read as malformed JSON. A single deadline makes a slow transfer look like a dead server. The rate
limit and retry count are decision D26 (ADR-0026); this record covers how the client applies them.

## Decision

Timeouts, retries and error messages follow what actually happened to the request.

## Consequences

- `HttpClient::new` sets a read timeout, not a total one. A total deadline covered the body too, so an
  attachment that took longer than a minute could never be downloaded or uploaded.
- `send_json` accepts an empty body, which is normal for PUT and DELETE, but reports a body that breaks off.
  Read as empty, a search came back with no issues and every issue in the project was marked deleted.
- `send_json` reports a web page where JSON was asked for as an authentication error. It is a login or single
  sign-on page that a proxy put in front of the API. "Malformed JSON" sent people looking at jired.
- `post_multipart` builds the form again for each try, and repeats an upload only when Jira cannot have taken
  it, because an upload adds an attachment. The MIME type is checked once before the first try.
- `should_retry_status` leaves out 500. It usually means a bad payload, and a retry repeats the mistake.
- `retry_after` caps the wait at 120 seconds, so a hostile or misconfigured header cannot hang a command.
- `backoff` adds random jitter. A fixed function of the attempt number makes clients that failed together
  retry together.
- `Rest::search` completes a page's issues a few at a time, under the same limiter. One after another was a
  round trip each, at four a second on Data Center.
- `get_document` sends its own `Accept`. `reqwest` fills in a default header only where the request left it out.
- `status_error` says what jired was doing and what the server answered; the REST path stays in `details`.
  A 404 on a probe endpoint means the URL is not a Jira, which is not the same as a missing issue. A 404 on an
  issue is the user's input. A 429 tells the caller to wait and run again, not to report a bug.
- `network_error` shows the innermost cause. The whole `reqwest` chain repeats the URL and the layer names.
