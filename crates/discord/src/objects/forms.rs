//! Buttons, lists and forms as Hermes makes them: the `discord.ui` of its cards.

use super::{given, no_method, same, text_of};
use crate::ui::{Choice, Item, Kind, Style, View};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use std::sync::{Arc, OnceLock, Weak};

const VIEW: &str = "discord.ui.view:View";
const MODAL: &str = "discord.ui.modal:Modal";
/// How long a view waits when Hermes says nothing.
const PATIENCE: f64 = 180.0;

pub const NAMES: Names = &[
    (
        VIEW,
        Native::Class {
            bases: &["discord.ui.view:BaseView"],
            make: |args, _| Box::pin(async move { Ok(Val::Object(View::new(patience(&args)))) }),
        },
    ),
    ("discord.ui.view:View.__init__", Native::Function(start)),
    (
        MODAL,
        Native::Class {
            bases: &["discord.ui.view:BaseView"],
            make: new_form,
        },
    ),
    ("discord.ui:View", Native::Same(VIEW)),
    ("discord.ui:Modal", Native::Same(MODAL)),
    (
        "discord.ui:Button",
        Native::Class {
            bases: &["discord.ui:Item"],
            make: new_button,
        },
    ),
    (
        "discord.ui:Select",
        Native::Class {
            bases: &["discord.ui:Item"],
            make: new_select,
        },
    ),
    (
        "discord.ui:TextInput",
        Native::Class {
            bases: &["discord.ui:Item"],
            make: new_line,
        },
    ),
    (
        "discord.ui:Label",
        Native::Class {
            bases: &["discord.ui:Item"],
            make: new_label,
        },
    ),
    (
        "discord:SelectOption",
        Native::Class {
            bases: &[],
            make: new_option,
        },
    ),
];

/// The buttons that the cards of Hermes have from their class: the method, the text, the style and the sign.
const BUTTONS: &[(&str, &str, Style, Option<&str>)] = &[
    ("approve_once", "Approve Once", Style::Success, None),
    ("approve_always", "Always Approve", Style::Primary, None),
    ("cancel", "Cancel", Style::Danger, None),
    ("yes_btn", "Yes", Style::Success, Some("✓")),
    ("no_btn", "No", Style::Danger, Some("✗")),
    ("allow_once", "Allow Once", Style::Success, None),
    ("allow_session", "Allow Session", Style::Secondary, None),
    ("allow_always", "Always Allow", Style::Primary, None),
    ("deny", "Deny", Style::Danger, None),
    ("enter_code", "Enter code", Style::Primary, None),
];

fn wrong(text: impl Into<Val>) -> Error {
    Error::new("builtins:TypeError", text)
}

fn patience(args: &Args) -> Option<f64> {
    given(args, "timeout").map_or(Some(PATIENCE), Val::number)
}

/// `View.__init__` for an object of a class of Hermes: gives it the buttons of its class.
fn start(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let me = args.need(0, "self")?;
        let Val::Object(owner) = me else {
            return Err(wrong("self is no object"));
        };
        let view = View::new(patience(&args));
        view.set_owner(owner);
        let (weak, own) = (Arc::downgrade(owner), world.clone());
        view.set_on_timeout(Arc::new(move || {
            let (owner, world) = (weak.upgrade(), own.clone());
            Box::pin(async move {
                let Some(owner) = owner else { return Ok(()) };
                let work = world
                    .call(&Val::Object(owner), "on_timeout", Args::default())
                    .await?;
                world.wait(work).await.map(drop)
            })
        }));
        world.fill(me, same(&view));
        world.set(me, "__view__", same(&view)).await?;
        if let Val::Dict(methods) = world.get(me, "__view_children_items__").await? {
            let methods: Vec<_> = methods
                .items()
                .iter()
                .map(|(name, method)| (name.0.to_text(), method.clone()))
                .collect();
            for (name, method) in methods {
                let known = BUTTONS.iter().find(|(known, ..)| *known == name);
                let (_, label, style, sign) =
                    known.ok_or_else(|| wrong(format!("the button {name} is not known here")))?;
                let button = Item::button(
                    Some((*label).to_owned()),
                    *style,
                    sign.map(str::to_owned),
                    None,
                );
                button.set_callback(Val::object(OfClass {
                    method,
                    owner: Arc::downgrade(owner),
                    item: Arc::downgrade(&button),
                }));
                let button = with_use(button, world);
                view.add(Arc::clone(&button))?;
                world.set(me, &name, same(&button)).await?;
            }
        }
        Ok(Val::None)
    })
}

