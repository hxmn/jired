# SCENARIO-0013: Reports

Tests: `tests/e2e/scenario_0013_reports.rs`, run by `make e2e`.

In a pulled workspace with booked time.

1. Run `jired report issues`, from the files and from the server.
2. Run `jired report time`, for all days and for a window of dates.
3. Stage a booking and run the time report again.

Expected:

- Issues are counted in a matrix, and time is totalled for everyone who booked it.
- Only the days asked for count, and staged bookings are counted and said to be staged.
- Without a terminal the report is printed as a table.
