//! A client asks for the detector of the wake word, or asks for its state.

use serde_json::{Value, json};

use super::{
    Server, WAKE_LOCK, dictionary_with, imported,
    wake::{engine, frame_fields, owner},
};
use crate::{
    commands::{
        server::Request,
        step::{Step, except, is_a},
    },
    python::{str_of, strip},
    rules::{HermesError, live::Live, values::is_true},
};

/// The functions of the engine. Each one must be there before anything changes.
const NEEDED: [&str; 7] = [
    "detector_frame_info",
    "load_wake_word_config",
    "owns_listener",
    "start_listening",
    "unheard_phrases",
    "wake_phrase",
    "wake_surface_enabled",
];

/// The request of a client that wants the detector, with the settings for it.
struct Wish<'a, 'b> {
    server: &'b Server<'a>,
    request: &'b Request<'a>,
    client: Option<Live<'a>>,
    surface: String,
    /// Whether the client or this computer records the sound.
    mode: Value,
    /// What the engine needs, and whether it is there.
    needs: Live<'a>,
}

impl Wish<'_, '_> {
    fn refused(&self, reason: &str, more: Value) -> Value {
        let mut answer = json!({"started": false, "reason": reason});
        if let (Some(answer), Value::Object(more)) = (answer.as_object_mut(), more) {
            answer.extend(more);
        }
        self.request.ok(answer)
    }

    async fn need(&self, name: &str) -> Step<Value> {
        self.needs.call("__getitem__", [name]).await
    }

    /// The client that has the detector now, and its kind. A client that is gone loses it.
    async fn other_owner(&self) -> Step<Option<Value>> {
        let (Some(other), surface) = owner(self.server).await? else {
            return Ok(None);
        };
        let is_gone = self
            .server
            .name("_transport_is_dead")
            .says("", [&other])
            .await?
            || !engine(self.server, "owns_listener")
                .await?
                .says("", [&other])
                .await?;
        if is_gone {
            let release = self.server.name("_release_wake_for_transport");
            release.call::<Value>("", [other]).await?;
            return Ok(None);
        }
        let is_own = match &self.client {
            Some(client) => other.same(client).await?,
            None => false,
        };
        Ok(Some(surface).filter(|_| !is_own))
    }

    /// Starts the engine. An answer means that it refused.
    async fn listen(&self, settings: &Value) -> Step<Result<(), Value>> {
        let any = &self.server.0;
        let chat = self.request.get("session_id");
        let chat = if is_true(chat) {
            str_of(chat)
        } else {
            String::new()
        };
        let phrase: Value = engine(self.server, "wake_phrase")
            .await?
            .call("", [settings])
            .await?;
        let settings_now = any.other("builtins:dict").part_of("", [settings]).await?;
        let is_new = settings_now
            .says("get", ("start_new_session", true))
            .await?;
        let args = (&self.client, chat, phrase, is_new);
        let heard = self
            .server
            .name("_wake_detect_handler")
            .part_of("", args)
            .await?;
        let named = json!({
            "owner": self.client, "config": settings, "external_audio": self.mode == "client",
        });
        let start = engine(self.server, "start_listening").await?;
        let error = match except(start.call_named::<Value>("", [heard], named).await)? {
            Ok(_) => return Ok(Ok(())),
            Err(error) => error,
        };
        if is_a(any, &error, &["speech.wake_word.listener:WakeWordInUse"]).await? {
            let surface = owner(self.server).await?;
            let surface = surface
                .1
                .as_str()
                .filter(|_| surface.0.is_some())
                .unwrap_or_default();
            let surface = Some(surface).filter(|surface| !surface.is_empty());
            return Ok(Err(self.refused("owned", json!({"owner_surface": surface}))));
        }
        if is_a(any, &error, &["speech.wake_word.phrases:NoHearablePhrase"]).await? {
            return Ok(Err(self.refused(
                "unheard",
                json!({"unheard": unheard(any, &error).await?}),
            )));
        }
        let line = "wake.start(%s): failed to start listener: %s";
        self.server
            .log("warning", (line, &self.surface, error.text()))
            .await?;
        Ok(Err(self.request.no(5026, error.text())))
    }
}

/// The phrases that the engine cannot hear, as a client gets them.
async fn unheard(any: &Live<'_>, error: &HermesError) -> Step<Value> {
    let wire = json!({"$new": "operator:methodcaller", "args": ["wire"], "named": {}});
    let all = any
        .other("operator:attrgetter")
        .part_of("", ["unheard"])
        .await?;
    let all = all.part_of("", [error]).await?;
    let all = any.other("builtins:map").part_of("", (wire, all)).await?;
    any.function("builtins:list", [all]).await
}

