# End-to-end scenarios

What jired is tested to do from the outside, one file per scenario.

SCENARIO-0001 and SCENARIO-0002 are runbooks for a live Jira server. A person or an agent
runs them by hand, and their results go in [runs/](runs/).

Every other scenario is automated: `tests/e2e/scenario_NNNN_summary.rs` has the same number
and tests it against recorded fixtures. `make e2e` runs the fast ones and `make e2e-all`
runs them all. `tests/conventions.rs` checks that each has its module and each module its
scenario.

A scenario that is no longer tested moves to `obsolete/`. A new one takes the highest number
ever used here plus one.
