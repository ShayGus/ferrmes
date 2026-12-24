//! The lists of models and of other choices, with their pages, and what a press in them does.

use serde_json::{Map, Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    buttons::{Tap, all_words, button, in_twos, keyboard, label, tap, toast, told, words},
    errors::Problem,
    labels::labels,
    message::needs,
    send::telegram_form,
};
use crate::gateway::{
    delivery::caught,
    python::{integer, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Object, Tuple, is_true, to_text},
    },
};

type Dictionary = Map<String, Value>;

/// The most providers on one page.
const PROVIDERS: usize = 10;
/// The most models on one page.
const MODELS: usize = 8;

/// `str(row.get(first) or row.get(second) or "")`.
pub(super) fn first_of(row: &Dictionary, names: &[&str]) -> Done<String> {
    let value = names
        .iter()
        .filter_map(|name| row.get(*name))
        .find(|value| is_true(value));
    value.map_or_else(
        || Ok(String::new()),
        |value| to_text(value).ok_or_else(for_python),
    )
}

fn missing(name: &str) -> HermesError {
    HermesError::new("builtins:KeyError", name)
}

/// `f"{row[name]}"`.
fn written(row: &Dictionary, name: &str) -> Done<String> {
    let value = row.get(name).ok_or_else(|| missing(name))?;
    to_text(value).ok_or_else(for_python)
}

fn rows(providers: &[Value]) -> Done<Vec<&Dictionary>> {
    providers
        .iter()
        .map(|row| row.as_object().ok_or_else(for_python))
        .collect()
}

/// The name of a provider without a difference between small and large letters.
fn slug(row: &Dictionary) -> Done<String> {
    first_of(row, &["slug"]).map(|slug| slug.to_lowercase())
}

/// The number of all models of a provider. The list can have fewer.
fn count(row: &Dictionary) -> i64 {
    let listed = || {
        row.get("models")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };
    row.get("total_models")
        .and_then(whole_number)
        .unwrap_or_else(|| i64::try_from(listed()).unwrap_or(i64::MAX))
}

fn with_sign(is_current: bool, text: &str) -> String {
    if is_current {
        format!("✓ {text}")
    } else {
        text.to_owned()
    }
}

fn is_current(row: &Dictionary) -> bool {
    row.get("is_current").is_some_and(is_true)
}

fn provider_button(row: &Dictionary) -> Done<Value> {
    let text = format!("{} ({})", written(row, "name")?, count(row));
    Ok(button(
        with_sign(is_current(row), &text),
        format!("mp:{}", written(row, "slug")?),
    ))
}

/// A page of a list. A page that is not there gives the nearest one.
struct Page {
    number: usize,
    pages: usize,
    start: usize,
    end: usize,
    info: String,
}

impl Page {
    async fn new(near: &Live<'_>, total: usize, wanted: i64, most: usize) -> Done<Self> {
        let pages = total.div_ceil(most).max(1);
        let number = usize::try_from(wanted).unwrap_or(0).min(pages - 1);
        let start = number * most;
        let end = (start + most).min(total);
        let info = if pages > 1 {
            let named = json!({"start": start + 1, "end": end, "total": total});
            words(near, "gateway.picker.page_info", named).await?
        } else {
            String::new()
        };
        Ok(Self {
            number,
            pages,
            start,
            end,
            info,
        })
    }

    /// The row with the buttons to the other pages.
    fn row(&self, press: &str) -> Option<Value> {
        if self.pages < 2 {
            return None;
        }
        let mut row = Vec::new();
        if self.number > 0 {
            row.push(button(
                label("picker.prev"),
                format!("{press}:{}", self.number - 1),
            ));
        }
        row.push(button(
            format!("{}/{}", self.number + 1, self.pages),
            "mx:noop",
        ));
        if self.number + 1 < self.pages {
            row.push(button(
                label("picker.next"),
                format!("{press}:{}", self.number + 1),
            ));
        }
        Some(row.into())
    }
}

fn cancel() -> Value {
    button(label("picker.cancel"), "mx")
}

fn back_or_cancel() -> Value {
    json!([button(label("picker.back"), "mb"), cancel()])
}

