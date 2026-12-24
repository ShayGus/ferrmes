//! The lists to choose a model or another setting from.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{LABEL, color, cut_text, passes, start_card, stranger, view, whisper};
use crate::{
    apps::discord::{
        HERE, say,
        tasks::{is_on, set_all},
    },
    commands::{
        function,
        loose::dict,
        step::{Step, except},
    },
    python::{is_true, str_of},
    rules::{Rule, live::Live, values::Object},
};

/// The longest text in a list, and before the person chose something.
const FIELD: usize = 100;
const PLACEHOLDER: usize = 150;
const TITLE: usize = 256;
/// The most things in one list, and the most lists for models. The buttons need the other two rows.
const OPTIONS: usize = 25;
const LISTS: usize = 3;
/// How long a list stays open, in seconds.
const OPEN: u32 = 120;

pub(in crate::apps::discord) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                start_card(&me, OPEN.into()).await?;
                for name in [
                    "providers",
                    "current_model",
                    "current_provider",
                    "session_key",
                    "on_model_selected",
                ] {
                    me.set(name, me.given(name)).await?;
                }
                let empty = Value::from("");
                let rows = [
                    ("_selected_provider", empty.clone()),
                    ("_pending_expensive_model", empty),
                ];
                set_all(&me, &rows).await?;
                me.call::<IgnoredAny>("_build_provider_select", ())
                    .await
                    .map(drop)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._add_button",
        |call| {
            let me = Live::argument(&call, "self");
            let given = ["label", "style", "custom_id"].map(|name| (name, me.given(name)));
            add(&me, "Button", &json!(names(&given)), me.given("callback")).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._add_select",
        |call| {
            let me = Live::argument(&call, "self");
            let given = ["placeholder", "options", "custom_id"].map(|name| (name, me.given(name)));
            add(&me, "Select", &json!(names(&given)), me.given("callback")).await
        }
    ),
    view!("ModelPickerView._edit", |me, call| {
        let more: Value = call
            .get("embed_kw")
            .ok_or_else(crate::rules::macros::for_python)?;
        let description = [me.given("description")];
        let card = me.part_of_named("_config_embed", description, more).await?;
        // Without a view in the call, the list stays on the card. `None` takes it away.
        let shown = me.given("view");
        let is_own = shown.same(&me.other("builtins:Ellipsis")).await?;
        let shown = if is_own { me.clone() } else { shown };
        let named = json!({"embed": card, "view": shown});
        me.given("interaction")
            .call_named::<IgnoredAny>("response.edit_message", (), named)
            .await
            .map(drop)
    }),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._build_provider_select",
        |call| providers(&Live::argument(&call, "self")).await
    ),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._build_model_select",
        |call| {
            let name: String = call.get("provider_slug")?;
            models(&Live::argument(&call, "self"), &name).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._build_expensive_confirm",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                clear(&me).await?;
                me.set("_pending_expensive_model", me.given("model_id"))
                    .await?;
                for (key, style, number, method) in [
                    (
                        "switch_anyway",
                        "red",
                        "model_expensive_confirm",
                        "_on_expensive_confirm",
                    ),
                    ("cancel", "grey", "model_expensive_cancel", "_on_cancel"),
                ] {
                    button(&me, key, style, number, method).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    view!("ModelPickerView._expensive_warning_for", |me, _call| {
        // The prices can come from the internet.
        let ask = me.other(&format!("{HERE}asyncio.to_thread"));
        let guard = "hermes_cli.model_selection_guards:combined_selection_warning";
        let given = (Object::name(guard), me.given("model_id"));
        let named = json!({"provider": me.given("self._selected_provider")});
        Ok(except(ask.make_named("", given, named).await)?.unwrap_or(None))
    }),
    function!(
        "plugins.platforms.discord.adapter:ModelPickerView._config_embed",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let title: Option<String> = me.given("title").field("").await?;
                let title = match title {
                    Some(title) => title,
                    None => say(&me, "platform.discord.picker.title", json!({})).await?,
                };
                let shade = match me.given_or_none("color") {
                    Some(shade) => shade,
                    None => color(&me, "blue").await?,
                };
                let named = json!({
                    "title": short(&me, &title, TITLE).await?,
                    "description": me.given("description"), "color": shade,
                });
                me.other(&format!("{HERE}discord.Embed"))
                    .part_of_named("", (), named)
                    .await
            }
            .await
            .map(|card| json!(card))
        }
    ),
    view!("ModelPickerView._on_provider_selected", |me, _call| {
        if is_allowed(&me, None).await? {
            show_models(&me).await?;
        }
        Ok(())
    }),
    view!("ModelPickerView._switch_selected_model", |me, _call| {
        if is_allowed(&me, Some("already_resolved")).await? {
            switch(&me).await?;
        }
        Ok(())
    }),
    view!("ModelPickerView._on_model_selected", |me, _call| {
        if is_allowed(&me, Some("already_resolved")).await? {
            choose_model(&me).await?;
        }
        Ok(())
    }),
    view!("ModelPickerView._on_expensive_confirm", |me, _call| {
        if !is_allowed(&me, None).await? {
            return Ok(());
        }
        let press = me.given("interaction");
        if !is_on(&me, "_pending_expensive_model").await? {
            let text = say(&me, "platform.discord.picker.expired_toast", json!({})).await?;
            return whisper(&press, text).await;
        }
        let model = me.given("self._pending_expensive_model");
        me.call::<IgnoredAny>("_switch_selected_model", (press, model))
            .await
            .map(drop)
    }),
    view!("ModelPickerView._on_back", |me, _call| {
        if is_allowed(&me, None).await? {
            go_back(&me).await?;
        }
        Ok(())
    }),
    view!("ModelPickerView._on_cancel", |me, _call| {
        if !is_allowed(&me, None).await? {
            return Ok(());
        }
        close(&me).await?;
        let text = say(&me, "platform.discord.picker.cancelled", json!({})).await?;
        let named = json!({"color": color(&me, "greyple").await?});
        edit(&me, text, named).await
    }),
    view!("ModelPickerView.on_timeout", |me, _call| {
        if is_on(&me, "resolved").await? {
            // A press came at the same moment. Its answer stays on the card.
            return Ok(());
        }
        me.set("resolved", true).await?;
        clear(&me).await?;
        let expire = async {
            let Some(message) = me.child("_message").await? else {
                return Ok(());
            };
            let text = say(&me, "platform.discord.picker.expired", json!({})).await?;
            let named = json!({"color": color(&me, "greyple").await?});
            let card = me.part_of_named("_config_embed", [text], named).await?;
            let named = json!({"embed": card, "view": me});
            message
                .call_named::<IgnoredAny>("edit", (), named)
                .await
                .map(drop)
        };
        // The card can be deleted.
        except(expire.await).map(drop)
    }),
    function!(
        "plugins.platforms.discord.adapter:ChoicePickerView.__init__",
        |call| choices(&Live::argument(&call, "self")).await
    ),
    view!("ChoicePickerView._on_select", |me, _call| {
        if is_allowed(&me, None).await? {
            choose(&me).await?;
        }
        Ok(())
    }),
    view!("ChoicePickerView.on_timeout", |me, _call| {
        if is_on(&me, "resolved").await? {
            return Ok(());
        }
        let Some(message) = me.child("_message").await? else {
            return Ok(());
        };
        let expire = async {
            let text = say(&me, "platform.discord.picker.choice_expired", json!({})).await?;
            let card = plain_card(&me, text, "greyple").await?;
            clear(&me).await?;
            let named = json!({"embed": card, "view": me});
            message.call_named::<IgnoredAny>("edit", (), named).await
        };
        except(expire.await).map(drop)
    }),
];

