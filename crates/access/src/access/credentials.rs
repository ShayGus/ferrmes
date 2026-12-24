//! The keys of a chat app in the environment. Each plugin of an app has a small table with the names of its variables,
//! and these steps bring them into the settings. It is `gateway/platform_env.py` of Hermes.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    adapters::{flag, text},
    ask::{Done, ask, make, must, things},
    environment::{app_settings, enable, find},
    settings::HomeChannel,
    source::App,
    variables::is_value_error,
};
use crate::{
    python::{NoValue, parse, quoted, strip, whole_number},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{HermesPath, Tuple, is_true, members},
    },
};

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.platform_env:", $name), &[], |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.platform_env:csv_list", &[], |call| {
        Some(list(&call.get::<String>("value")?).into())
    }),
    flow!("int_or", |call| async {
        let near = Live::argument(&call, "default");
        let known = json!({"default": near});
        near.callback(READ_NUMBER, known, &["raw"])
            .await
            .map(|function| json!(function))
    }),
    inner!(READ_NUMBER, |call| read_number(call)),
    flow!("home_step", |call| {
        step(
            &call,
            "env_home_channel",
            &["platform", "env_base", "strip"],
        )
    }),
    flow!("reply_mode_step", |call| {
        step(&call, "env_reply_mode", &["platform", "env"])
    }),
    Rule::plain("gateway.platform_env:strip_slash", &[], |call| {
        Some(call.get::<String>("value")?.trim_end_matches('/').into())
    }),
    Rule::plain("gateway.platform_env:strip_lower", &[], |call| {
        Some(strip(&call.get::<String>("value")?).to_lowercase().into())
    }),
    Rule::plain("gateway.platform_env:mention_patterns", &[], |call| {
        let text: String = call.get("value")?;
        match parse(&text) {
            Ok(value) => Some(value.into()),
            Err(NoValue::Broken) => Some(list(&text.replace('\n', ",")).into()),
            Err(NoValue::OnlyPython) => None,
        }
    }),
    flow!("csv_extras", |call| async {
        let extra = Live::argument(&call, "extra");
        for row in things(&extra, json!(Live::argument(&call, "spec"))).await? {
            let (key, text): (String, String) = (row.value(0).await?, row.value(1).await?);
            put_list(&extra, &key, &text).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!("env_first", |call| first(&Live::argument(&call, "envs"))),
    flow!("env_extras", |call| async {
        let extra = Live::argument(&call, "extra");
        let must_strip = call.get("strip").as_ref().is_some_and(is_true);
        put_all(&extra, &Live::argument(&call, "spec"), must_strip).await
    }),
    flow!("env_home_channel", |call| async {
        let settings = Live::argument(&call, "config");
        let app = Live::argument(&call, "platform").field("").await?;
        let name: String = Live::argument(&call, "env_base").field("").await?;
        let must_strip = call.get("strip").as_ref().is_some_and(is_true);
        put_home(&settings, app, &name, must_strip).await
    }),
    flow!("env_reply_mode", |call| async {
        let settings = Live::argument(&call, "config");
        let mode = variable(&settings, &json!(Live::argument(&call, "env")), "").await?;
        let mode = mode.to_lowercase();
        if ["off", "first", "all"].contains(&mode.as_str()) {
            let app = Live::argument(&call, "platform").field("").await?;
            app_settings(&settings, &app)
                .await?
                .set("reply_to_mode", mode)
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!("enable_from_env", |call| async {
        let settings = Live::argument(&call, "config");
        let app = Live::argument(&call, "platform").field("").await?;
        enable(&settings, &app, false, true)
            .await
            .map(|own| json!(own))
    }),
    flow!("EnvCred.__call__", |call| take(&call)),
    flow!("bundled_sibling", |call| load_file(&call)),
    flow!("bundled_env_rows", |call| async {
        let near = Live::argument(&call, "name");
        let Some(file) = make(&near, SIBLING, json!([near])).await? else {
            return Ok(Value::Null);
        };
        let rows = [
            tuple(&file, "ENV_OVERRIDES").await?,
            tuple(&file, "ENV_ENABLE_CREDENTIALS").await?,
        ];
        Ok::<_, HermesError>(json!(Tuple { items: rows }))
    }),
    flow!("bundled_authz", |call| async {
        let near = Live::argument(&call, "name");
        names_of_access(&near, json!(near))
            .await
            .map(|names| json!(names))
    }),
    flow!("authz_field", |call| async {
        let field: String = call.get("field").unwrap_or_default();
        if call
            .get::<Value>("entry")
            .is_none_or(|entry| !entry.is_null())
        {
            let own = Live::argument(&call, "entry");
            if flag(&own, &field).await? {
                return Ok(json!(own.child(&field).await?));
            }
        }
        let near = Live::argument(&call, "name");
        let name: Value = call.get("name").unwrap_or_default();
        let name = if is_true(&name) {
            text(&near, &name).await?
        } else {
            String::new()
        };
        let names = names_of_access(&near, strip(&name).to_lowercase().into()).await?;
        names.call::<Value>("get", json!([field])).await
    }),
];

const SIBLING: &str = "gateway.platform_env:bundled_sibling";
const READ_NUMBER: &str = "gateway.platform_env:int_or.<locals>.parse";

/// A text without a number gives the default.
async fn read_number(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "raw");
    let raw = text(&near, &near.field("").await?).await?;
    match near.function("builtins:int", (strip(&raw), 10)).await {
        Err(error) if is_value_error(&near, &error).await? => Ok(json!(near.given("default"))),
        number => number,
    }
}

/// A function of this module with the arguments that the caller has now. Other code reads its `keywords`, so it is a
/// `functools.partial`.
async fn step(call: &Call, function: &str, names: &[&str]) -> Done<Value> {
    let near = Live::argument(call, "platform");
    let named = names.iter().map(|name| (*name, near.given(name)));
    let named: BTreeMap<_, _> = named.collect();
    let function = near.other(&format!("gateway.platform_env:{function}"));
    let partial = near.other("functools:partial");
    let step = partial.part_of_named("", [function], json!(named)).await;
    step.map(|step| json!(step))
}

/// The words between commas.
pub(super) fn list(text: &str) -> Vec<String> {
    let words = text.split(',').map(strip).filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

/// The value of a variable. In a profile it is the one of the profile.
pub(super) async fn variable(near: &Live<'_>, name: &Value, default: &str) -> Done<String> {
    ask(near, "gateway.platform_env:getenv", json!([name, default])).await
}

pub(super) async fn put(extra: &Live<'_>, key: &Value, value: Value) -> Done<()> {
    extra
        .call::<Value>("__setitem__", json!([key, value]))
        .await
        .map(drop)
}

/// A list with nothing in it does not change the setting.
pub(super) async fn put_list(extra: &Live<'_>, key: &str, text: &str) -> Done<()> {
    let words = list(text);
    if words.is_empty() {
        return Ok(());
    }
    put(extra, &key.into(), words.into()).await
}

/// A wrong number does not change the setting.
pub(super) async fn put_number(extra: &Live<'_>, key: &Value, text: &str) -> Done<()> {
    match whole_number(&text.into()) {
        Some(number) => put(extra, key, number.into()).await,
        None => Ok(()),
    }
}

/// The value of a variable, or of the first one with a value from a tuple of names.
async fn first(names: &Live<'_>) -> Done<String> {
    let all: Value = names.field("").await?;
    if all.is_string() {
        return variable(names, &all, "").await;
    }
    for name in members(&all).into_iter().flatten() {
        let value = variable(names, name, "").await?;
        if !value.is_empty() {
            return Ok(value);
        }
    }
    Ok(String::new())
}

/// Each row has the key of the setting, the name of the variable, and maybe the function that reads the text.
async fn put_all(extra: &Live<'_>, rows: &Live<'_>, must_strip: bool) -> Done<()> {
    let number = json!(extra.other("gateway.platform_env:INT").child("").await?);
    for row in things(extra, json!(rows)).await? {
        let name = row.value(1).await?;
        let text = variable(extra, &name, "").await?;
        let text = if must_strip { strip(&text) } else { &text };
        if text.is_empty() {
            continue;
        }
        let key = row.value(0).await?;
        let read = if row.length().await? > 2 {
            row.item(2).await?
        } else {
            None
        };
        match read {
            Some(read) if json!(read) == number => put_number(extra, &key, text).await?,
            read => put(extra, &key, read_with(read.as_ref(), text.into()).await?).await?,
        }
    }
    Ok(())
}

async fn read_with(read: Option<&Live<'_>>, value: Value) -> Done<Value> {
    match read {
        Some(read) => Ok(json!(read.make("", json!([value])).await?)),
        None => Ok(value),
    }
}

/// The home of an app from the environment. An app without settings gets none.
async fn put_home(settings: &Live<'_>, app: App, name: &str, must_strip: bool) -> Done<()> {
    let chat = variable(settings, &name.into(), "").await?;
    let chat = if must_strip { strip(&chat) } else { &chat };
    if chat.is_empty() {
        return Ok(());
    }
    let Some(own) = find(settings, &app).await? else {
        return Ok(());
    };
    let words = variable(settings, &format!("{name}_NAME").into(), "Home").await?;
    let thread = variable(settings, &format!("{name}_THREAD_ID").into(), "").await?;
    let mut home = HomeChannel::of(app, chat.into(), words.into());
    if !thread.is_empty() {
        home.thread_id = thread.into();
    }
    own.set("home_channel", home.record()).await
}

/// Turns an app on when the environment has all its keys.
async fn take(call: &Call) -> Done<()> {
    let step = Live::argument(call, "self");
    let settings = Live::argument(call, "config");
    for names in things(&step, json!(step.child("creds").await?)).await? {
        if first(&names).await?.is_empty() {
            return Ok(());
        }
    }
    if flag(&step, "warn_missing").await?
        && let Some(warning) = step.child("warn_missing").await?
        && variable(&step, &warning.value(0).await?, "")
            .await?
            .is_empty()
    {
        tracing::warn!("{}", warning.value::<String>(1).await?);
    }
    let app: App = step.field("platform").await?;
    let own = enable(&settings, &app, false, true).await?;
    // Tools that send a message use the token also when the app is off.
    let token: Value = step.field("token").await?;
    if is_true(&token) {
        let token = variable(&step, &token, "").await?;
        if !token.is_empty() {
            own.set("token", token).await?;
        }
    }
    let extra = must(own.child("extra").await?)?;
    for row in things(&step, json!(step.child("fixed").await?)).await? {
        let count = row.length().await?;
        let default = if count > 2 {
            row.value(2).await?
        } else {
            Value::from("")
        };
        let name: Value = row.value(1).await?;
        let value = if name.is_string() {
            ask(&step, "gateway.platform_env:getenv", json!([name, default])).await?
        } else {
            let value = first(&row.item(1).await?.unwrap_or_else(|| row.clone())).await?;
            if value.is_empty() {
                default
            } else {
                value.into()
            }
        };
        let read = if count > 3 { row.item(3).await? } else { None };
        let value = read_with(read.as_ref(), value).await?;
        put(&extra, &row.value(0).await?, value).await?;
    }
    for (rows, must_strip) in [("optional", false), ("optional_stripped", true)] {
        let rows = must(step.child(rows).await?)?;
        put_all(&extra, &rows, must_strip).await?;
    }
    if let Some(then) = step.child("then").await? {
        then.call::<Value>("", json!([settings, own])).await?;
    }
    let home: Option<String> = step.field("home").await?;
    if let Some(home) = home.filter(|home| !home.is_empty()) {
        put_home(&settings, app, &home, flag(&step, "home_strip").await?).await?;
    }
    Ok(())
}

/// Runs a small file of a plugin that is a part of Hermes, without the plugin. The file only has names.
async fn load_file(call: &Call) -> Done<Value> {
    let folder = Live::argument(call, "directory");
    let known = make(
        &folder,
        "gateway.config:Platform._scan_bundled_plugin_platforms",
        json!([]),
    )
    .await?;
    let known = must(must(known)?.item(0).await?)?;
    if !known.call::<bool>("__contains__", json!([folder])).await? {
        return Ok(Value::Null);
    }
    let name: String = folder.field("").await?;
    let stem: String = call.get("stem").unwrap_or_else(|| "gateway_env".to_owned());
    let plugins: HermesPath = ask(
        &folder,
        "hermes_cli.plugins:get_bundled_plugins_dir",
        json!([]),
    )
    .await?;
    let home = plugins.path.join("platforms").join(&name);
    let path = home.join(format!("{stem}.py"));
    if !path.is_file() {
        return Ok(Value::Null);
    }
    let args = json!([
        format!("_hermes_bundled_{stem}_{name}"),
        HermesPath { path }
    ]);
    let plan = must(make(&folder, "importlib.util:spec_from_file_location", args).await?)?;
    let module = must(make(&folder, "importlib.util:module_from_spec", json!([plan])).await?)?;
    let run = plan.call::<Value>("loader.exec_module", json!([module]));
    if let Err(error) = run.await {
        // An old folder of an app can be there after an update. It must not stop the gateway.
        let class = error
            .class_name()
            .rsplit([':', '.'])
            .next()
            .unwrap_or_default();
        tracing::warn!(
            "Ignoring bundled platform {}: {stem}.py could not be loaded ({class}: {}); the platform is unavailable. \
             Remove {} if it is a leftover from an earlier release.",
            quoted(&name),
            error.text(),
            home.display()
        );
        return Ok(Value::Null);
    }
    Ok(json!(module))
}

async fn tuple(file: &Live<'_>, name: &str) -> Done<Value> {
    Ok(match file.child(name).await? {
        Some(rows) => json!(make(file, "builtins:tuple", json!([rows])).await?),
        None => json!(Tuple { items: json!([]) }),
    })
}

/// The names of the variables that say who may write to an app of Hermes, also when its plugin is off.
async fn names_of_access<'a>(near: &Live<'a>, app: Value) -> Done<Live<'a>> {
    let names = match make(near, SIBLING, json!([app])).await? {
        Some(file) => file.child("AUTHZ").await?,
        None => None,
    };
    let names = names.map_or_else(|| json!([]), |names| json!([names]));
    must(make(near, "builtins:dict", names).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_no_empty_words() {
        assert_eq!(list(" a, ,b c,"), ["a", "b c"]);
        assert_eq!(list(" , "), [""; 0]);
    }
}
