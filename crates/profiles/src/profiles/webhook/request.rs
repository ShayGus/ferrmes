//! The request with an event, from its arrival to the start of the work.
//!
//! The order of the steps protects the gateway: first the route and the size, then the signature, and only then the
//! content. A sender without the right signature learns nothing, not even which routes there are.

use percent_encoding::percent_decode_str;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    identity::{Delivery, old_delivery_id},
    mcp,
    routes::{NO_CHECK, allows_profile, pin_problem},
    signature::{Family, Lock, authenticate, is_usable_secret},
    template::Event,
};
use crate::{
    profiles::{
        api::events::without_halves,
        headers::Headers,
        http::{Halt, Made, Reply, ask, finish, or_python, served_profiles, tell},
    },
    python::{NoValue, equal, is_true, parse, repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, HermesPath, Object, Plain, PlainRef, Record, Tuple},
    },
};

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._handle_webhook",
        &[
            HEADERS,
            PLACE,
            LENGTH,
            ".self._max_body_bytes",
            ".self._global_secret",
        ],
        |call| {
            Box::pin(async move {
                let answer = handle(&call).await;
                finish(answer)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook_batch:handle_batch_control",
        &[
            HEADERS,
            PLACE,
            LENGTH,
            ".adapter._max_body_bytes",
            ".adapter._global_secret",
        ],
        |call| {
            Box::pin(async move {
                let answer = control_batch(&call).await;
                finish(answer)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._resolve_request_profile",
        &[PLACE, SERVES_MANY, REJECTED],
        |call| Box::pin(async move { request_profile(&call).await }),
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._dispatch_agent_run",
        &[".request.method"],
        |call| {
            Box::pin(async move {
                let answer = start_agent(&call).await;
                finish(answer)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._handle_deliver_only",
        &[],
        |call| {
            Box::pin(async move {
                let answer = deliver_only(&call).await;
                finish(answer)
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook:WebhookAdapter._handle_health",
        &[],
        |_| Some(Reply::new(200, json!({"status": "ok", "platform": "webhook"})).into()),
    ),
];

const HEADERS: &str = ".request.headers";
const PLACE: &str = ".request.match_info";
const LENGTH: &str = ".request.content_length";
const SERVES_MANY: &str = "gateway_runner.config.multiplex_profiles";
const REJECTED: &str = ":_PROFILE_REJECTED";

/// The names in the address of the request: `/p/<profile>/webhooks/<route>`.
#[derive(Deserialize)]
struct Place {
    #[serde(default)]
    route_name: String,
    #[serde(default)]
    profile: Option<String>,
}

type Settings = Map<String, Value>;

/// A request that may send events to this route.
struct Accepted {
    route: String,
    settings: Settings,
    profile: Option<String>,
    body: Vec<u8>,
    /// The kind of the signature. A route for tests has no signature.
    family: Option<Family>,
}

/// Finds the route and checks the signature. The sender of a refused request gets an answer at once.
/// `gateway.platforms.webhook:WebhookAdapter._resolve_route` of Hermes.
/// `gateway.platforms.webhook:WebhookAdapter._read_authenticated_body` of Hermes.
async fn accept(call: &Call, adapter: &str) -> Result<Accepted, Halt> {
    tell::<Value>(call, adapter, "_reload_dynamic_routes", json!([])).await?;
    let Place { route_name, .. } = or_python(call.need(PLACE))?;
    let unknown = || Reply::error(404, format!("Unknown route: {route_name}"));
    let request = json!([Object::argument("request")]);
    // The object of Python for a profile that this gateway does not serve is no text.
    let profile: Option<String> = tell(call, adapter, "_resolve_request_profile", request)
        .await
        .map_err(|_| Reply::error(404, "Unknown or unconfigured profile"))?;
    let routes = format!("{adapter}._routes");
    let Plain(settings) = tell(call, &routes, "get", json!([route_name])).await?;
    let settings = match settings {
        Value::Object(settings) if !settings.is_empty() => settings,
        _ => return Err(unknown().into()),
    };
    if !allows_profile(&settings, profile.as_deref()) {
        tracing::warn!(
            "[webhook] Route {route_name} is not authorized for profile {}",
            repr(&profile.as_deref().unwrap_or("default").into())
        );
        return Err(unknown().into());
    }
    if settings.get("enabled") == Some(&Value::Bool(false)) {
        return Err(Reply::error(403, format!("Route disabled: {route_name}")).into());
    }
    let body = body(call, adapter).await?;
    let shared = format!(".{adapter}._global_secret");
    let Plain(shared) = or_python(call.need(&shared))?;
    let secret = settings.get("secret").unwrap_or(&shared);
    let Some(secret) = secret.as_str().filter(|_| is_usable_secret(secret)) else {
        tracing::error!(
            "[webhook] Route {route_name} HMAC secret is missing, blank, or not a string; refusing request"
        );
        return Err(Reply::error(403, "Webhook route is missing an HMAC secret").into());
    };
    if let Some(problem) = pin_problem(&route_name, &settings) {
        tracing::error!("{problem} Refusing request.");
        return Err(Reply::error(403, "Webhook route has an invalid signature pin").into());
    }
    let family = if secret == NO_CHECK {
        None
    } else {
        let lock = Lock {
            route: &route_name,
            secret,
            pin: settings.get("signature").and_then(Value::as_str),
        };
        let headers = or_python(call.need(HEADERS))?;
        let family = authenticate(call, adapter, &headers, &body, &lock).await?;
        if family.is_none() {
            tracing::warn!("[webhook] Invalid signature for route {route_name}");
            return Err(unknown().into());
        }
        family
    };
    Ok(Accepted {
        route: route_name,
        settings,
        profile,
        body,
        family,
    })
}

/// Reads the body, up to the most bytes that the gateway takes.
async fn body(call: &Call, adapter: &str) -> Result<Vec<u8>, Halt> {
    let too_large = || Reply::error(413, "Payload too large");
    let most: usize = or_python(call.need(&format!(".{adapter}._max_body_bytes")))?;
    let length: Option<usize> = or_python(call.need(LENGTH))?;
    if length.is_some_and(|length| length > most) {
        return Err(too_large().into());
    }
    match tell(call, "request", "read", json!([])).await {
        Ok(Bytes(body)) if body.len() <= most => Ok(body),
        Ok(_) => Err(too_large().into()),
        // The length in the headers can be wrong, or missing.
        Err(error) if error.class_name() == "HTTPRequestEntityTooLarge" => Err(too_large().into()),
        Err(error) => {
            tracing::error!("[webhook] Failed to read body: {}", error.text());
            Err(Reply::error(400, "Bad request").into())
        }
    }
}

/// The profile in the address. The answer is nothing for the first profile, and an object of Python for a profile
/// that this gateway does not serve.
async fn request_profile(call: &Call) -> Option<Answer> {
    let Place { profile, .. } = call.need(PLACE)?;
    let profile = strip(profile.as_deref().unwrap_or_default());
    if profile.is_empty() {
        return Some(Value::Null.into());
    }
    let rejected: Object = call.need(REJECTED)?;
    if !call
        .need::<Value>(SERVES_MANY)
        .is_some_and(|many| is_true(&many))
    {
        // With one profile, only its own name is right. Another one must not get the routes of this profile.
        let is_own = ask(
            call,
            "hermes_cli.profiles:profile_matches_home",
            json!([profile]),
        );
        return if is_own.await.unwrap_or_default() {
            Some(Value::Null.into())
        } else {
            Answer::of(&rejected)
        };
    }
    let served = served_profiles(call).await.unwrap_or_default();
    let is_served = served.iter().any(|name| name == profile);
    if is_served {
        Some(profile.into())
    } else {
        Answer::of(&rejected)
    }
}

/// The content of a request: JSON, or the fields of a form.
/// `gateway.platforms.webhook:WebhookAdapter._parse_body` of Hermes.
fn content(body: &[u8]) -> Result<Value, Halt> {
    // Python guesses the encoding of other bytes.
    let text = str::from_utf8(body).map_err(|_| Halt::ForPython)?;
    match parse(text) {
        Ok(value) => Ok(value),
        // A service that cuts a text at a number of letters can leave half of a picture letter.
        Err(NoValue::OnlyPython) => parse(&without_halves(text)).map_err(|_| Halt::ForPython),
        Err(NoValue::Broken) => Ok(form(text).into()),
    }
}

/// The fields of a form. A field without a value is left out.
fn form(text: &str) -> Settings {
    let read = |part: &str| {
        let part = part.replace('+', " ");
        percent_decode_str(&part).decode_utf8_lossy().into_owned()
    };
    text.split('&')
        .filter_map(|field| field.split_once('='))
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (read(name), read(value).into()))
        .collect()
}

/// `POST /webhooks/<route>`: an event arrives.
async fn handle(call: &Call) -> Result<Object, Halt> {
    let mut arrival = Arrival::read(call, accept(call, "self").await?).await?;
    arrival.check_time(call).await?;
    arrival.check_subscription(call).await?;
    arrival.check_filters(call).await?;
    let adapter = Live::argument(call, "self");
    let profile = arrival.from.profile.clone();
    let work = async { Ok(arrival.prepare(call).await) };
    let prepared = adapter.within("_profile_scope", [profile], work).await?;
    let (prompt, home) = prepared?;
    arrival.start(call, &prompt, home).await
}

/// An event of a service that this gateway knows.
struct Arrival {
    from: Accepted,
    payload: Value,
    /// The kind of the event, such as `push`. Some services give a number.
    named: Value,
    /// Its text.
    kind: String,
    /// The name of the delivery, and the one that an earlier version of Hermes gave to it.
    id: String,
    old_id: Option<String>,
}

impl Arrival {
    /// Python takes the request if there is something in it that Rust cannot hold.
    async fn read(call: &Call, from: Accepted) -> Result<Self, Halt> {
        let headers: Headers = or_python(call.need(HEADERS))?;
        let template = from.settings.get("prompt");
        if template.is_some_and(|template| is_true(template) && !template.is_string()) {
            return Err(Halt::ForPython);
        }
        let payload = content(&from.body)?;
        let named = event_kind(&headers, &payload)?;
        let kind = str_of(&named);
        let old_id = old_delivery_id(from.family, &headers)?;
        let family = from.family.map(Family::name);
        let there = Object::argument("request.headers");
        let args = json!([family, there, Bytes(from.body.clone())]);
        let id = ask(call, "gateway.platforms.webhook:_delivery_id", args).await?;
        Ok(Self {
            from,
            payload,
            named,
            kind,
            id,
            old_id,
        })
    }

    fn is_set(&self, name: &str) -> bool {
        self.from.settings.get(name).is_some_and(is_true)
    }

    fn settings(&self) -> Plain {
        Plain(self.from.settings.clone().into())
    }

    fn ignored(&self, reason: &str) -> Halt {
        let body = json!({"status": "ignored", "reason": reason, "route": self.from.route});
        Reply::new(200, body).into()
    }

    /// Refuses the event if its profile is paused, or if the route gets too many events.
    async fn check_time(&self, call: &Call) -> Result<(), Halt> {
        let Accepted { route, profile, .. } = &self.from;
        // This is before the name of the delivery is kept, so that the service can send it again.
        let source = Made::by(
            "functools:partial",
            (
                Object::argument("self._admission_source"),
                route,
                profile,
                &self.id,
            ),
            json!({}),
        );
        let args = json!([
            Object::argument("self.gateway_runner"),
            profile,
            self.settings(),
            source
        ]);
        let check = "gateway.platforms.webhook_ingress:parked_profile_refusal";
        if let Some(refusal) = ask::<Option<Object>>(call, check, args).await? {
            return Err(refusal.into());
        }
        let now: f64 = ask(call, "time:time", json!([])).await?;
        if !tell(call, "self", "_record_rate_limit_hit", json!([route, now])).await? {
            return Err(Reply::error(429, "Rate limit exceeded").into());
        }
        Ok(())
    }

    /// Answers a message of an MCP server about its subscription. An event of the server has its own name.
    async fn check_subscription(&mut self, call: &Call) -> Result<(), Halt> {
        let Accepted {
            route,
            settings,
            profile,
            ..
        } = &self.from;
        if mcp::subscription(settings).is_none() {
            return Ok(());
        }
        let (adapter, payload) = (Object::argument("self"), PlainRef(&self.payload));
        let args = json!([adapter, route, self.settings(), payload, profile]);
        let control = "gateway.platforms.webhook:handle_mcp_event_control";
        if let Some(answer) = ask::<Option<Object>>(call, control, args).await? {
            return Err(answer.into());
        }
        if let Some(id) = mcp::delivery_id(settings, &self.payload) {
            (self.id, self.old_id) = (id, None);
        }
        Ok(())
    }

    /// Stops an event that the route does not want.
    async fn check_filters(&self, call: &Call) -> Result<(), Halt> {
        let (route, kind) = (&self.from.route, &self.kind);
        if !takes_kind(&self.from.settings, &self.named) {
            tracing::debug!("[webhook] Ignoring event {kind} for route {route}");
            let body = json!({"status": "ignored", "event": self.named});
            return Err(Reply::new(200, body).into());
        }
        let headers = Object::argument("request.headers");
        let args = json!([self.settings(), PlainRef(&self.payload), kind, headers]);
        if !tell(call, "self._route_processor", "route_filters_match", args).await? {
            tracing::info!("[webhook] filtered event={kind} route={route}");
            return Err(self.ignored("filter"));
        }
        Ok(())
    }

    /// The work with the files of the profile: its scripts and its skills. The result is the text for the agent and
    /// the home of the profile.
    async fn prepare(&mut self, call: &Call) -> Result<(String, HermesPath), Halt> {
        let Accepted {
            route, settings, ..
        } = &self.from;
        if let Some(script) = settings.get("script").filter(|script| is_true(script)) {
            // It has its own thread, because it can take minutes. The thread gets the profile too.
            let run = Object::argument("self._route_processor.run_route_script");
            let args = json!([run, PlainRef(script), PlainRef(&self.payload)]);
            let Tuple {
                items: (is_kept, changed),
            } = ask::<Tuple<(bool, Option<Plain>)>>(call, "asyncio:to_thread", args).await?;
            if !is_kept {
                tracing::info!("[webhook] script ignored event={} route={route}", self.kind);
                return Err(self.ignored("script"));
            }
            if let Some(Plain(changed)) = changed.filter(|Plain(changed)| is_true(changed)) {
                self.payload = changed;
            }
        }
        let event = Event {
            payload: &self.payload,
            kind: &self.kind,
            route,
        };
        let template = settings.get("prompt").and_then(Value::as_str);
        let template = template.unwrap_or_default();
        let mut prompt = mcp::prompt(settings, &event)
            .filter(|prompt| !prompt.is_empty())
            .unwrap_or_else(|| event.render(template));
        if let Some(skills) = settings.get("skills").filter(|skills| is_true(skills))
            && !self.is_set("cron_job")
        {
            prompt = tell(call, "self", "_apply_skills", json!([prompt, skills])).await?;
        }
        let home = ask(call, "gateway.platforms.webhook:get_hermes_home", json!([])).await?;
        Ok((prompt, home))
    }

    /// Gives the event to a timed job, to a chat or to the agent.
    async fn start(&self, call: &Call, prompt: &str, home: HermesPath) -> Result<Object, Halt> {
        let Self {
            from:
                Accepted {
                    route,
                    settings,
                    profile,
                    ..
                },
            kind,
            id,
            ..
        } = self;
        let adapter = Object::argument("self");
        let payload = PlainRef(&self.payload);
        let now: f64 = ask(call, "time:time", json!([])).await?;
        let coalesce = settings.get("coalesce").filter(|block| block.is_object());
        // These events act before the gateway saves them, or without that. So a list of the deliveries is their only
        // protection against an event that comes two times.
        let is_unsaved =
            self.is_set("deliver_only") || self.is_set("cron_job") || coalesce.is_some();
        if is_unsaved {
            let delivery = Record {
                class: "gateway.platforms.webhook:_WebhookDeliveryIdentity".to_owned(),
                fields: Delivery::new(profile.as_deref(), route, id),
            };
            let args = json!([delivery, home, now]);
            let refusal: Option<Object> =
                tell(call, "self", "_claim_non_durable_delivery", args).await?;
            if let Some(refusal) = refusal {
                return Err(refusal.into());
            }
        }
        if self.is_set("cron_job") {
            let settings_there = self.settings();
            return Ok(if settings.get("batch").is_some_and(Value::is_object) {
                let args = json!([adapter, settings_there, route, kind, id, profile, prompt]);
                ask(call, "gateway.platforms.webhook:queue_cron_event", args).await?
            } else {
                let args = json!([prompt, settings_there, route, kind, id, profile]);
                tell(call, "self", "_handle_cron_trigger", args).await?
            });
        }
        if self.is_set("deliver_only") {
            let args = json!([prompt, payload, self.settings(), route, kind, id, profile]);
            return Ok(tell(call, "self", "_handle_deliver_only", args).await?);
        }
        if let Some(coalesce) = coalesce {
            let event = json!({
                "route_name": route, "coalesce": PlainRef(coalesce), "payload": payload, "event_type": kind,
                "prompt": prompt, "delivery_id": id, "now": now, "route_config": self.settings(),
                "profile": profile,
            });
            let coalescer = Object::argument("self._coalescer");
            if call.python(&coalescer, "enqueue", json!([]), event).await? {
                let body = json!({"status": "coalesced", "route": route, "event": kind, "delivery_id": id});
                return Err(Reply::new(202, body).into());
            }
        }
        let request = Object::argument("request");
        let args = json!([
            request,
            self.settings(),
            route,
            profile,
            payload,
            prompt,
            kind,
            id,
            now
        ]);
        let named = json!({"pre_upgrade_id": self.old_id});
        let answer: Object = call
            .python(&adapter, "_dispatch_agent_run", args, named)
            .await?;
        if is_unsaved
            && ask::<u16>(call, "builtins:getattr", json!([answer, "status"])).await? == 503
        {
            release(call, "self", profile.as_deref(), route, id).await?;
        }
        Ok(answer)
    }
}

/// Forgets a delivery, so that the service can send it again.
async fn release(
    call: &Call,
    adapter: &str,
    profile: Option<&str>,
    route: &str,
    id: &str,
) -> Result<(), HermesError> {
    let args = json!([profile, route, Tuple { items: [id] }]);
    tell::<Value>(call, adapter, "_release_deliveries", args)
        .await
        .map(drop)
}

fn event_kind(headers: &Headers, payload: &Value) -> Result<Value, Halt> {
    if let Some(kind) = ["X-GitHub-Event", "X-GitLab-Event"]
        .iter()
        .find_map(|name| headers.filled(name))
    {
        return or_python(kind.text()).map(Value::from);
    }
    let payload = or_python(payload.as_object())?;
    let kind = ["event_type", "type"]
        .iter()
        .find_map(|name| payload.get(*name).filter(|kind| is_true(kind)));
    Ok(kind.cloned().unwrap_or_else(|| "unknown".into()))
}

/// Whether the route takes this kind of event. Without a list it takes each kind.
fn takes_kind(settings: &Settings, kind: &Value) -> bool {
    let name = kind.as_str();
    match settings.get("events").filter(|events| is_true(events)) {
        None => true,
        Some(Value::String(events)) => name.is_some_and(|name| events.contains(name)),
        Some(Value::Array(events)) => events.iter().any(|event| equal(event, kind)),
        Some(Value::Object(events)) => name.is_some_and(|name| events.contains_key(name)),
        Some(_) => false,
    }
}

/// Gives the event to the agent. The service gets its answer only after the gateway saved the event.
async fn start_agent(call: &Call) -> Result<Reply, Halt> {
    let get = |name: &str| or_python(call.get::<String>(name));
    let (route, kind, id) = (get("route_name")?, get("event_type")?, get("delivery_id")?);
    let prompt = get("prompt")?;
    let method: String = or_python(call.need(".request.method"))?;
    tracing::info!(
        "[webhook] {method} event={kind} route={route} prompt_len={} delivery={id}",
        prompt.chars().count()
    );
    let [payload, now, settings, profile] =
        ["payload", "now", "route_config", "profile"].map(Object::argument);
    let named = json!({
        "route_config": settings, "route_name": route, "profile": profile, "event_type": kind,
        "pre_upgrade_id": Object::argument("pre_upgrade_id"),
    });
    let args = json!([payload, prompt, id, now]);
    let adapter = Object::argument("self");
    let outcome: Option<String> = call
        .python(&adapter, "_admit_agent_run", args, named)
        .await?;
    Ok(match outcome.as_deref() {
        None => Reply::error(503, "Admission unavailable; retry this delivery"),
        Some("duplicate") => Reply::new(200, json!({"status": "duplicate", "delivery_id": id})),
        Some(_) => {
            let body =
                json!({"status": "accepted", "route": route, "event": kind, "delivery_id": id});
            Reply::new(202, body)
        }
    })
}

/// Sends the text of the event to a chat, without the agent.
async fn deliver_only(call: &Call) -> Result<Reply, Halt> {
    #[derive(Deserialize)]
    struct Sent {
        success: bool,
        error: Option<Value>,
    }
    let get = |name: &str| or_python(call.get::<String>(name));
    let (route, kind, id) = (get("route_name")?, get("event_type")?, get("delivery_id")?);
    let prompt = get("prompt")?;
    let profile: Option<String> = call.get("profile").ok_or(Halt::ForPython)?;
    let Some(Plain(Value::Object(settings))) = call.get("route_config") else {
        return Err(Halt::ForPython);
    };
    let target = settings.get("deliver").cloned().unwrap_or("log".into());
    let extra = settings.get("deliver_extra").cloned();
    let payload = Object::argument("payload");
    let extra = Plain(extra.unwrap_or_else(|| json!({})));
    let extra: Value = tell(
        call,
        "self",
        "_render_delivery_extra",
        json!([extra, payload]),
    )
    .await?;
    let delivery = json!({
        "deliver": target, "payload": payload, "profile": profile, "deliver_extra": extra, "route": route,
        "mirror": settings.get("mirror_to_session") == Some(&Value::Bool(true)),
    });
    let target_name = str_of(&target);
    tracing::info!(
        "[webhook] direct-deliver event={kind} route={route} target={target_name} msg_len={} delivery={id}",
        prompt.chars().count()
    );
    let mask = Live::name(call, "gateway.platforms.webhook:mask_session_context");
    let work = tell(call, "self", "_direct_deliver", json!([prompt, delivery]));
    let sent: Result<Record<Sent>, _> = mask.within("", (), work).await;
    match sent {
        Ok(Record { fields, .. }) if fields.success => {
            let body = json!({
                "status": "delivered", "route": route, "target": target, "delivery_id": id,
            });
            return Ok(Reply::new(200, body));
        }
        // The sender gets no details.
        Ok(Record { fields, .. }) => tracing::warn!(
            "[webhook] direct-deliver target rejected route={route} target={target_name} error={}",
            str_of(&fields.error.unwrap_or_default())
        ),
        Err(error) => {
            tracing::error!("[webhook] direct-deliver failed route={route} delivery={id}: {error}");
        }
    }
    release(call, "self", profile.as_deref(), &route, &id).await?;
    let body = json!({"status": "error", "error": "Delivery failed", "delivery_id": id});
    Ok(Reply::new(502, body))
}

/// `POST /webhooks/<route>/batch`: shows the events that wait for a timed job, or starts the job now. The request
/// needs a signature like an event.
async fn control_batch(call: &Call) -> Result<Reply, Halt> {
    let accepted = accept(call, "adapter").await?;
    let Accepted {
        route,
        settings,
        profile,
        body,
        ..
    } = &accepted;
    if !settings.get("batch").is_some_and(Value::is_object) {
        let text = format!("Route {route} has no batch queue");
        return Ok(Reply::error(404, text));
    }
    let content = if body.trim_ascii().is_empty() {
        json!({})
    } else {
        content(body)?
    };
    let status = json!("status");
    let action = content
        .as_object()
        .and_then(|content| content.get("action").unwrap_or(&status).as_str());
    let Some(action @ ("status" | "flush")) = action else {
        return Ok(Reply::error(400, "action must be 'status' or 'flush'"));
    };
    let job = settings
        .get("cron_job")
        .map(str_of)
        .ok_or(Halt::ForPython)?;
    let key = Tuple {
        items: (profile.as_deref().unwrap_or_default(), &job),
    };
    let state: Settings = tell(call, "adapter._batcher", action, json!([key])).await?;
    let mut answer = json!({"route": route, "cron_job": job});
    if let Value::Object(answer) = &mut answer {
        answer.extend(state);
    }
    Ok(Reply::new(200, answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `_parse_body` of Hermes.
    #[test]
    fn a_body_is_json_or_a_form() {
        for (body, value) in [
            ("{\"a\": 1, \"a\": 2}", json!({"a": 2})),
            ("a=1&b=x+y%C3%A9&c=&d&a=2", json!({"a": "2", "b": "x yé"})),
            ("plain text", json!({})),
            ("[1]", json!([1])),
            ("", json!({})),
        ] {
            assert_eq!(content(body.as_bytes()).ok().unwrap(), value, "{body}");
        }
        assert_eq!(
            content(br#"["a\ud83d"]"#).ok().unwrap(),
            json!(["a\u{fffd}"])
        );
        for body in [&b"\xff"[..], b"[NaN]", b"[100000000000000000000]"] {
            assert!(matches!(content(body), Err(Halt::ForPython)));
        }
    }
}