/// What a button from the class of a card does: the method with the card, the press and the button.
struct OfClass {
    method: Val,
    owner: Weak<dyn Object>,
    item: Weak<Item>,
}

impl Object for OfClass {
    fn class(&self) -> &'static str {
        "discord.ui.view:_ViewCallback"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "callback").then(|| self.method.clone())
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return no_method("_ViewCallback", name);
            }
            let (Some(owner), Some(item)) = (self.owner.upgrade(), self.item.upgrade()) else {
                return Ok(Val::None);
            };
            args.items.insert(0, Val::Object(owner));
            args.items.push(same(&item));
            world.call(&self.method, "__call__", args).await
        })
    }
}

/// Gives a use of the item to the function that Hermes sets as its `callback`.
fn with_use(item: Arc<Item>, world: &World) -> Arc<Item> {
    let (weak, world) = (Arc::downgrade(&item), world.clone());
    item.on_use(Arc::new(move |interaction| {
        let (item, world) = (weak.upgrade(), world.clone());
        Box::pin(async move {
            let function = item.map(|item| item.callback()).unwrap_or_default();
            if function.is_none() {
                return Ok(());
            }
            world
                .run(&function, Args::new([same(&interaction)]))
                .await
                .map(drop)
        })
    }))
}

fn style_of(value: &Val) -> Result<Style> {
    let number = match value {
        Val::Object(object) => object.get("value").and_then(|value| value.int()),
        value => value.int(),
    };
    Ok(match number {
        Some(1) => Style::Primary,
        Some(2) => Style::Secondary,
        Some(3) => Style::Success,
        Some(4) => Style::Danger,
        Some(5) => Style::Link,
        _ => return Err(wrong("style is no ButtonStyle")),
    })
}

fn new_button(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let text = |name| text_of(args.named(name));
        let style = args
            .named("style")
            .map_or(Ok(Style::Secondary), style_of)?;
        let button = match text("url") {
            Some(url) => Item::link(text("label"), url),
            None => Item::button(text("label"), style, text("emoji"), text("custom_id")),
        };
        button.set_disabled(args.named("disabled").is_some_and(Val::is_true));
        Ok(Val::Object(with_use(button, world)))
    })
}

fn new_select(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let text = |name| text_of(args.named(name));
        let options = match args.named("options") {
            Some(options) => world.items(options).await?,
            None => Vec::new(),
        };
        let options = options.iter().map(|option| {
            let option = option.as_object::<Choosable>();
            option
                .map(|option| option.0.clone())
                .ok_or_else(|| wrong("all options must be SelectOption"))
        });
        let select = Item::select(
            text("placeholder"),
            options.collect::<Result<_>>()?,
            text("custom_id"),
        );
        select.set_disabled(args.named("disabled").is_some_and(Val::is_true));
        Ok(Val::Object(with_use(select, world)))
    })
}

fn new_line(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let number = |name| {
            args.named(name)
                .and_then(Val::int)
                .and_then(|number| u64::try_from(number).ok())
        };
        Ok(Val::Object(Item::text(
            number("min_length"),
            number("max_length"),
            text_of(args.named("custom_id")),
        )))
    })
}

fn new_label(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let inner = args.need(usize::MAX, "component")?.as_object::<Item>();
        Ok(Val::Object(Item::labelled(
            args.need(usize::MAX, "text")?.to_text(),
            inner.ok_or_else(|| wrong("component is no Item"))?,
        )))
    })
}

/// One of the choices of a list.
struct Choosable(Choice);

fn new_option(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let label = args.need(usize::MAX, "label")?.to_text();
        let value = text_of(args.named("value")).unwrap_or_else(|| label.clone());
        Ok(Val::object(Choosable(Choice {
            label,
            value,
            description: text_of(args.named("description")),
        })))
    })
}

