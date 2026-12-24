//! The variables of the environment. It is `utils/env.py`.

use serde_json::Value;

use crate::{
    python::{integer, is_true, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
    },
    step::Step,
};

pub(super) const RULES: &[Rule] = &[
    plain!("utils.env:is_truthy_value", &[], |call, value: Value| {
        let default: bool = call.get("default")?;
        is_truthy(&value, default)
    }),
    flow!(
        "utils.env:env_int",
        |call, key: String, default: Value| async {
            let text = var(&Live::name(call, ENVIRON), &key).await?;
            let number = text.and_then(|text| integer(strip(&text)));
            Ok::<_, crate::rules::HermesError>(number.map_or(default, Value::from))
        }
    )
    .alone(),
    flow!(
        "utils.env:env_var_enabled",
        |call, name: String, default: String| async {
            let text = var(&Live::name(call, ENVIRON), &name).await?;
            Ok::<_, crate::rules::HermesError>(is_truthy(&text.unwrap_or(default).into(), false))
        }
    )
    .alone(),
];

pub(crate) const ENVIRON: &str = "os:environ";

/// Whether a setting says yes. A text says it with one of four words.
pub(crate) fn is_truthy(value: &Value, default: bool) -> bool {
    match value {
        Value::Null => default,
        Value::String(text) => {
            let word = strip(text).to_lowercase();
            ["1", "true", "yes", "on"].contains(&word.as_str())
        }
        value => is_true(value),
    }
}

/// The variable with this name, also when it is empty. `near` is any object of the same call.
pub(crate) async fn var(near: &Live<'_>, name: &str) -> Step<Option<String>> {
    near.other(ENVIRON).call("get", [name]).await
}

/// The variable without the space around it. It is empty when there is none.
pub(crate) async fn word(near: &Live<'_>, name: &str) -> Step<String> {
    let text = var(near, name).await?;
    Ok(text.map_or_else(String::new, |text| strip(&text).to_owned()))
}
