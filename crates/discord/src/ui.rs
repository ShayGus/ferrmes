//! Buttons, lists to choose from and forms: the `discord.ui` that Hermes uses.

use crate::{
    interaction::Interaction,
    model::{Cell, Id},
};
use ferrmes_objects as objects;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::Duration,
};
use tokio::{sync::watch, task::AbortHandle, time::Instant};

const ROWS: usize = 5;
const ROW_WIDTH: usize = 5;
const MOST_ITEMS: usize = 25;
const MOST_IN_FORM: usize = 5;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The colour of a button, with the number that Discord uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Primary = 1,
    Secondary = 2,
    Success = 3,
    Danger = 4,
    Link = 5,
}

impl Style {
    /// The style with this name in `discord.ButtonStyle`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "primary" | "blurple" => Self::Primary,
            "secondary" | "grey" | "gray" => Self::Secondary,
            "success" | "green" => Self::Success,
            "danger" | "red" => Self::Danger,
            "link" | "url" => Self::Link,
            _ => return None,
        })
    }
}

/// What one can choose in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub value: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Kind {
    Button {
        label: Option<String>,
        style: Style,
        emoji: Option<String>,
        url: Option<String>,
    },
    Select {
        placeholder: Option<String>,
        options: Vec<Choice>,
        values: Vec<String>,
    },
    /// One line of text in a form.
    Text {
        min: Option<u64>,
        max: Option<u64>,
        value: Option<String>,
    },
    /// The name of an item in a form.
    Label { text: String, inner: Arc<Item> },
}

#[derive(Debug, Clone)]
struct ItemData {
    kind: Kind,
    disabled: bool,
    row: usize,
}

/// What happens when somebody uses an item.
pub type Action =
    Arc<dyn Fn(Arc<Interaction>) -> BoxFuture<'static, objects::Result<()>> + Send + Sync>;

/// A button, a list, a line of a form, or its label.
pub struct Item {
    pub custom_id: Option<String>,
    data: Cell<ItemData>,
    action: Mutex<Option<Action>>,
    /// The function of Hermes for a use, when it has one.
    callback: Mutex<objects::Val>,
}

impl std::fmt::Debug for Item {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.debug_struct("Item")
            .field("custom_id", &self.custom_id)
            .field("kind", &self.kind())
            .finish_non_exhaustive()
    }
}