impl Object for Choosable {
    fn class(&self) -> &'static str {
        "discord:SelectOption"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "label" => Some(self.0.label.as_str().into()),
            "value" => Some(self.0.value.as_str().into()),
            "description" => Some(self.0.description.as_deref().into()),
            _ => None,
        }
    }
}

impl Object for Item {
    fn class(&self) -> &'static str {
        match self.kind() {
            Kind::Button { .. } => "discord.ui:Button",
            Kind::Select { .. } => "discord.ui:Select",
            Kind::Text { .. } => "discord.ui:TextInput",
            Kind::Label { .. } => "discord.ui:Label",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        match (name, self.kind()) {
            ("custom_id", Kind::Label { .. }) => None,
            ("custom_id", _) => Some(self.custom_id.as_deref().into()),
            ("disabled", Kind::Button { .. } | Kind::Select { .. }) => {
                Some(self.is_disabled().into())
            }
            ("callback", Kind::Button { .. } | Kind::Select { .. }) => {
                Some(self.callback()).filter(|function| !function.is_none())
            }
            ("label", Kind::Button { label, .. }) => Some(label.into()),
            ("url", Kind::Button { url, .. }) => Some(url.into()),
            ("style", Kind::Button { style, .. }) => Some(super::parts::Named::style(style)),
            ("placeholder", Kind::Select { placeholder, .. }) => Some(placeholder.into()),
            ("options", Kind::Select { options, .. }) => Some(
                options
                    .into_iter()
                    .map(|option| Val::object(Choosable(option)))
                    .collect(),
            ),
            ("values", Kind::Select { values, .. }) => Some(values.into_iter().collect()),
            ("value", Kind::Text { value, .. }) => Some(value.unwrap_or_default().into()),
            ("text", Kind::Label { text, .. }) => Some(text.into()),
            ("component", Kind::Label { inner, .. }) => Some(same(&inner)),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "callback" => self.set_callback(value),
            "disabled" => self.set_disabled(value.is_true()),
            "label" => self.set_label(text_of(Some(&value))),
            _ => return false,
        }
        true
    }
}

fn new_form(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let title = args.need(usize::MAX, "title")?.to_text();
        // `Modal` waits without an end when Hermes says nothing.
        let patience = given(&args, "timeout").and_then(Val::number);
        let me: Arc<OnceLock<Weak<View>>> = Arc::default();
        let (known, world) = (Arc::clone(&me), world.clone());
        let form = View::form(
            title,
            patience,
            Arc::new(move |interaction| {
                let form = known.get().and_then(Weak::upgrade);
                let function = form.and_then(|form| form.field("on_submit"));
                let world = world.clone();
                Box::pin(async move {
                    let Some(function) = function else {
                        return Ok(());
                    };
                    world
                        .run(&function, Args::new([same(&interaction)]))
                        .await
                        .map(drop)
                })
            }),
        );
        me.set(Arc::downgrade(&form)).ok();
        Ok(Val::Object(form))
    })
}

/// The items under a message, or a form.
impl Object for View {
    fn class(&self) -> &'static str {
        if self.is_form() { MODAL } else { VIEW }
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "timeout" => Some(self.timeout().into()),
            "children" => Some(self.items().iter().map(same).collect()),
            "title" if self.is_form() => Some(self.title().into()),
            "custom_id" if self.is_form() => Some(self.custom_id().into()),
            _ => self.field(name),
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "timeout" => self.set_timeout(value.number()),
            "children" => return false,
            _ => self.set_field(name, value),
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        [
            "add_item",
            "remove_item",
            "clear_items",
            "stop",
            "is_finished",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let item = || {
                let item = args.need(0, "item")?;
                let known = item.as_object::<Item>();
                known.ok_or_else(|| wrong(format!("expected Item not {}", item.repr())))
            };
            match name {
                "add_item" => self.add(item()?)?,
                "remove_item" => self.remove(&item()?),
                "clear_items" => self.clear(),
                "stop" => {
                    Self::stop(&self);
                    return Ok(Val::None);
                }
                "is_finished" => return Ok(Self::is_finished(&self).into()),
                _ => return no_method("View", name),
            }
            Ok(Val::Object(self))
        })
    }
}
