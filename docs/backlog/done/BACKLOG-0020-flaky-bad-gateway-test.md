# BACKLOG-0020: A retry test fails about once in 60 runs

`api::http::tests::a_read_is_retried_through_a_bad_gateway` sometimes counts 14
requests where it expects 12. It failed once in 60 runs on its own, with the
client's code unchanged since 0.48.3. Which layer sends the extra requests is
not known: jired's own retry loop, or the HTTP library's connection pool. If it is
the library, a call jired means to send once could go out twice.

**Done 2026-12-29.** Neither: another program on the machine sends a `GET /` to every
port that starts listening on loopback, and the test server counted it. It now
counts only requests that carry jired's user agent.