/// The name that an item gets when Hermes gives none.
fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl Item {
    fn new(kind: Kind, custom_id: Option<String>) -> Arc<Self> {
        let data = Cell::new(ItemData {
            kind,
            disabled: false,
            row: 0,
        });
        Arc::new(Self {
            custom_id,
            data,
            action: Mutex::default(),
            callback: Mutex::default(),
        })
    }

    pub fn button(
        label: Option<String>,
        style: Style,
        emoji: Option<String>,
        custom_id: Option<String>,
    ) -> Arc<Self> {
        let kind = Kind::Button {
            label,
            style,
            emoji,
            url: None,
        };
        Self::new(kind, Some(custom_id.unwrap_or_else(new_id)))
    }

    pub fn link(label: Option<String>, url: String) -> Arc<Self> {
        Self::new(
            Kind::Button {
                label,
                style: Style::Link,
                emoji: None,
                url: Some(url),
            },
            None,
        )
    }

    pub fn select(
        placeholder: Option<String>,
        options: Vec<Choice>,
        custom_id: Option<String>,
    ) -> Arc<Self> {
        let kind = Kind::Select {
            placeholder,
            options,
            values: Vec::new(),
        };
        Self::new(kind, Some(custom_id.unwrap_or_else(new_id)))
    }

    pub fn text(min: Option<u64>, max: Option<u64>, custom_id: Option<String>) -> Arc<Self> {
        Self::new(
            Kind::Text {
                min,
                max,
                value: None,
            },
            Some(custom_id.unwrap_or_else(new_id)),
        )
    }

    pub fn labelled(text: String, inner: Arc<Self>) -> Arc<Self> {
        Self::new(Kind::Label { text, inner }, None)
    }

    #[must_use]
    pub fn on_use(self: Arc<Self>, action: Action) -> Arc<Self> {
        self.set_action(action);
        self
    }

    pub fn set_action(&self, action: Action) {
        *lock(&self.action) = Some(action);
    }

    pub fn action(&self) -> Option<Action> {
        lock(&self.action).clone()
    }

    pub fn callback(&self) -> objects::Val {
        lock(&self.callback).clone()
    }

    pub fn set_callback(&self, function: objects::Val) {
        *lock(&self.callback) = function;
    }

    pub fn kind(&self) -> Kind {
        self.data.read(|item| item.kind.clone())
    }

    pub fn is_disabled(&self) -> bool {
        self.data.read(|item| item.disabled)
    }

    pub fn set_disabled(&self, disabled: bool) {
        self.data.write(|item| item.disabled = disabled);
    }

    pub fn label(&self) -> Option<String> {
        match self.kind() {
            Kind::Button { label, .. } => label,
            _ => None,
        }
    }

    pub fn set_label(&self, new: Option<String>) {
        self.data.write(|item| {
            if let Kind::Button { label, .. } = &mut item.kind {
                *label = new;
            }
        });
    }

    /// What somebody wrote into this line of a form.
    pub fn value(&self) -> Option<String> {
        match self.kind() {
            Kind::Text { value, .. } => value,
            _ => None,
        }
    }

    /// What somebody chose in this list.
    pub fn values(&self) -> Vec<String> {
        match self.kind() {
            Kind::Select { values, .. } => values,
            _ => Vec::new(),
        }
    }

    /// Whether Discord tells the bot when somebody uses this item.
    fn is_active(&self) -> bool {
        self.custom_id.is_some() && !matches!(self.kind(), Kind::Text { .. } | Kind::Label { .. })
    }

    /// How much of a row it takes.
    fn width(&self) -> usize {
        self.data.read(|item| {
            if matches!(item.kind, Kind::Button { .. }) {
                1
            } else {
                ROW_WIDTH
            }
        })
    }

    /// The type and the name with which Discord says which item somebody used.
    fn key(&self) -> Option<(u64, String)> {
        self.is_active().then_some(())?;
        let number = self.data.read(|item| {
            if matches!(item.kind, Kind::Button { .. }) {
                2
            } else {
                3
            }
        });
        Some((number, self.custom_id.clone()?))
    }

    /// Takes over what somebody wrote or chose.
    fn take(&self, data: &Value) {
        self.data.write(|item| match &mut item.kind {
            Kind::Select { values, .. } => {
                let chosen = data["values"].as_array().into_iter().flatten();
                *values = chosen
                    .filter_map(|value| value.as_str().map(str::to_owned))
                    .collect();
            }
            Kind::Text { value, .. } => *value = data["value"].as_str().map(str::to_owned),
            Kind::Button { .. } | Kind::Label { .. } => {}
        });
    }

    /// Takes over how the item looks in the message now.
    fn refresh(&self, data: &Value) {
        let text = |name: &str| data[name].as_str().map(str::to_owned);
        self.data.write(|item| {
            item.disabled = data["disabled"].as_bool().unwrap_or(false);
            match &mut item.kind {
                Kind::Button { label, url, .. } => (*label, *url) = (text("label"), text("url")),
                Kind::Select {
                    placeholder,
                    options,
                    ..
                } => {
                    *placeholder = text("placeholder");
                    let new = data["options"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|option| Choice {
                            label: option["label"].as_str().unwrap_or_default().to_owned(),
                            value: option["value"].as_str().unwrap_or_default().to_owned(),
                            description: option["description"].as_str().map(str::to_owned),
                        });
                    *options = new.collect();
                }
                Kind::Text { .. } | Kind::Label { .. } => {}
            }
        });
    }

    pub fn to_json(&self) -> Value {
        let item = self.data.get();
        let mut data = match &item.kind {
            Kind::Button { style, .. } => {
                json!({"type": 2, "style": *style as u8, "disabled": item.disabled})
            }
            Kind::Select { .. } => {
                json!({"type": 3, "custom_id": self.custom_id, "min_values": 1, "max_values": 1,
                "disabled": item.disabled, "required": true})
            }
            Kind::Text { .. } => {
                json!({"type": 4, "style": 1, "label": null, "custom_id": self.custom_id, "required": true})
            }
            Kind::Label { text, inner } => {
                return json!({"type": 18, "label": text, "component": inner.to_json()});
            }
        };
        let mut add = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                data[name] = value;
            }
        };
        let filled = |text: &Option<String>| {
            text.clone()
                .filter(|text| !text.is_empty())
                .map(Value::from)
        };
        match &item.kind {
            Kind::Button {
                label, emoji, url, ..
            } => {
                add("label", filled(label));
                add("custom_id", self.custom_id.clone().map(Value::from));
                add("url", filled(url));
                add(
                    "emoji",
                    emoji.as_ref().map(|name| json!({"id": null, "name": name})),
                );
            }
            Kind::Select {
                placeholder,
                options,
                ..
            } => {
                add("placeholder", filled(placeholder));
                let options = options.iter().map(|option| {
                    let mut data =
                        json!({"label": option.label, "value": option.value, "default": false});
                    if let Some(text) = filled(&option.description) {
                        data["description"] = text;
                    }
                    data
                });
                let options: Vec<_> = options.collect();
                add("options", (!options.is_empty()).then(|| options.into()));
            }
            Kind::Text { min, max, value } => {
                add("value", filled(value));
                add("min_length", min.filter(|min| *min != 0).map(Value::from));
                add("max_length", max.filter(|max| *max != 0).map(Value::from));
            }
            Kind::Label { .. } => {}
        }
        data
    }
}

