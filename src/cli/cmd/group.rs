//! `jired groups` and `jired group` — groups in the server's directory.
//!
//! A GROUP is named by its name, matched whole and ignoring case. Cloud also
//! gives a group an id, and the calls there name it by that, since names can
//! repeat on Cloud; the id is looked up from the name.

use crate::api::{GroupRef, JiraApi};
use crate::error::{JiredError, Result};

/// The group a GROUP argument names, or the refusal for one the server does
/// not have.
pub(crate) fn find(client: &dyn JiraApi, name: &str) -> Result<GroupRef> {
    crate::api::block_on(client.find_group(name))?.ok_or_else(|| no_such_group(name))
}

pub(crate) fn no_such_group(name: &str) -> JiredError {
    JiredError::usage(format!("no group named `{name}`"))
        .with_detail("group", name.to_string())
        .with_hint(format!("jired groups {name}"))
}
