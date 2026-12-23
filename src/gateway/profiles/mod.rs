//! More than one profile in one gateway, the HTTP interface and the webhooks.

mod headers;
mod http;
mod regex;
mod secrets;
mod webhook;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    webhook::batch::RULES,
    webhook::coalesce::RULES,
    webhook::delivery::RULES,
    webhook::filters::RULES,
    webhook::identity::RULES,
    webhook::mcp::RULES,
    webhook::replay::RULES,
    webhook::request::RULES,
    webhook::routes::RULES,
    webhook::signature::RULES,
    webhook::template::RULES,
];
