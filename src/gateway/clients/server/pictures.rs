//! The requests that add a picture, a sound, a video or the pages of a PDF to the next message of a chat.

use serde_json::{Map, Value, json};

use super::own;
use crate::gateway::{
    busy::{NONE, add_to, made},
    clients::module,
    commands::step::{Step, except, is_a},
    python::{is_true, repr, str_of, strip, words},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.methods_prompt:_.clipboard.paste", |call| {
        Request::answer(call, async |request| request.paste().await)
    }),
];
