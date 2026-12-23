//! What happens to a message while the chat has a turn.

mod reply;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[reply::RULES];