/// What the owner of a view does at the end of its time, and with a sent form.
pub type Expired = Arc<dyn Fn() -> BoxFuture<'static, objects::Result<()>> + Send + Sync>;

/// The place of a view in the store: the message, and the keys of its items.
#[derive(Default)]
struct Kept {
    store: Weak<Store>,
    message: Option<Id>,
    keys: HashSet<(u64, String)>,
    /// The object of Hermes that has the view must live as long as somebody can use the view.
    _owner: Option<Arc<dyn objects::Object>>,
}

/// What makes a view a form: its title and what happens when somebody sends it.
struct Form {
    title: String,
    custom_id: String,
    on_submit: Action,
}

/// The items under a message, or a form.
pub struct View {
    items: Mutex<Vec<Arc<Item>>>,
    timeout: Mutex<Option<f64>>,
    expiry: Mutex<Option<Instant>>,
    timer: Mutex<Option<AbortHandle>>,
    /// `Some(true)`: its time is over. `Some(false)`: somebody stopped it.
    ended: watch::Sender<Option<bool>>,
    on_timeout: Mutex<Option<Expired>>,
    form: Option<Form>,
    kept: Mutex<Option<Kept>>,
    owner: Mutex<Option<Weak<dyn objects::Object>>>,
    /// The fields that Hermes puts on a form.
    fields: Mutex<HashMap<String, objects::Val>>,
}

impl std::fmt::Debug for View {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.debug_struct("View")
            .field("items", &self.items())
            .finish_non_exhaustive()
    }
}

/// An item does not fit into a view.
fn full(text: &str) -> objects::Error {
    objects::Error::new("builtins:ValueError", text)
}

impl View {
    /// A view that ends when nobody uses it for `timeout` seconds.
    pub fn new(timeout: Option<f64>) -> Arc<Self> {
        Self::of(timeout, None)
    }

    pub fn form(title: String, timeout: Option<f64>, on_submit: Action) -> Arc<Self> {
        Self::of(
            timeout,
            Some(Form {
                title,
                custom_id: new_id(),
                on_submit,
            }),
        )
    }

    fn of(timeout: Option<f64>, form: Option<Form>) -> Arc<Self> {
        Arc::new(Self {
            items: Mutex::default(),
            timeout: Mutex::new(timeout),
            expiry: Mutex::default(),
            timer: Mutex::default(),
            ended: watch::Sender::new(None),
            on_timeout: Mutex::default(),
            form,
            kept: Mutex::default(),
            owner: Mutex::default(),
            fields: Mutex::default(),
        })
    }

