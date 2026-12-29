# SCENARIO-0020: Custom fields

Tests: `tests/e2e/scenario_0020_custom_fields.rs`, run by `make e2e`.

In a pulled workspace whose instance has custom fields.

1. Read custom fields, story points and a due date from the files.
2. Edit them, clear one, and push.
3. Set a field to be ignored and pull; leave it in one file and push.

Expected:

- Fields appear by name in a form a person can edit, and computed ones stay out.
- The push sends the shape Jira expects, to the instance's own field.
- The ignored field leaves the files, and one left behind is reported and not pushed.
