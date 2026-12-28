# ADR-0033: The credential goes only to the configured server

**Status:** accepted

## Context

A payload can name any URL: an attachment's content URL and a form's `action` are whatever the server
sends. A header set as a client-wide default goes with every request, whatever its host. The token can also
leak through logs, debug output and freed memory.

## Decision

The `Authorization` header is added per request, and only when the URL has the configured server's scheme,
host and port. Request content is logged only at the most verbose level.

## Consequences

- `HttpClient::new` keeps the credential out of the default headers. `HttpClient::request` adds it. This
  prevents the token from reaching a host named by a payload.
- `HttpClient::post_form` does not follow a form that posts to another origin, with or without a credential.
  The page is the server's, and the form is the page's to aim.
- `HttpClient::status_error` treats a 401 after a redirect to another origin as a problem with the URL. The
  usual case is `http://` redirected to `https://`: the client drops the credential when it crosses sites.
  Blaming the token sent people to create a new one that failed the same way. The error is still an
  authentication error, and names the URL to use.
- `send_json` and `post_form` log bodies and form values at `-vv` only. They can carry issue content: a form
  names the issue and its new parent. A token never travels in a JSON body. Method and path are logged at
  `-v`, so finding out whether a call was made does not need the source.
- `auth_header` builds the header from strings that are wiped when dropped, so the token does not stay in
  freed memory. It marks the header sensitive, because the encoded form contains the token and `reqwest`
  would otherwise print it in debug output.