/// The buttons for the providers, and the words about the page. Providers of one family share a button.
pub(super) async fn providers<'a>(
    adapter: &Adapter<'a>,
    list: &[Value],
    page: i64,
) -> Done<(Live<'a>, String)> {
    let near = &adapter.it;
    let list = rows(list)?;
    let mut known = Dictionary::new();
    for row in &list {
        known.insert(slug(row)?, Value::Object((*row).clone()));
    }
    let slugs: Vec<&Value> = list
        .iter()
        .map(|row| row.get("slug").unwrap_or(&Value::Null))
        .collect();
    let folded = near
        .function::<Vec<Dictionary>>("hermes_cli.models_catalog_static:group_providers", [slugs]);
    let mut buttons = Vec::new();
    match caught(folded.await)? {
        Ok(folded) => {
            for row in &folded {
                if row.get("kind").and_then(Value::as_str) != Some("group") {
                    if let Some(row) = known
                        .get(&*written(row, "slug")?)
                        .and_then(Value::as_object)
                    {
                        buttons.push(provider_button(row)?);
                    }
                    continue;
                }
                let members = row
                    .get("members")
                    .and_then(items)
                    .ok_or_else(|| missing("members"))?;
                let members = members
                    .iter()
                    .filter_map(|name| known.get(name.as_str()?)?.as_object());
                let members: Vec<&Dictionary> = members.collect();
                let total: i64 = members.iter().map(|row| count(row)).sum();
                let text = format!("{} ▸ ({total})", written(row, "label")?);
                let is_current = members.iter().any(|row| is_current(row));
                let press = format!("mpg:{}", written(row, "group_id")?);
                buttons.push(button(with_sign(is_current, &text), press));
            }
        }
        // An older agent does not have the families.
        Err(error) if ["ModuleNotFoundError", "ImportError"].contains(&error.class_name()) => {
            for row in &list {
                buttons.push(provider_button(row)?);
            }
        }
        Err(error) => return Err(error),
    }
    let most = adapter.setting("_PROVIDER_PAGE_SIZE").unwrap_or(PROVIDERS);
    let page = Page::new(near, buttons.len(), page, most).await?;
    let mut rows = in_twos(&buttons[page.start..page.end]);
    rows.extend(page.row("mpv"));
    rows.push(json!([cancel()]));
    Ok((keyboard(near, rows).await?, page.info))
}

/// The things in a list or in a tuple.
fn items(value: &Value) -> Option<&Vec<Value>> {
    value.get("$tuple").unwrap_or(value).as_array()
}

/// The buttons for the models of a provider, one in each row, and the words about the page.
async fn models<'a>(
    adapter: &Adapter<'a>,
    models: &[Value],
    page: i64,
    provider: Option<&Dictionary>,
) -> Done<(Live<'a>, String)> {
    let near = &adapter.it;
    let most = adapter.setting("_MODEL_PAGE_SIZE").unwrap_or(MODELS);
    let page = Page::new(near, models.len(), page, most).await?;
    let names: Vec<String> = models
        .iter()
        .map(|model| to_text(model).ok_or_else(for_python))
        .collect::<Done<_>>()?;
    // The price of a model stands behind its name.
    let prices = provider
        .and_then(|row| row.get("model_labels"))
        .and_then(Value::as_object);
    let prices: Vec<String> = names
        .iter()
        .map(|name| {
            match prices
                .and_then(|prices| prices.get(name))
                .filter(|price| is_true(price))
            {
                Some(price) => to_text(price).ok_or_else(for_python),
                None => Ok(String::new()),
            }
        })
        .collect::<Done<_>>()?;
    let labels = labels(&names, &prices);
    let mut rows: Vec<Value> = (page.start..page.end)
        .map(|index| json!([button(labels[index].as_str(), format!("mm:{index}"))]))
        .collect();
    rows.extend(page.row("mg"));
    rows.push(back_or_cancel());
    Ok((keyboard(near, rows).await?, page.info))
}

/// The text above the providers.
pub(super) async fn list_text(
    near: &Live<'_>,
    model: &Value,
    provider: &str,
    page: &str,
) -> Done<String> {
    let model = if is_true(model) {
        to_text(model).ok_or_else(for_python)?
    } else {
        words(near, "picker.unknown_model", json!({})).await?
    };
    let texts = [
        told("picker.title", json!({})),
        told(
            "picker.current_model",
            json!({"model": format!("`{model}`")}),
        ),
        told("picker.provider_label", json!({"provider": provider})),
        told("picker.select_provider", json!({})),
    ];
    let [title, model, provider, select] = all_words(near, texts).await?;
    Ok(format!(
        "⚙ *{title}*\n\n{model}\n{provider}\n\n{select}{page}"
    ))
}