pub(super) async fn start(
    server: &Server<'_>,
    request: &Request<'_>,
    params: &Live<'_>,
) -> Step<Value> {
    let surface = request.get("surface");
    let surface = if is_true(surface) {
        str_of(surface)
    } else {
        "auto".to_owned()
    };
    let surface = strip(&surface).to_lowercase();
    let client = server.name("_caller_transport").make("", ()).await?;
    let look = async {
        for name in NEEDED {
            engine(server, name).await?;
        }
        imported(&server.0, "speech.wake_word.phrases:NoHearablePhrase").await
    };
    if let Err(error) = except(look.await)? {
        return Ok(request.no(5026, format!("wake module unavailable: {}", error.text())));
    }
    let settings = engine(server, "load_wake_word_config")
        .await?
        .part_of("", ())
        .await?;
    let probe = server
        .name("_wake_probe")
        .part_of("", (&settings, params, &surface))
        .await?;
    let needs = probe.part_of("__getitem__", [1]).await?;
    let wish = Wish {
        server,
        request,
        client,
        surface,
        mode: probe.value(0).await?,
        needs,
    };
    // First what the engine needs: a wish that cannot work must not switch the setting on.
    if !is_true(&wish.need("available").await?) {
        let hint: Value = wish.needs.call("get", ["hint"]).await?;
        let line = "wake.start(%s): not available — %s";
        server.log("warning", (line, &wish.surface, &hint)).await?;
        let hint = if is_true(&hint) { hint } else { "".into() };
        return Ok(wish.refused("unavailable", json!({"hint": hint, "capture": wish.mode})));
    }
    let is_on = settings.says("get", ["enabled"]).await?;
    let switches = request.is_set("persist") && !is_on;
    let mut saved = None;
    let mut settings_now = json!(settings);
    if switches {
        saved = server.name("_saved_wake_enabled").make("", ()).await?;
        let token: Value = server.name("_saved_wake_token").call("", [&saved]).await?;
        let wanted = request.get("persist_if");
        if !wanted.is_null() && *wanted != token {
            return Ok(wish.refused("disabled_elsewhere", json!({})));
        }
        settings_now = dictionary_with(&settings, &json!({"enabled": true}));
    }
    let is_allowed = engine(server, "wake_surface_enabled").await?;
    if !is_allowed.says("", (&wish.surface, &settings_now)).await? {
        // The client can switch the detector on, but a choice for some clients only stays.
        let reason = if is_on || switches {
            "disabled_for_surface"
        } else {
            "disabled"
        };
        let enabled: Value = if switches {
            true.into()
        } else {
            settings.call("get", ["enabled"]).await?
        };
        let chosen: Value = settings.call("get", ["surface"]).await?;
        let line = "wake.start(%s): %s (enabled=%s, surface=%s)";
        server
            .log("info", (line, &wish.surface, reason, enabled, chosen))
            .await?;
        return Ok(wish.refused(reason, json!({})));
    }
    if let Some(surface) = wish.other_owner().await? {
        return Ok(wish.refused("owned", json!({"owner_surface": surface})));
    }
    if let Err(answer) = wish.listen(&settings_now).await? {
        return Ok(answer);
    }
    armed(&wish, switches.then_some(saved.as_ref())).await
}

/// The engine listens now. `saved` is the setting that was in the file before, when the client wants to change it.
async fn armed(wish: &Wish<'_, '_>, saved: Option<Option<&Live<'_>>>) -> Step<Value> {
    let server = wish.server;
    let new = json!({"_wake_owner_transport": wish.client, "_wake_owner_surface": wish.surface});
    server.name(WAKE_LOCK).hold("", server.set(new)).await?;
    let settled = match saved {
        Some(saved) => {
            let settle = server.name("_settle_enabling_gesture");
            settle.call("", (&wish.client, saved)).await?
        }
        None => json!({"enabled_persisted": false}),
    };
    let Value::Object(settled) = settled else {
        // Another client switched the detector off in the meantime.
        return Ok(wish.refused("disabled_elsewhere", json!({})));
    };
    let frame = engine(server, "detector_frame_info")
        .await?
        .part_of("", ())
        .await?;
    let (phrase, provider) = (wish.need("phrase").await?, wish.need("provider").await?);
    let size: Value = frame.call("get", ["frame_length"]).await?;
    let line = "wake.start(%s): listening for %r (%s) capture=%s frame=%s";
    server
        .log(
            "info",
            (line, &wish.surface, &phrase, &provider, &wish.mode, size),
        )
        .await?;
    let mut answer = json!({
        "started": true, "phrase": phrase, "provider": provider, "owner_surface": wish.surface, "capture": wish.mode,
    });
    if let Some(answer) = answer.as_object_mut() {
        answer.extend(settled);
        let silent = engine(server, "unheard_phrases").await?;
        answer.insert("unheard".into(), silent.call("", ()).await?);
        answer.extend(frame_fields(&frame).await?);
    }
    Ok(wish.request.ok(answer))
}

