//! Finds who can send: the adapter of the running gateway, or a function of the plugin that works without a gateway.

use serde_json::{Map, Value, json};

use super::{
    NOTHING_LEFT, Outcome, Result, caught, entry, find_plugins, is_true,
    parts::{File, is_sound, way},
    refused, refused_clean, shown,
};
use crate::gateway::{
    delivery::{
        media::{ending, is_missing_module},
        sent::Sent,
    },
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const REFUSED: &str = "gateway.outbound.senders:SharedBotTargetRefused";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.outbound.senders:_live_adapter",
        &[],
        |call| async {
            let platform = Live::argument(call, "platform");
            let items = running(&platform).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.outbound.senders:_plugin_standalone_sender",
        &[],
        |call, platform_name: String, label: Option<String>, discover: Value| async {
            let any = Live::argument(call, "platform_name");
            if is_true(&discover) {
                find_plugins(&any).await?;
            }
            let send = match entry(&any, &platform_name).await? {
                Some(entry) => entry.child("standalone_sender_fn").await?,
                None => None,
            };
            let error = send.is_none().then(|| {
                let name = label.filter(|label| !label.is_empty());
                let name = name.unwrap_or(platform_name);
                let text = format!("{name} plugin not registered or missing standalone_sender_fn");
                json!({ "error": text })
            });
            Ok(Tuple {
                items: (send, error),
            })
        }
    ),
    flow!(
        "gateway.outbound.senders:_accepts_kwarg",
        &[],
        |call, name: String| async { takes(&Live::argument(call, "fn"), &name).await }
    ),
    flow!(
        "gateway.outbound.senders:_optional_sender_kwargs",
        &[],
        |call, kwargs: Dict| async {
            let send = Live::argument(call, "sender");
            let check = send.other("gateway.outbound.senders:_accepts_kwarg");
            let mut taken = Map::new();
            for (name, value) in kwargs.0 {
                if !value.is_null() && check.says("", (&send, &name)).await? {
                    taken.insert(name, value);
                }
            }
            Ok(taken)
        }
    ),
    flow!(
        "gateway.outbound.senders:_registry_standalone_send",
        &[],
        |call| async {
            let app = Live::argument(call, "platform_name");
            let find = app.other("gateway.outbound.senders:_plugin_standalone_sender");
            let found = find.part_of("", [&app]).await?;
            if let Some(error) = found.item(1).await? {
                return Ok(Some(error));
            }
            let send = found.part_of("__getitem__", [0]).await?;
            let args = ["pconfig", "chat_id", "message"].map(|name| app.given(name));
            let topic = json!({"thread_id": app.given("thread_id")});
            send.make_named("", args, topic).await
        }
    ),
    flow!(
        "gateway.outbound.senders:_send_matrix_via_adapter",
        &[],
        |call, thread_id: Value| async {
            let any = Live::argument(call, "pconfig");
            matrix(&any, &thread_id).await.map(Outcome::value)
        }
    ),
    flow!(
        "gateway.outbound.senders:_matrix_send_core",
        &[],
        |call, chat_id: Value, message: String, media_files: Vec<File>, metadata: Value| async {
            let adapter = Live::argument(call, "adapter");
            let place = Room {
                adapter,
                chat: chat_id,
                about: json!({ "metadata": metadata }),
            };
            let done = place.send(call, &message, &media_files).await;
            done.map(Outcome::value)
        }
    ),
];

/// The gateway of this process and its adapter for the app. A profile gets only its own adapter, or the shared one for a
/// chat that belongs to this profile.
async fn running<'a>(platform: &Live<'a>) -> Result<(Option<Live<'a>>, Option<Live<'a>>)> {
    let gateway = platform.other("gateway.run:_gateway_runner_ref");
    let Some(gateway) = caught(gateway.make("", ()).await)?.ok().flatten() else {
        return Ok((None, None));
    };
    let work = async {
        let Some(find) = gateway.method("_authorization_adapter").await? else {
            // Some tests have a gateway without profiles.
            let adapter = gateway.part("adapters").await?;
            return Ok((adapter.make("get", [platform]).await?, None));
        };
        let profile = "hermes_cli.profiles:get_active_profile_name";
        let profile: Value = platform.function(profile, ()).await?;
        let Some(adapter) = find.make("", (platform, &profile)).await? else {
            return Ok((None, None));
        };
        let place = (platform.given("chat_id"), platform.given("thread_id"));
        let may = (platform, &profile, place.0, place.1);
        let is_allowed = gateway.says("_shared_bot_target_allowed", may).await?;
        Ok((Some(adapter), (!is_allowed).then_some(profile)))
    };
    let Ok((adapter, stranger)) = caught(work.await)? else {
        let warning: Option<String> = platform.given("lookup_failed_warning").field("").await?;
        if let Some(warning) = warning.filter(|warning| !warning.is_empty()) {
            tracing::warn!("{warning}");
        }
        return Ok((Some(gateway), None));
    };
    let Some(profile) = stranger else {
        return Ok((Some(gateway), adapter));
    };
    let name: Option<Value> = platform.known_field("value").await?;
    let name = match name {
        Some(name) => shown(&name),
        None => platform.function("builtins:str", [platform]).await?,
    };
    let chat: Value = platform.given("chat_id").field("").await?;
    let topic: Value = platform.given("thread_id").field("").await?;
    let topic = if is_true(&topic) {
        format!(" thread {}", shown(&topic))
    } else {
        String::new()
    };
    let (profile, chat) = (shown(&profile), shown(&chat));
    let text = format!(
        "Profile '{profile}' shares the default profile's bot and no gateway.profile_routes entry routes {name}:\
         {chat}{topic} to it; refusing to send through the shared bot."
    );
    Err(HermesError::new(REFUSED, text))
}