/// The name of a provider for a person.
pub(super) async fn name_of(near: &Live<'_>, provider: &Value) -> Done<String> {
    let name: Value = match caught(
        near.function("hermes_cli.providers:get_label", [provider])
            .await,
    )? {
        Ok(name) => name,
        Err(error) if ["ModuleNotFoundError", "ImportError"].contains(&error.class_name()) => {
            provider.clone()
        }
        Err(error) => return Err(error),
    };
    to_text(&name).ok_or_else(for_python)
}

/// An open list of models in a chat.
struct Models<'a, 'b> {
    adapter: &'b Adapter<'a>,
    tap: &'b Tap<'a>,
    chat: &'b str,
    /// What Hermes keeps about the list.
    state: Live<'a>,
    known: Dictionary,
}

impl Models<'_, '_> {
    fn providers(&self) -> Done<&Vec<Value>> {
        self.known
            .get("providers")
            .and_then(items)
            .ok_or_else(|| missing("providers"))
    }

    fn get(&self, name: &str) -> &Value {
        self.known.get(name).unwrap_or(&Value::Null)
    }

    async fn keep(&mut self, name: &str, value: Value) -> Done<()> {
        self.state.put("", name, &value).await?;
        self.known.insert(name.to_owned(), value);
        Ok(())
    }

    /// Answers the press first. A change that Telegram refuses must not leave the button without an answer.
    async fn show(&self, text: &str, buttons: Live<'_>, answer: Option<&str>) -> Done<()> {
        self.tap.answer(answer, false).await?;
        let text = self.adapter.with_signs(text).await?;
        let named = json!({"text": text, "parse_mode": telegram_form(), "reply_markup": buttons});
        let edit = self
            .tap
            .it
            .call_named::<()>("edit_message_text", (), named)
            .await;
        let Err(error) = caught(edit)? else {
            return Ok(());
        };
        let problem = Problem::new(&self.adapter.it, error).await?;
        if !problem.is_of_telegram().await {
            return Err(problem.error);
        }
        let error = problem.safe_text().await;
        tracing::warn!(
            "[{}] model picker re-render failed: {error}",
            self.adapter.name()
        );
        Ok(())
    }

    async fn say(&self, key: &str) -> Done<()> {
        let text = toast(&self.adapter.it, key).await?;
        self.tap.answer(Some(&text), false).await.map(|_| ())
    }

    /// The number of a page in a press. Without a number, the person gets a short text.
    async fn page(&self, text: &str) -> Done<Option<i64>> {
        let page = integer(text);
        if page.is_none() {
            self.say("picker.invalid_page").await?;
        }
        Ok(page)
    }

    async fn show_models(&mut self, page: i64) -> Done<()> {
        self.keep("model_page", page.into()).await?;
        let near = &self.adapter.it;
        let empty = Vec::new();
        let list = items(self.get("model_list")).unwrap_or(&empty);
        let chosen = self.get("selected_provider");
        let provider = rows(self.providers()?)?
            .into_iter()
            .find(|row| row.get("slug") == Some(chosen));
        let (buttons, page) = models(self.adapter, list, page, provider).await?;
        let shown = i64::try_from(list.len()).unwrap_or(i64::MAX);
        let hidden = provider
            .and_then(|row| row.get("total_models"))
            .and_then(whole_number)
            .unwrap_or(shown)
            - shown;
        let hidden = if hidden > 0 {
            let more = words(
                near,
                "picker.more_available",
                json!({"count": hidden.to_string()}),
            )
            .await?;
            format!("\n*{more}*")
        } else {
            String::new()
        };
        let plan = provider.filter(|row| row.get("plan_line").is_some_and(is_true));
        let plan = plan.map_or_else(
            || Ok(String::new()),
            |row| written(row, "plan_line").map(|line| format!("\n⚠️ {line}")),
        )?;
        let name = to_text(self.get("selected_provider_name")).ok_or_else(for_python)?;
        let texts = [
            told("picker.title", json!({})),
            told(
                "picker.provider_label",
                json!({"provider": format!("*{name}*")}),
            ),
            told("picker.select_model", json!({})),
        ];
        let [title, provider, select] = all_words(near, texts).await?;
        self.show(
            &format!("⚙ *{title}*\n\n{provider}{page}{plan}\n{select}{hidden}"),
            buttons,
            None,
        )
        .await
    }