fn names<'a>(given: &'a [(&'a str, Live<'_>)]) -> Value {
    given
        .iter()
        .map(|(name, value)| ((*name).to_owned(), json!(value)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Puts a button or a list on the card.
async fn add(me: &Live<'_>, class: &str, named: &Value, press: Live<'_>) -> Step<()> {
    let part = me
        .other(&format!("{HERE}discord.ui.{class}"))
        .part_of_named("", (), named.clone())
        .await?;
    part.set("callback", press).await?;
    me.later("add_item", [part]).await.map(drop)
}

async fn clear(me: &Live<'_>) -> Step<()> {
    me.later("clear_items", ()).await.map(drop)
}

/// The list has its answer. Its time must not end later.
async fn close(me: &Live<'_>) -> Step<()> {
    me.set("resolved", true).await?;
    me.call::<IgnoredAny>("stop", ()).await?;
    clear(me).await
}

/// `done` is the end of the key of the text for a list that has its answer.
async fn is_allowed(me: &Live<'_>, done: Option<&str>) -> Step<bool> {
    let done = match done {
        Some(done) => Some(say(me, &format!("platform.discord.picker.{done}"), json!({})).await?),
        None => None,
    };
    passes(me, done, stranger(me).await?, None).await
}

async fn edit(me: &Live<'_>, text: String, named: Value) -> Step<()> {
    me.call_named::<IgnoredAny>("_edit", (me.given("interaction"), text), named)
        .await
        .map(drop)
}

/// A text cut to the limit of Discord.
async fn short(me: &Live<'_>, text: &str, most: usize) -> Step<Value> {
    let cut = format!("{HERE}_truncate_discord_component_text");
    me.function(&cut, (text, most)).await
}

async fn button(me: &Live<'_>, key: &str, style: &str, number: &str, method: &str) -> Step<()> {
    let key = format!("platform.discord.picker.{key}");
    let given = (
        cut_text(me, &key, LABEL, json!({})).await?,
        Object::name(&format!("{HERE}discord.ButtonStyle.{style}")),
        number,
        me.given(&format!("self.{method}")),
    );
    me.call::<IgnoredAny>("_add_button", given).await.map(drop)
}

async fn option<'a>(
    me: &Live<'a>,
    label: Value,
    value: Value,
    description: Option<Value>,
) -> Step<Live<'a>> {
    let named = json!({"label": label, "value": value, "description": description});
    me.other(&format!("{HERE}discord.SelectOption"))
        .part_of_named("", (), named)
        .await
}

/// The word for the thing that is in use now.
async fn current(me: &Live<'_>, thing: &Value) -> Step<Option<Value>> {
    if !thing.get("is_current").is_some_and(is_true) {
        return Ok(None);
    }
    let key = "platform.discord.picker.current";
    cut_text(me, key, FIELD, json!({})).await.map(Some)
}

fn models_of(provider: &Value) -> &[Value] {
    provider
        .get("models")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

async fn provider_named(me: &Live<'_>, name: &Value) -> Step<Option<Value>> {
    let all: Vec<Value> = me.field("providers").await?;
    Ok(all.into_iter().find(|provider| provider["slug"] == *name))
}

async fn providers(me: &Live<'_>) -> Step<()> {
    clear(me).await?;
    let all: Vec<Value> = me.field("providers").await?;
    let mut options = Vec::new();
    for provider in &all {
        let count = provider
            .get("total_models")
            .map_or_else(|| models_of(provider).len().to_string(), str_of);
        let named = json!({"provider": provider["name"], "count": count});
        let key = "platform.discord.picker.provider_option";
        let label = cut_text(me, key, FIELD, named).await?;
        let more = current(me, provider).await?;
        options.push(option(me, label, provider["slug"].clone(), more).await?);
    }
    if options.is_empty() {
        return Ok(());
    }
    options.truncate(OPTIONS);
    let key = "platform.discord.picker.provider_placeholder";
    let given = (
        cut_text(me, key, PLACEHOLDER, json!({})).await?,
        options,
        "model_provider_select",
        me.given("self._on_provider_selected"),
    );
    me.call::<IgnoredAny>("_add_select", given).await?;
    button(me, "cancel", "red", "model_cancel", "_on_cancel").await
}

/// The models of a provider. One list holds 25 of them, so there are up to three lists.
async fn models(me: &Live<'_>, name: &str) -> Step<()> {
    clear(me).await?;
    let Some(provider) = provider_named(me, &name.into()).await? else {
        return Ok(());
    };
    let models = models_of(&provider);
    if models.is_empty() {
        return Ok(());
    }
    let shown = provider.get("name").cloned().unwrap_or_else(|| name.into());
    let named = json!({"provider": shown});
    let title = say(me, "platform.discord.picker.model_placeholder", named).await?;
    let lists: Vec<_> = models.chunks(OPTIONS).take(LISTS).collect();
    for (index, list) in lists.iter().enumerate() {
        let mut options = Vec::new();
        for model in *list {
            let whole = str_of(model);
            let last = whole.rsplit('/').next().unwrap_or(&whole);
            // Some plans count a model more than one time, or it is free.
            let count: Value = me
                .function(
                    "hermes_cli.model_picker_usage:picker_row_suffix",
                    (&provider, model),
                )
                .await?;
            let count = if is_true(&count) {
                Some(short(me, &str_of(&count), FIELD).await?)
            } else {
                None
            };
            let label = short(me, last, FIELD).await?;
            options.push(option(me, label, short(me, &whole, FIELD).await?, count).await?);
        }
        let part = if lists.len() > 1 {
            format!(" ({}/{})", index + 1, lists.len())
        } else {
            String::new()
        };
        let given = (
            short(me, &format!("{title}{part}..."), PLACEHOLDER).await?,
            options,
            format!("model_model_select_{index}"),
            me.given("self._on_model_selected"),
        );
        me.call::<IgnoredAny>("_add_select", given).await?;
    }
    button(me, "back", "grey", "model_back", "_on_back").await?;
    button(me, "cancel", "red", "model_cancel2", "_on_cancel").await
}

/// What the person chose in a list.
async fn chosen(me: &Live<'_>) -> Step<Value> {
    me.given("interaction")
        .part("data")
        .await?
        .call::<Vec<Value>>("__getitem__", ["values"])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| {
            let text = "list index out of range";
            crate::rules::HermesError::new("builtins:IndexError", text)
        })
}

async fn show_models(me: &Live<'_>) -> Step<()> {
    let name = chosen(me).await?;
    me.set("_selected_provider", &name).await?;
    let provider = provider_named(me, &name).await?;
    me.call::<IgnoredAny>("_build_model_select", [&name])
        .await?;
    let (mut shown, mut more, mut plan) = (name, String::new(), String::new());
    if let Some(provider) = &provider {
        if let Some(name) = provider.get("name") {
            shown = name.clone();
        }
        let all = provider
            .get("total_models")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let visible = models_of(provider).len().min(OPTIONS * LISTS) as u64;
        if all > visible {
            let named = json!({"count": (all - visible).to_string()});
            let text = say(me, "platform.discord.picker.more_available", named).await?;
            more = format!("\n*{text}*");
        }
        if let Some(line) = provider.get("plan_line").filter(|line| is_true(line)) {
            plan = format!("⚠️ {}\n", str_of(line));
        }
    }
    let named = json!({"provider": shown, "extra": more});
    let text = say(me, "platform.discord.picker.select_model", named).await?;
    edit(me, plan + &text, json!({})).await
}

async fn switch(me: &Live<'_>) -> Step<()> {
    close(me).await?;
    let model = me.given("model_id");
    let text = say(
        me,
        "platform.discord.picker.switching",
        json!({"model": model}),
    )
    .await?;
    let title = say(me, "platform.discord.picker.switching_title", json!({})).await?;
    edit(me, text, json!({"title": title, "view": null})).await?;
    let press = me.given("interaction");
    let channel = str_of(&press.field("channel_id").await?);
    let given = (channel, model, me.given("self._selected_provider"));
    let text = match except(me.call::<Value>("on_model_selected", given).await)? {
        Ok(text) => text,
        Err(error) => {
            let named = json!({"error": error.text()});
            say(me, "platform.discord.picker.switch_error", named)
                .await?
                .into()
        }
    };
    let title = say(me, "platform.discord.picker.switched_title", json!({})).await?;
    let named = json!({"title": title, "color": color(me, "green").await?});
    let card = me.part_of_named("_config_embed", [text], named).await?;
    press
        .call_named::<IgnoredAny>(
            "edit_original_response",
            (),
            json!({"embed": card, "view": null}),
        )
        .await
        .map(drop)
}

async fn choose_model(me: &Live<'_>) -> Step<()> {
    let model = chosen(me).await?;
    if let Some(warning) = me.make("_expensive_warning_for", [&model]).await? {
        me.call::<IgnoredAny>("_build_expensive_confirm", [&model])
            .await?;
        let title: Value = warning.field("title").await?;
        let named = json!({
            "title": format!("⚠ {}", str_of(&title)), "color": color(me, "red").await?,
        });
        return edit(me, warning.field("message").await?, named).await;
    }
    me.call::<IgnoredAny>("_switch_selected_model", (me.given("interaction"), model))
        .await
        .map(drop)
}

async fn go_back(me: &Live<'_>) -> Step<()> {
    me.call::<IgnoredAny>("_build_provider_select", ()).await?;
    let own: Value = me.field("current_provider").await?;
    let name = me
        .function::<Value>("hermes_cli.providers:get_label", [&own])
        .await;
    let name = except(name)?.unwrap_or(own);
    let mut model: Value = me.field("current_model").await?;
    if !is_true(&model) {
        model = say(me, "platform.discord.picker.unknown_model", json!({}))
            .await?
            .into();
    }
    let named = json!({"model": model, "provider": name});
    let text = say(me, "platform.discord.picker.select_provider", named).await?;
    edit(me, text, json!({})).await
}

async fn plain_card<'a>(me: &Live<'a>, text: impl serde::Serialize, shade: &str) -> Step<Live<'a>> {
    let named = json!({"description": text, "color": color(me, shade).await?});
    me.other(&format!("{HERE}discord.Embed"))
        .part_of_named("", (), named)
        .await
}

