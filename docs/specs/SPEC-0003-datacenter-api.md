# SPEC-0003: The Data Center REST API

[datacenter/10.7.4/](datacenter/10.7.4/) holds five WADLs a Jira Data Center
10.7.4 publishes of itself: the platform API, the Agile API, the session
endpoints, and the project-settings and workflow-designer modules. The host is
replaced by a reserved name; otherwise they are the server's bytes.

How jired uses them is in [architecture.md](../architecture.md), and why the
route table is written by hand in
[ADR-0027](../adrs/ADR-0027-data-center-routes-are-a-checked-table.md).
`src/api/datacenter/routes/tests.rs` checks the table against these files.
`jired fetch-spec` downloads the same description from another server.