    async fn show_providers(&self, page: i64) -> Done<()> {
        let near = &self.adapter.it;
        let (buttons, page) = providers(self.adapter, self.providers()?, page).await?;
        let current = self
            .known
            .get("current_provider")
            .ok_or_else(|| missing("current_provider"))?;
        let name = match caught(name_of(near, current).await)? {
            Ok(name) => name,
            Err(_) => to_text(current).ok_or_else(for_python)?,
        };
        let model = self
            .known
            .get("current_model")
            .ok_or_else(|| missing("current_model"))?;
        let text = list_text(near, model, &name, &page).await?;
        self.show(&text, buttons, None).await
    }

    /// The model behind the number in a press.
    async fn chosen(&self, text: &str) -> Done<Option<(usize, Value)>> {
        let Some(index) = integer(text) else {
            self.say("picker.invalid_selection").await?;
            return Ok(None);
        };
        let models = items(self.get("model_list"));
        let model = usize::try_from(index)
            .ok()
            .and_then(|index| Some((index, models?.get(index)?.clone())));
        let Some(model) = model else {
            self.say("picker.invalid_model_index").await?;
            return Ok(None);
        };
        if !is_true(self.get("on_model_selected")) {
            let text = toast(&self.adapter.it, "picker.expired").await?;
            self.adapter.answer_or_write(self.tap, &text).await?;
            return Ok(None);
        }
        Ok(Some(model))
    }