/// Whether the function takes an argument with this name. The answer is yes for a function that Python cannot look into.
async fn takes(function: &Live<'_>, name: &str) -> Result<bool> {
    let look = function.other("gateway.outbound.senders:inspect.signature");
    let signature = match look.part_of("", [function]).await {
        Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => {
            return Ok(true);
        }
        signature => signature?,
    };
    for parameter in signature
        .part_of("parameters.values", ())
        .await?
        .items()
        .await?
    {
        let kind: i64 = parameter.field("kind.value").await?;
        // 4 is `**kwargs`, and 0 is an argument without a name for the caller.
        if kind == 4 || (kind != 0 && parameter.field::<String>("name").await? == name) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Matrix encrypts each message. The adapter of the gateway has the keys already, and a new one for each message uses up
/// the keys of the other side. So a new one comes only when no gateway runs here.
async fn matrix<'a>(any: &Live<'a>, topic: &Value) -> Result<Outcome<'a>> {
    let about = if is_true(topic) {
        json!({ "thread_id": topic })
    } else {
        Value::Null
    };
    let files = any.given("media_files");
    let files = if files.is_true().await? {
        json!(files)
    } else {
        json!([])
    };
    let send = any.other("gateway.outbound.senders:_matrix_send_core");
    let send = async |adapter: &Live<'a>| {
        let text = (any.given("chat_id"), any.given("message"));
        let result = send
            .make("", (adapter, text.0, text.1, &files, &about))
            .await?;
        Outcome::of(result).await
    };
    let live = any.other("gateway.outbound.senders:_live_adapter");
    let app = any.other("gateway.config:Platform.MATRIX");
    let warning = json!({
        "lookup_failed_warning": "Matrix: live gateway adapter lookup failed; falling back to an ephemeral connect \
                                  (may re-init E2EE per send)",
    });
    let live = live.make_named("", (app, any.given("chat_id"), topic), warning);
    let live = match live.await {
        Err(error) if error.is(REFUSED) => return refused_clean(any, &error.text()).await,
        live => live?,
    };
    let live = match live {
        Some(live) => live.item(1).await?,
        None => None,
    };
    if let Some(adapter) = live {
        // It belongs to the gateway, so nobody ends its connection here.
        return send(&adapter).await;
    }
    let class = any.other("plugins.platforms.matrix.adapter:MatrixAdapter");
    let class = match class.part("").await {
        Err(error) if is_missing_module(&error) => {
            let hint = "gateway.outbound.senders:install_hint";
            let hint: String = any.function(hint, ["matrix"]).await?;
            return Ok(refused(format!(
                "Matrix dependencies not installed. Run: {hint}"
            )));
        }
        class => class?,
    };
    let adapter = class.part_of("", [any]).await?;
    let work = async {
        if !adapter.says("connect", ()).await? {
            return refused_clean(any, "Matrix connect failed").await;
        }
        send(&adapter).await
    };
    let done = work.await;
    let done = match caught(done) {
        Ok(Ok(done)) => Ok(done),
        Ok(Err(error)) => {
            refused_clean(any, &format!("Matrix send failed: {}", error.text())).await
        }
        Err(error) => Err(error),
    };
    caught(adapter.run("disconnect", ()).await)?.ok();
    done
}

/// A room of Matrix.
struct Room<'a> {
    adapter: Live<'a>,
    chat: Value,
    about: Value,
}

impl<'a> Room<'a> {
    async fn send(&self, call: &'a Call, text: &str, files: &[File]) -> Result<Outcome<'a>> {
        let Self {
            adapter,
            chat,
            about,
        } = self;
        let mut last = None;
        if !strip(text).is_empty() {
            let result = adapter.make_named("send", (chat, text), about.clone());
            let result = Sent::of(call, result.await?).await?;
            if !result.is_success() {
                let text = format!("Matrix send failed: {}", shown(result.get("error")));
                return refused_clean(adapter, &text).await;
            }
            last = Some(result);
        }
        for Tuple {
            items: (path, is_voice),
        } in files
        {
            if !adapter.function::<bool>("os.path:exists", [path]).await? {
                return refused_clean(adapter, &format!("Media file not found: {path}")).await;
            }
            let ending = ending(path);
            let (method, _) = way(&ending, is_sound(&ending, is_true(is_voice)), false);
            let result = adapter.make_named(method, (chat, path), about.clone());
            let result = Sent::of(call, result.await?).await?;
            if !result.is_success() {
                let text = format!("Matrix media send failed: {}", shown(result.get("error")));
                return refused_clean(adapter, &text).await;
            }
            last = Some(result);
        }
        let Some(last) = last else {
            return Ok(refused(NOTHING_LEFT));
        };
        let success = adapter.other("gateway.outbound.senders:_success");
        let number = json!({"message_id": last.get("message_id")});
        Outcome::of(success.make_named("", ("matrix", chat), number).await?).await
    }
}