/// A list with a few choices, for example how much the model thinks.
async fn choices(me: &Live<'_>) -> Step<()> {
    start_card(me, OPEN.into()).await?;
    let mut all: Vec<Value> = me.function("builtins:list", [me.given("choices")]).await?;
    all.truncate(OPTIONS);
    me.set("choices", &all).await?;
    me.set("on_choice_selected", me.given("on_choice_selected"))
        .await?;
    let mut options = Vec::new();
    for choice in &all {
        let word = |name: &str| {
            let value = dict(choice).and_then(|choice| choice.get(name));
            value.filter(|value| is_true(value)).map(str_of)
        };
        let value = word("value").unwrap_or_default();
        let label = word("label").unwrap_or_else(|| value.clone());
        let label = short(me, &label, FIELD).await?;
        let more = current(me, choice).await?;
        options.push(option(me, label, value.into(), more).await?);
    }
    let key = "platform.discord.picker.choice_placeholder";
    let named = json!({
        "placeholder": cut_text(me, key, PLACEHOLDER, json!({})).await?, "options": options,
    });
    add(me, "Select", &named, me.given("self._on_select")).await
}

async fn choose(me: &Live<'_>) -> Step<()> {
    let press = me.given("interaction");
    if is_on(me, "resolved").await? {
        return press
            .call::<IgnoredAny>("response.defer", ())
            .await
            .map(drop);
    }
    me.set("resolved", true).await?;
    let values: Vec<Value> = press.call("data.get", ("values", [""])).await?;
    let value = values.into_iter().next().ok_or_else(|| {
        crate::rules::HermesError::new("builtins:IndexError", "list index out of range")
    })?;
    let channel = str_of(&press.field("channel_id").await?);
    let done = me.call::<Value>("on_choice_selected", (channel, value));
    let text = match except(done.await)? {
        Ok(text) => text,
        Err(error) => {
            let problem = error.text();
            tracing::error!("Choice picker selection failed: {problem}");
            let named = json!({"error": problem});
            say(me, "platform.discord.picker.choice_error", named)
                .await?
                .into()
        }
    };
    let card = plain_card(me, text, "green").await?;
    clear(me).await?;
    me.call::<IgnoredAny>("stop", ()).await?;
    press
        .call_named::<IgnoredAny>(
            "response.edit_message",
            (),
            json!({"embed": card, "view": me}),
        )
        .await
        .map(drop)
}