/// The state of the detector for a client. The settings say whether it should be on.
pub(super) async fn status(
    server: &Server<'_>,
    request: &Request<'_>,
    params: &Live<'_>,
) -> Step<Value> {
    let ask =
        async |name: &str, args: Value| engine(server, name).await?.call::<Value>("", args).await;
    let settings = engine(server, "load_wake_word_config")
        .await?
        .part_of("", ())
        .await?;
    let surface = request.text("surface").to_lowercase();
    let probe = server
        .name("_wake_probe")
        .part_of("", (&settings, params, surface))
        .await?;
    let (mode, needs): (Value, Live<'_>) = (
        probe.value(0).await?,
        probe.part_of("__getitem__", [1]).await?,
    );
    let (owner, owner_surface) = owner(server).await?;
    let client = server.name("_caller_transport").make("", ()).await?;
    let owned = ask("owns_listener", json!([client])).await?;
    let is_owned = is_true(&owned);
    let and = async |name: &str, first: &Value| {
        if is_true(first) {
            ask(name, json!([])).await
        } else {
            Ok(first.clone())
        }
    };
    let listening = and("is_listening", &owned).await?;
    let silent = and("audio_is_silent", &listening).await?;
    let device = engine(server, "get_input_device_status")
        .await?
        .part_of("", [&settings])
        .await?;
    let mut hint: Value = needs.call("get", ("hint", "")).await?;
    let problem: Value = device.call("get", ["error"]).await?;
    if is_true(&problem) && !is_true(&hint) {
        let problem = str_of(&problem);
        hint = format!("Wake-word input device could not be resolved: {problem}").into();
    }
    if is_true(&silent) && !is_true(&hint) {
        hint = ask("silent_audio_hint", json!([device])).await?;
    }
    let failing = if is_true(&listening) {
        ask("engine_error", json!([])).await?
    } else {
        "".into()
    };
    if is_true(&failing) && !is_true(&hint) {
        let failing = str_of(&failing);
        let text = "The wake engine fails on every frame, so the phrase cannot be detected";
        hint = format!("{text}: {failing}").into();
    }
    let frame = engine(server, "detector_frame_info")
        .await?
        .part_of("", ())
        .await?;
    let is_client = frame.says("get", ["external_audio"]).await?;
    let get = async |of: &Live<'_>, name: &str| of.call::<Value>("get", [name]).await;
    let or_auto = |value: Value| {
        if is_true(&value) {
            str_of(&value)
        } else {
            "auto".to_owned()
        }
    };
    // The detector itself knows best. The settings can say "auto".
    let capture = if is_owned && (is_client || is_true(&listening)) {
        if is_client { "client" } else { "local" }.into()
    } else if is_true(&mode) {
        mode
    } else {
        let needed = get(&needs, "capture").await?;
        if is_true(&needed) {
            needed
        } else {
            or_auto(get(&settings, "capture").await?).into()
        }
    };
    let names =
        ["phrase", "provider", "available"].map(|name| needs.call::<Value>("__getitem__", [name]));
    let [phrase, provider, available] = names;
    let mut answer = json!({
        "listening": listening, "owned_by_caller": owned,
        "owner_surface": owner.map(|_| owner_surface),
        "phrase": phrase.await?, "provider": provider.await?,
        "configured_surface": or_auto(get(&settings, "surface").await?),
        "input_device": device, "available": available.await?, "hint": hint,
        "enabled": is_true(&get(&settings, "enabled").await?), "audio_silent": silent,
        "engine_error": failing, "capture": capture,
        "local_input_available": is_true(&get(&needs, "local_input_available").await?),
        "unheard": if is_owned { ask("unheard_phrases", json!([])).await? } else { json!([]) },
    });
    if let Some(answer) = answer.as_object_mut() {
        answer.extend(frame_fields(&frame).await?);
    }
    Ok(answer)
}