    async fn switch(&self, model: &Value) -> Done<()> {
        let near = &self.adapter.it;
        let empty = Value::from("");
        let provider = self.known.get("selected_provider").unwrap_or(&empty);
        let select = async {
            let select = self.state.part_of("get", ["on_model_selected"]).await?;
            select.call::<Value>("", (self.chat, model, provider)).await
        };
        let (text, answer) = match caught(select.await)? {
            Ok(text) => (to_text(&text).ok_or_else(for_python)?, "picker.switched"),
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::error!("Model picker switch failed: {error}");
                (
                    words(near, "picker.switch_error", json!({"error": error})).await?,
                    "picker.switch_failed",
                )
            }
        };
        self.adapter.edit_result(self.tap, &text).await?;
        self.say(answer).await?;
        self.close().await
    }

    async fn close(&self) -> Done<()> {
        self.adapter
            .it
            .call("_model_picker_state.pop", (self.chat, None::<()>))
            .await
    }

    /// Asks once more before a model with a high price or another risk.
    async fn choose(&self, text: &str) -> Done<()> {
        let Some((index, model)) = self.chosen(text).await? else {
            return Ok(());
        };
        let near = &self.adapter.it;
        let look = async {
            let guard =
                Object::name("hermes_cli.model_selection_guards:combined_selection_warning");
            // The look for the price can ask the internet.
            let named =
                json!({"provider": self.known.get("selected_provider").unwrap_or(&"".into())});
            let warning = near
                .other("asyncio:to_thread")
                .make_named("", (guard, &model), named)
                .await?;
            let Some(warning) = warning else {
                return Ok(None);
            };
            let [title, message] = ["title", "message"].map(|name| warning.field::<Value>(name));
            Ok(Some((title.await?, message.await?)))
        };
        let Some((title, message)) = caught(look.await)?.unwrap_or_default() else {
            return self.switch(&model).await;
        };
        let rows = vec![
            json!([button(label("picker.switch_anyway"), format!("mc:{index}"))]),
            back_or_cancel(),
        ];
        let buttons = keyboard(near, rows).await?;
        let [title, message] = [title, message].map(|text| to_text(&text).unwrap_or_default());
        let answer = toast(near, "picker.confirm_selection").await?;
        self.show(&format!("⚠ *{title}*\n\n{message}"), buttons, Some(&answer))
            .await
    }

    /// Shows the providers of one family.
    async fn show_family(&self, family: &str) -> Done<()> {
        let near = &self.adapter.it;
        let families = near.other("hermes_cli.models_catalog_static:PROVIDER_GROUPS");
        let known: Done<Option<Tuple<(Value, Value, Value)>>> =
            families.call("get", [family]).await;
        let (name, slugs) = match caught(known)? {
            Ok(Some(Tuple {
                items: (name, _, slugs),
            })) => (name, slugs),
            _ => (Value::Null, json!([])),
        };
        let mut providers = Dictionary::new();
        for row in rows(self.providers()?)? {
            providers.insert(
                written(row, "slug")?.to_lowercase(),
                Value::Object(row.clone()),
            );
        }
        let empty = Vec::new();
        let slugs = items(&slugs)
            .unwrap_or(&empty)
            .iter()
            .filter_map(Value::as_str);
        let members = slugs.filter_map(|slug| providers.get(slug)?.as_object());
        let members = members.map(provider_button).collect::<Done<Vec<_>>>()?;
        if members.is_empty() {
            return self.say("picker.group_not_found").await;
        }
        let mut rows = in_twos(&members);
        rows.push(back_or_cancel());
        let name = if is_true(&name) {
            to_text(&name).ok_or_else(for_python)?
        } else {
            family.to_owned()
        };
        let texts = [
            told("picker.title", json!({})),
            told(
                "picker.provider_family",
                json!({"family": format!("*{name}*")}),
            ),
            told("picker.select_provider", json!({})),
        ];
        let [title, name, select] = all_words(near, texts).await?;
        self.show(
            &format!("⚙ *{title}*\n\n{name}\n\n{select}"),
            keyboard(near, rows).await?,
            None,
        )
        .await
    }

    async fn select_provider(&mut self, chosen: &str) -> Done<()> {
        let provider = rows(self.providers()?)?
            .into_iter()
            .find(|row| row.get("slug").is_some_and(|slug| slug == chosen));
        let Some(provider) = provider else {
            return self.say("picker.provider_not_found").await;
        };
        let name = provider
            .get("name")
            .cloned()
            .unwrap_or_else(|| chosen.into());
        let models = provider.get("models").cloned().unwrap_or_else(|| json!([]));
        self.keep("selected_provider", chosen.into()).await?;
        self.keep("selected_provider_name", name).await?;
        self.keep("model_list", models).await?;
        self.show_models(0).await
    }

    async fn pressed(&mut self, data: &str) -> Done<()> {
        if let Some(provider) = data.strip_prefix("mp:") {
            self.select_provider(provider).await
        } else if let Some(page) = data.strip_prefix("mg:") {
            match self.page(page).await? {
                Some(page) => self.show_models(page).await,
                None => Ok(()),
            }
        } else if let Some(page) = data.strip_prefix("mpv:") {
            let Some(page) = self.page(page).await? else {
                return Ok(());
            };
            self.keep("provider_page", page.into()).await?;
            self.show_providers(page).await
        } else if let Some(index) = data.strip_prefix("mc:") {
            match self.chosen(index).await? {
                Some((_, model)) => self.switch(&model).await,
                None => Ok(()),
            }
        } else if let Some(index) = data.strip_prefix("mm:") {
            self.choose(index).await
        } else if let Some(family) = data.strip_prefix("mpg:") {
            self.show_family(family).await
        } else if data == "mb" {
            self.show_providers(whole_number(self.get("provider_page")).unwrap_or(0))
                .await
        } else if data == "mx" {
            self.close().await?;
            self.tap.answer(None, false).await?;
            let text = words(&self.adapter.it, "picker.cancelled", json!({})).await?;
            self.adapter.edit_result(self.tap, &text).await
        } else {
            // The button with the number of the page does nothing.
            self.tap.answer(None, false).await.map(|_| ())
        }
    }
}

impl<'a> Adapter<'a> {
    /// Puts a result in the place of a list, and takes the buttons away.
    pub(super) async fn edit_result(&self, tap: &Tap<'_>, text: &str) -> Done<()> {
        let edit = async {
            let text = self.with_signs(text).await?;
            tap.edit(&text, telegram_form()).await
        };
        if caught(edit.await)?.is_err() {
            caught(tap.edit(text, Value::Null).await)?.ok();
        }
        Ok(())
    }