    /// The object of Hermes whose view this is.
    pub fn set_owner(&self, owner: &Arc<dyn objects::Object>) {
        *lock(&self.owner) = Some(Arc::downgrade(owner));
    }

    pub fn owner(&self) -> Option<Arc<dyn objects::Object>> {
        lock(&self.owner).as_ref()?.upgrade()
    }

    pub fn is_form(&self) -> bool {
        self.form.is_some()
    }

    pub fn title(&self) -> Option<&str> {
        self.form.as_ref().map(|form| form.title.as_str())
    }

    pub fn field(&self, name: &str) -> Option<objects::Val> {
        lock(&self.fields).get(name).cloned()
    }

    pub fn set_field(&self, name: &str, value: objects::Val) {
        lock(&self.fields).insert(name.to_owned(), value);
    }

    pub fn set_on_timeout(&self, action: Expired) {
        *lock(&self.on_timeout) = Some(action);
    }

    pub fn items(&self) -> Vec<Arc<Item>> {
        lock(&self.items).clone()
    }

    /// The items and those inside a label.
    fn all_items(&self) -> Vec<Arc<Item>> {
        let inner = |item: Arc<Item>| match item.kind() {
            Kind::Label { inner, .. } => vec![item, inner],
            _ => vec![item],
        };
        self.items().into_iter().flat_map(inner).collect()
    }

    /// Puts an item into the first row that has room.
    pub fn add(&self, item: Arc<Item>) -> objects::Result<()> {
        let mut items = lock(&self.items);
        if self.form.is_some() {
            if items.len() >= MOST_IN_FORM {
                return Err(full("maximum number of children exceeded (5)"));
            }
        } else {
            if items.len() >= MOST_ITEMS {
                return Err(full("maximum number of children exceeded"));
            }
            let used = |row| {
                items
                    .iter()
                    .filter(|item| item.data.read(|item| item.row) == row)
                    .map(|item| item.width())
                    .sum::<usize>()
            };
            let row = (0..ROWS).find(|row| used(*row) + item.width() <= ROW_WIDTH);
            let row = row.ok_or_else(|| full("could not find open space for item"))?;
            item.data.write(|item| item.row = row);
        }
        items.push(item);
        Ok(())
    }

    pub fn remove(&self, item: &Arc<Item>) {
        lock(&self.items).retain(|other| !Arc::ptr_eq(other, item));
    }

    pub fn clear(&self) {
        lock(&self.items).clear();
    }

    pub fn disable_all(&self) {
        for item in self.items() {
            item.set_disabled(true);
        }
    }

    pub fn timeout(&self) -> Option<f64> {
        *lock(&self.timeout)
    }

    pub fn set_timeout(&self, timeout: Option<f64>) {
        *lock(&self.timeout) = timeout;
        self.renew();
    }

    fn renew(&self) {
        *lock(&self.expiry) = self
            .timeout()
            .map(|time| Instant::now() + crate::seconds(time));
    }

    pub fn is_finished(&self) -> bool {
        self.ended.borrow().is_some()
    }

    /// Whether the bot must know this view to answer when somebody uses it.
    pub fn is_active(&self) -> bool {
        self.all_items().iter().any(|item| item.is_active())
    }

    pub fn custom_id(&self) -> Option<&str> {
        self.form.as_ref().map(|form| form.custom_id.as_str())
    }

    /// The components of the message, in rows.
    pub fn to_json(&self) -> Value {
        let items = self.items();
        if self.form.is_some() {
            return items.iter().map(|item| item.to_json()).collect();
        }
        let row = |row: usize| {
            let items = items
                .iter()
                .filter(|item| item.data.read(|item| item.row) == row);
            let items: Vec<_> = items.map(|item| item.to_json()).collect();
            (!items.is_empty()).then(|| json!({"type": 1, "components": items}))
        };
        (0..ROWS).filter_map(row).collect()
    }

