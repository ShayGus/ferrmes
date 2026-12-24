//! The settings of the app, the start and the end of the bot, and what Hermes must know about `BlueBubbles`.

use hmac::{Hmac, KeyInit as _, Mac as _};
use serde_json::{Value, json};
use sha2::Sha256;

use super::HERE;
use crate::{
    apps::{
        kit::{Fields, constructor, extra_of, new, plug_in},
        text::text_of,
    },
    commands::step::{self, Step, except},
    pattern::Pattern,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Object, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.bluebubbles.adapter:check_bluebubbles_requirements",
        &[],
        || true
    ),
    plain!(
        "plugins.platforms.bluebubbles.adapter:_webhook_token_for",
        &[],
        |call, password: String| word_for(&password)
    ),
    plain!(
        "plugins.platforms.bluebubbles.adapter:_normalize_server_url",
        &[],
        |call, raw: Option<String>| server_at(&raw.unwrap_or_default())
    ),
    flow!("plugins.platforms.bluebubbles.adapter:_ok", |call| async {
        ok(&Live::name(call, "aiohttp.web:Response")).await
    }),
    flow!(
        "plugins.platforms.bluebubbles.adapter:_closed_ext",
        |call, mime: Value, overrides: Value, fallback: Value| async {
            let find = Live::name(call, "plugins.platforms.bluebubbles.adapter:ext_for_mime");
            let named = json!({
                "overrides": overrides, "use_defaults": false, "use_mimetypes": false, "fallback": fallback,
            });
            let ending: Value = find.call_named("", [mime], named).await?;
            Ok(if is_true(&ending) { ending } else { fallback })
        }
    ),
    constructor!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.__init__",
        step::new("gateway.config:Platform", ["bluebubbles"], json!({})),
        |me| fields(me)
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._compile_mention_patterns",
        |call, raw: Value| async {
            let make = Live::name(
                call,
                "plugins.platforms.bluebubbles.adapter:compile_mention_patterns",
            );
            let named = json!({
                "log_prefix": "bluebubbles",
                "defaults": make.other(&format!("{HERE}DEFAULT_MENTION_PATTERNS")),
                "logger_": make.other(&format!("{HERE}logger")),
            });
            make.part_of_named("", [raw], named).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    inner!(HEALTH, |call| async {
        ok(&Live::name(call, "aiohttp.web:Response")).await
    }),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._close_client",
        |call| async {
            let me = Live::argument(call, "self");
            close(&me, "client", "aclose").await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.disconnect",
        |call| async {
            let me = Live::argument(call, "self");
            me.call::<Value>("_unregister_webhook", ()).await?;
            me.call::<Value>("_close_client", ()).await?;
            close(&me, "_runner", "cleanup").await?;
            me.call::<Value>("_mark_disconnected", ()).await?;
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:_is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            let extra = extra_of(&config).await?;
            let has = |name: &str| extra.get(name).is_some_and(is_true);
            if has("server_url") && has("password") {
                return Ok(true);
            }
            for name in KEYS {
                let read = "hermes_cli.gateway:get_env_value";
                let value: Value = config.function(read, [name]).await?;
                if strip(&text_of(Some(&value))).is_empty() {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:register",
        |call| async {
            plug_in(
                &Live::argument(call, "ctx"),
                "plugins.platforms.bluebubbles",
                about(),
            )
            .await
        }
    ),
];

/// The names of the address and of the password of the server.
const KEYS: [&str; 2] = ["BLUEBUBBLES_SERVER_URL", "BLUEBUBBLES_PASSWORD"];
/// Answers a program that asks if the bot runs.
const HEALTH: &str =
    "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.connect.<locals>.<lambda>";
/// The most bytes in a call of the server.
const MOST_BYTES: u64 = 1_048_576;

/// The secret word in the address that the server calls. The password opens the whole server, so it is not in there.
fn word_for(password: &str) -> String {
    let Ok(mac) = Hmac::<Sha256>::new_from_slice(password.as_bytes()) else {
        unreachable!("HMAC takes a key of any length")
    };
    let word = mac.chain_update(b"bluebubbles-webhook").finalize();
    base16ct::lower::encode_string(&word.into_bytes())
}

fn server_at(text: &str) -> String {
    static WEB: Pattern = Pattern::new("^https?://", "i");
    let text = strip(text);
    let text = if text.is_empty() || WEB.is_in(text) {
        text.to_owned()
    } else {
        format!("http://{text}")
    };
    text.trim_end_matches('/').to_owned()
}

async fn ok<'a>(answer: &Live<'a>) -> Step<Live<'a>> {
    answer.part_of_named("", (), json!({"text": "ok"})).await
}

async fn close(me: &Live<'_>, field: &str, method: &str) -> Step<()> {
    if let Some(part) = me.child(field).await?
        && part.is_true().await?
    {
        part.call::<Value>(method, ()).await?;
        me.set(field, Value::Null).await?;
    }
    Ok(())
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let extra = extra_of(&me.given("config")).await?;
    let setting = async |key: &str, variable: &str, usual: &str| {
        let args = (&extra, key, variable, usual);
        me.function::<Value>(&format!("{HERE}_extra_or_secret"), args)
            .await
    };
    let secret = async |name: &str, usual: Value| {
        me.function::<Value>(&format!("{HERE}_get_scoped_secret"), (name, usual))
            .await
    };
    let mut all = Fields::default();
    let server = setting("server_url", "BLUEBUBBLES_SERVER_URL", "").await?;
    all.set("server_url", server_at(&text_of(Some(&server))));
    let password = match extra.get("password").filter(|value| is_true(value)) {
        Some(password) => password.clone(),
        None => secret("BLUEBUBBLES_PASSWORD", "".into()).await?,
    };
    // The server gets the same text with each request. Only a password of spaces is no password.
    let password = text_of(Some(&password));
    let password = Some(password).filter(|password| !strip(password).is_empty());
    let word = password.as_deref().map(word_for).unwrap_or_default();
    all.set("password", password.unwrap_or_default());
    all.set("_webhook_secret", word);
    let address = setting("webhook_url", "BLUEBUBBLES_WEBHOOK_URL", "").await?;
    let address: Value = me
        .function(
            &format!("{HERE}_advertised_callback"),
            [text_of(Some(&address))],
        )
        .await?;
    all.set("advertised_webhook_url", address);
    let host = setting("webhook_host", "BLUEBUBBLES_WEBHOOK_HOST", "127.0.0.1").await?;
    all.set("webhook_host", host);
    let port = setting("webhook_port", "BLUEBUBBLES_WEBHOOK_PORT", "8645").await?;
    let port: Value = me.function("builtins:int", [port]).await?;
    all.set("webhook_port", port);
    let usual = "/bluebubbles-webhook";
    let path = setting("webhook_path", "BLUEBUBBLES_WEBHOOK_PATH", usual).await?;
    let path = str_of(&path);
    let slash = if path.starts_with('/') { "" } else { "/" };
    all.set("webhook_path", format!("{slash}{path}"));
    let reads = extra.get("send_read_receipts").is_none_or(is_true);
    all.set("send_read_receipts", reads);
    let mut needs_call = extra.get("require_mention").cloned().unwrap_or_default();
    if needs_call.is_null() {
        needs_call = secret("BLUEBUBBLES_REQUIRE_MENTION", Value::Null).await?;
    }
    let word = strip(&str_of(&needs_call)).to_lowercase();
    let is_yes: Truth = me
        .function(
            "operator:contains",
            (Object::name(&format!("{HERE}TRUTHY_STRINGS")), word),
        )
        .await?;
    all.set("require_mention", is_yes.0);
    let words = match extra.get("mention_patterns") {
        Some(words) => words.clone(),
        None => secret("BLUEBUBBLES_MENTION_PATTERNS", Value::Null).await?,
    };
    let words = me.part_of("_compile_mention_patterns", [words]).await?;
    all.set("_mention_patterns", json!(words));
    all.all(["client", "_runner", "_private_api_enabled"], &Value::Null);
    all.set("_helper_connected", false);
    all.set("_guid_cache", new("collections:OrderedDict"));
    Ok(all)
}

/// Asks the server what it can do, and starts the web server that it calls.
async fn connect(me: &Live<'_>) -> Step<bool> {
    let field = async |name: &str| me.field::<Value>(name).await;
    let server = field("server_url").await?;
    if !is_true(&server) || !is_true(&field("password").await?) {
        tracing::error!(
            "[bluebubbles] BLUEBUBBLES_SERVER_URL and BLUEBUBBLES_PASSWORD are required"
        );
        return Ok(false);
    }
    let limits = me
        .other("gateway.platforms._http_client_limits:platform_httpx_limits")
        .part_of("", ())
        .await?;
    let client = me
        .other(&format!("{HERE}httpx.AsyncClient"))
        .part_of_named("", (), json!({"timeout": 30.0, "limits": limits}))
        .await?;
    me.set("client", client).await?;
    let server = str_of(&server);
    let work = async {
        me.call::<Value>("_api_get", ["/api/v1/ping"]).await?;
        let info: Value = me.call("_api_get", ["/api/v1/server/info"]).await?;
        let can = |name: &str| is_true(&info["data"][name]);
        let (private, helper) = (can("private_api"), can("helper_connected"));
        me.set("_private_api_enabled", private).await?;
        me.set("_helper_connected", helper).await?;
        let shown = |yes: bool| if yes { "True" } else { "False" };
        tracing::info!(
            "[bluebubbles] connected to {server} (private_api={}, helper={})",
            shown(private),
            shown(helper)
        );
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        let why = super::in_words(me, &error).await?;
        tracing::error!("[bluebubbles] cannot reach server at {server}: {why}");
        me.call::<Value>("_close_client", ()).await?;
        return Ok(false);
    }
    let app = me.other("aiohttp.web:Application");
    let app = app
        .part_of_named("", (), json!({"client_max_size": MOST_BYTES}))
        .await?;
    let health = me.callback(HEALTH, json!({}), &["_"]).await?;
    app.make("router.add_get", ("/health", health)).await?;
    let (host, port) = (field("webhook_host").await?, field("webhook_port").await?);
    let path = field("webhook_path").await?;
    let take = me.part("_handle_webhook").await?;
    app.make("router.add_post", (&path, take)).await?;
    // The secret word is in the address of each call, so the calls do not go into the log.
    let runner = me
        .other("gateway.platforms.shared_ingress:bind_listener")
        .make_named(
            "",
            (me, app, &host, &port, &path),
            json!({"access_log": null}),
        )
        .await?;
    let is_own = runner.is_some();
    me.set("_runner", runner).await?;
    me.call::<Value>("_mark_connected", ()).await?;
    if is_own {
        tracing::info!(
            "[bluebubbles] webhook listening on http://{}:{}{}",
            str_of(&host),
            str_of(&port),
            str_of(&path)
        );
    }
    // The server calls only an address that it knows.
    me.call::<Value>("_register_webhook", ()).await?;
    me.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

fn about() -> Value {
    let own = |name: &str| Object::name(&format!("{HERE}{name}"));
    let is_set = "gateway.platforms._shared:config_connected_extra";
    json!({
        "name": "bluebubbles",
        "label": "BlueBubbles (iMessage)",
        "adapter_factory": own("BlueBubblesAdapter"),
        "dashboard_description": "Use Hermes through iMessage via a BlueBubbles server.",
        "docs_url": "https://bluebubbles.app/",
        "dashboard_env_vars": Tuple {
            items: ["BLUEBUBBLES_SERVER_URL", "BLUEBUBBLES_PASSWORD", "BLUEBUBBLES_ALLOWED_USERS"],
        },
        "check_fn": own("check_bluebubbles_requirements"),
        "is_connected": own("_is_connected"),
        "config_connected_fn": step::new(is_set, ["server_url", "password"], json!({})),
        "required_env": KEYS,
        "install_hint":
            "BlueBubbles: aiohttp/httpx missing or BLUEBUBBLES_SERVER_URL/BLUEBUBBLES_PASSWORD not configured",
        "setup_fn": own("interactive_setup"),
        "cron_deliver_env_var": "BLUEBUBBLES_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        // The app cuts a long text into parts by itself.
        "max_message_length": 0,
        "pii_safe": true,
        "emoji": "💬",
        "allow_update_command": true,
        "platform_hint": "You are texting via iMessage (BlueBubbles). Replies arrive as plain text bubbles, so write \
             like a person texting: short and conversational, answer first, no preamble or recap. Markdown does not \
             render and is stripped, so skip headers, tables, code fences and backticks; for a few items use short \
             lines or a sentence rather than nested bullets. Put a command or code snippet on its own line as plain \
             text so it can be copied. Write links as bare URLs (iMessage auto-links them). You can send files \
             natively: write MEDIA:/absolute/path/to/file in your response. Images (.jpg, .png, .heic) appear as \
             photos and other files arrive as attachments.",
        "display_tier": "low",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The word comes from the function of Hermes with the same password.
    #[test]
    fn the_word_in_the_address_is_not_the_password() {
        let word = "79a04e5d048342b23616dc0b8cfeee0713c0760faca0333e364a57f410b6c486";
        assert_eq!(word_for("Grüße"), word);
    }

    #[test]
    fn the_address_of_the_server_is_complete() {
        for (given, wanted) in [
            ("", ""),
            (" mac.local:1234/ ", "http://mac.local:1234"),
            ("HTTPS://mac.local//", "HTTPS://mac.local"),
        ] {
            assert_eq!(server_at(given), wanted);
        }
    }
}