    /// A press in a list of models.
    pub(super) async fn press_model(&self, tap: &Tap<'a>, data: &str, chat: &str) -> Done<()> {
        let state = self.it.make("_model_picker_state.get", [chat]).await?;
        let known: Dictionary = match &state {
            Some(state) => state.field("").await?,
            None => Dictionary::new(),
        };
        let Some(state) = state.filter(|_| !known.is_empty()) else {
            let text = toast(&self.it, "picker.expired_model").await?;
            return self.answer_or_write(tap, &text).await;
        };
        Models {
            adapter: self,
            tap,
            chat,
            state,
            known,
        }
        .pressed(data)
        .await
    }

    /// A press in another list, such as the one of `/reasoning`.
    pub(super) async fn press_choice(&self, tap: &Tap<'a>, data: &str, chat: &str) -> Done<()> {
        let near = &self.it;
        let expired = async |key: &str| {
            let text = toast(near, key).await?;
            self.answer_or_write(tap, &text).await
        };
        let state = near.make("_choice_picker_state.get", [chat]).await?;
        let known: Dictionary = match &state {
            Some(state) => state.field("").await?,
            None => Dictionary::new(),
        };
        let Some(state) = state.filter(|_| !known.is_empty()) else {
            return expired("picker.expired_rerun").await;
        };
        let choices = known
            .get("choices")
            .and_then(items)
            .ok_or_else(|| missing("choices"))?;
        let index = integer(data.get(3..).unwrap_or_default());
        // A number below zero counts from the end, as in Python.
        let index = index.and_then(|index| match usize::try_from(index) {
            Ok(index) => Some(index),
            Err(_) => choices
                .len()
                .checked_sub(usize::try_from(index.unsigned_abs()).ok()?),
        });
        let Some(choice) = index.and_then(|index| choices.get(index)?.as_object()) else {
            let text = toast(near, "picker.invalid_selection").await?;
            return tap.answer(Some(&text), false).await.map(|_| ());
        };
        if !known.get("on_choice_selected").is_some_and(is_true) {
            return expired("picker.expired").await;
        }
        let chosen = first_of(choice, &["value"])?;
        let select = async {
            let select = state.part_of("get", ["on_choice_selected"]).await?;
            select.call::<Value>("", (chat, chosen)).await
        };
        let text = match caught(select.await)? {
            Ok(text) => to_text(&text).ok_or_else(for_python)?,
            Err(error) => {
                let error = Problem::new(near, error).await?.shown;
                tracing::error!("Choice picker selection failed: {error}");
                words(near, "picker.apply_error", json!({"error": error})).await?
            }
        };
        self.edit_result(tap, &text).await?;
        tap.answer(None, false).await?;
        near.call("_choice_picker_state.pop", (chat, None::<()>))
            .await
    }
}

macro_rules! list {
    () => {
        settings!(
            "",
            "_MODEL_PAGE_SIZE",
            "_PROVIDER_PAGE_SIZE",
            "format_message.__qualname__"
        )
    };
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._edit_result_text` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._paged_keyboard` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._parse_page` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_back_cancel_row` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_edit` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_nav_row` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_selection` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_show_models` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_show_providers` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._picker_switch` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._provider_button` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._provider_get_label` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._provider_list_text` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._rows_of_two` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._build_provider_keyboard",
        list!(),
        |call, providers: Vec<Value>, page: i64| async {
            let (buttons, info) = self::providers(&Adapter::of(call), &providers, page).await?;
            Ok::<_, HermesError>(Tuple {
                items: (json!(buttons), info),
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._build_model_keyboard",
        list!(),
        |call, models: Vec<Value>, page: i64, provider: Option<Dictionary>| async {
            let (buttons, info) =
                self::models(&Adapter::of(call), &models, page, provider.as_ref()).await?;
            Ok::<_, HermesError>(Tuple {
                items: (json!(buttons), info),
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_model_picker_callback",
        needs!(list!(), tap!(".query.")),
        |call, data: String, chat_id: String| async {
            Adapter::of(call)
                .press_model(&Tap::of(call, ".query."), &data, &chat_id)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_choice_picker_callback",
        needs!(list!(), tap!(".query.")),
        |call, data: String, chat_id: String| async {
            Adapter::of(call)
                .press_choice(&Tap::of(call, ".query."), &data, &chat_id)
                .await
        }
    ),
];