    /// The form as Discord shows it.
    pub fn to_form(&self) -> Value {
        let form = self.form.as_ref();
        json!({"custom_id": self.custom_id(), "title": form.map(|form| form.title.as_str()), "components": self.to_json()})
    }

    /// Ends the view. Nothing answers to its items after that.
    pub fn stop(&self) {
        self.end(false);
        *lock(&self.expiry) = None;
        if let Some(timer) = lock(&self.timer).take() {
            timer.abort();
        }
        self.leave();
    }

    fn end(&self, expired: bool) -> bool {
        self.ended.send_if_modified(|ended| {
            let first = ended.is_none();
            if first {
                *ended = Some(expired);
            }
            first
        })
    }

    fn leave(&self) {
        let kept = lock(&self.kept).take();
        if let Some(kept) = kept
            && let Some(store) = kept.store.upgrade()
        {
            store.remove(self, &kept);
        }
    }

    /// Waits for the end of the time, which is later each time that somebody uses the view.
    fn watch(self: &Arc<Self>) {
        self.renew();
        let view = Arc::downgrade(self);
        let timer = self.timeout().map(|_| {
            tokio::spawn(async move {
                loop {
                    let Some(expiry) = view.upgrade().map(|view| *lock(&view.expiry)) else {
                        return;
                    };
                    match expiry {
                        Some(expiry) if Instant::now() < expiry => {
                            tokio::time::sleep_until(expiry).await;
                        }
                        Some(_) => break,
                        None => return,
                    }
                }
                let Some(view) = view.upgrade() else { return };
                // The end of the time must not stop itself.
                drop(lock(&view.timer).take());
                view.expire();
            })
            .abort_handle()
        });
        if let Some(old) = std::mem::replace(&mut *lock(&self.timer), timer) {
            old.abort();
        }
    }

    fn expire(&self) {
        if self.is_finished() {
            return;
        }
        self.leave();
        self.end(true);
        if let Some(action) = lock(&self.on_timeout).clone() {
            tokio::spawn(async move {
                if let Err(error) = action().await {
                    tracing::error!("Task exception was never retrieved: {error}");
                }
            });
        }
    }

    /// Takes over how the message looks now.
    fn refresh(&self, components: &Value) {
        let items = self.all_items();
        let mut open: Vec<&Value> = components.as_array().into_iter().flatten().collect();
        while let Some(component) = open.pop() {
            if let Some(inner) = component["components"].as_array() {
                open.extend(inner);
                continue;
            }
            let Some(id) = component["custom_id"].as_str() else {
                continue;
            };
            let known = items
                .iter()
                .find(|item| item.is_active() && item.custom_id.as_deref() == Some(id));
            if let Some(item) = known {
                item.refresh(component);
            } else {
                tracing::debug!(
                    "View interaction referenced an unknown item custom_id {id}. Discarding"
                );
            }
        }
    }
}

type Known = HashMap<(u64, String), (Arc<View>, Arc<Item>)>;

#[derive(Default)]
struct Stored {
    /// The items of each message. A view without a known message has `None`.
    views: HashMap<Option<Id>, Known>,
    messages: HashMap<Id, Arc<View>>,
    forms: HashMap<String, Arc<View>>,
}

/// The views and forms that wait for somebody.
#[derive(Default)]
pub struct Store(Mutex<Stored>);

impl Store {
    pub fn add(self: &Arc<Self>, view: &Arc<View>, message: Option<Id>) {
        let keys: HashSet<_> = view
            .all_items()
            .iter()
            .filter_map(|item| item.key())
            .collect();
        let kept = Kept {
            store: Arc::downgrade(self),
            message,
            keys: keys.clone(),
            _owner: view.owner(),
        };
        let before = lock(&view.kept).replace(kept);
        {
            let mut stored = lock(&self.0);
            if let Some(id) = view.custom_id() {
                stored.forms.insert(id.to_owned(), Arc::clone(view));
            } else {
                let known = stored.views.entry(message).or_default();
                for item in view.all_items() {
                    if let Some(key) = item.key() {
                        known.insert(key, (Arc::clone(view), item));
                    }
                }
                // What the view had before and has no more.
                for key in before
                    .iter()
                    .flat_map(|before| before.keys.difference(&keys))
                {
                    known.remove(key);
                }
                if known.is_empty() {
                    stored.views.remove(&message);
                }
                if let Some(message) = message
                    && !keys.is_empty()
                {
                    stored.messages.insert(message, Arc::clone(view));
                }
            }
        }
        view.watch();
    }

    fn remove(&self, view: &View, kept: &Kept) {
        let mut stored = lock(&self.0);
        if let Some(id) = view.custom_id() {
            stored.forms.remove(id);
            return;
        }
        if let Some(known) = stored.views.get_mut(&kept.message) {
            for key in &kept.keys {
                known.remove(key);
            }
            if known.is_empty() {
                stored.views.remove(&kept.message);
            }
        }
        if let Some(message) = kept.message {
            stored.messages.remove(&message);
        }
    }

    /// Before the bot changes a message: what Discord says about its old items does not count.
    pub fn forget_message(&self, message: Id) {
        lock(&self.0).messages.remove(&message);
    }

    /// Discord said how the items of a message look now.
    pub fn refresh(&self, message: Id, components: &Value) {
        let view = lock(&self.0).messages.get(&message).cloned();
        if let Some(view) = view {
            view.refresh(components);
        }
    }

    /// Somebody used an item.
    pub fn used(&self, message: Option<Id>, interaction: &Arc<Interaction>) {
        let data = &interaction.data;
        let key = (
            data["component_type"].as_u64().unwrap_or(0),
            data["custom_id"].as_str().unwrap_or_default().to_owned(),
        );
        let found = {
            let stored = lock(&self.0);
            let in_place = |place: &Option<Id>| {
                stored
                    .views
                    .get(place)
                    .and_then(|known| known.get(&key))
                    .cloned()
            };
            message
                .and_then(|message| in_place(&Some(message)))
                .or_else(|| in_place(&None))
        };
        let Some((view, item)) = found.filter(|(view, _)| !view.is_finished()) else {
            return;
        };
        let interaction = Arc::clone(interaction);
        tokio::spawn(async move {
            item.take(&interaction.data);
            if view.timeout().is_some_and(|time| time != 0.0) {
                view.renew();
            }
            let Some(action) = item.action() else { return };
            if let Err(error) = action(interaction).await {
                tracing::error!("Ignoring exception in view {view:?} for item {item:?}: {error}");
            }
        });
    }

    /// Somebody sent a form.
    pub fn sent(&self, interaction: &Arc<Interaction>) {
        let id = interaction.data["custom_id"].as_str().unwrap_or_default();
        let Some(form) = lock(&self.0).forms.get(id).cloned() else {
            tracing::debug!("Modal interaction referencing unknown custom_id {id}. Discarding");
            return;
        };
        let interaction = Arc::clone(interaction);
        tokio::spawn(async move {
            if form.timeout().is_some_and(|time| time != 0.0) {
                form.renew();
            }
            let items = form.all_items();
            let mut open: Vec<&Value> = interaction.data["components"]
                .as_array()
                .into_iter()
                .flatten()
                .collect();
            while let Some(component) = open.pop() {
                open.extend(component["components"].as_array().into_iter().flatten());
                if component["component"].is_object() {
                    open.push(&component["component"]);
                }
                let id = component["custom_id"].as_str();
                if let Some(item) = items
                    .iter()
                    .find(|item| id.is_some() && item.custom_id.as_deref() == id)
                {
                    item.take(component);
                }
            }
            let Some(rules) = &form.form else { return };
            match (rules.on_submit)(interaction).await {
                Ok(()) => form.stop(),
                Err(error) => {
                    tracing::error!("Ignoring exception in modal {:?}: {error}", rules.title);
                }
            }
        });
    }
}

/// How long a view of a message that only one person sees can live. Discord forgets such a message after that.
pub const EPHEMERAL_TIME: Duration = Duration::from_mins(15);
