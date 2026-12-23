//! Where a message of a chat app came from: which connection of which profile. The queue keeps this, and each turn checks
//! it again. It gives no rights.

use serde_json::{Value, json};

use crate::gateway::{
    busy::{Step, fields, made},
    commands::step::refusal,
    delivery::objects::shown,
    profiles::secrets::hex_hmac,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_context:_relay_connector",
        |call| async {
            let app = Live::argument(call, "adapter");
            let items = relay_connector(&app, &Live::argument(call, "source")).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_ingress_context:_relay_seal",
        |call| async {
            let line = Live::argument(call, "transport");
            seal(
                &line,
                &Live::argument(call, "source"),
                &line.given("provenance"),
            )
            .await
        }
    ),
    flow!(
        "gateway.session_ingress_context:reseal_relay",
        |call| async {
            let app = Live::argument(call, "adapter");
            let source = Live::argument(call, "source");
            let from = Live::argument(call, "provenance");
            let stored = app.other("gateway.session:SessionSource.from_dict");
            let stored = stored.part_of("", [&source]).await?;
            stored
                .set("is_bot", source.make("__getitem__", ["is_bot"]).await?)
                .await?;
            let base = app.other("builtins:dict").part_of("", [from]).await?;
            base.call::<Value>("pop", ("relay", Value::Null)).await?;
            let mark = seal(&app.part("_transport").await?, &stored, &base).await?;
            base.put("", "relay", mark).await?;
            Ok(base)
        }
    )
    .keeps(&["source", "provenance"]),
    flow!(
        "gateway.session_ingress_context:register_transport_home",
        |call, profile: Value| async {
            let gateway = Live::argument(call, "runner");
            if gateway.child("_native_transport_homes").await?.is_none() {
                gateway.set("_native_transport_homes", json!({})).await?;
            }
            let home = match Live::optional(call, "home") {
                Some(home) => Some(real_path(&home).await?),
                None => None,
            };
            gateway.put("_native_transport_homes", profile, home).await
        }
    ),
    flow!(
        "gateway.session_ingress_context:carry_callback",
        |call| async {
            // A new message in the place of the old one keeps its origin, but only with the same sender.
            let event = Live::argument(call, "event");
            let new = Live::argument(call, "rewritten");
            for name in ["_callback", "_relay_callback"] {
                let variable = own(&event, name);
                let Some(bound) = variable.make("get", ()).await? else {
                    continue;
                };
                let is_own = match bound.item(1).await? {
                    Some(bound) => bound.same(&event).await?,
                    None => false,
                };
                let sources = ["source"].map(|name| made("operator:attrgetter", &[name]));
                let [get] = sources;
                let (now, old) = (
                    made("operator:call", &(&get, &new)),
                    made("operator:call", &(&get, &event)),
                );
                if !is_own || !event.function::<bool>("operator:is_", (now, old)).await? {
                    continue;
                }
                if name == "_relay_callback" {
                    let time: Value = event.field("_relay_arrival").await?;
                    new.set("_relay_arrival", time).await?;
                }
                let mut parts = vec![json!(bound.item(0).await?), json!(new)];
                for index in 2..bound.length().await? {
                    parts.push(json!(bound.item(index).await?));
                }
                variable.part_of("set", [Tuple { items: parts }]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress_context:_runtime_profile",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let place = Place {
                gateway: &gateway,
                source: &Live::argument(call, "source"),
                profile: &call.get("profile").unwrap_or_default(),
            };
            let homes = Live::argument(call, "homes");
            let relay = gateway
                .function("builtins:bool", [gateway.given("relay")])
                .await?;
            let main: Value = call.get("owner_name").unwrap_or_default();
            let source: Value = place.source.field("profile").await?;
            let is_served = homes.call("__contains__", [source]).await?;
            place.runtime_profile(main, |_| is_served, relay).await
        }
    )
    .keeps(&["homes"]),
    flow!(
        "gateway.session_ingress_context:_binding",
        |call, profile: Value| async {
            let gateway = Live::argument(call, "runner");
            let source = Live::argument(call, "source");
            let place = Place {
                gateway: &gateway,
                source: &source,
                profile: &profile,
            };
            let bound = place.bind().await?;
            let items = (bound.app, bound.home, bound.runtime_home, bound.origin);
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_ingress_context:capture_provenance",
        |call| async { capture(call).await }
    ),
    flow!(
        "gateway.session_ingress_context:restore_provenance",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let source = Live::argument(call, "source");
            restore(&gateway, &source, &Live::argument(call, "provenance")).await
        }
    )
    .keeps(&["provenance"]),
    flow!(
        "gateway.session_ingress_context:reauthorize_roles",
        |call| async { check_roles(call).await }
    )
    .keeps(&["provenance"]),
    flow!(
        "gateway.session_ingress_context:callback_runner",
        |call| async {
            let bound = Live::name(call, "gateway.session_ingress_context:_callback");
            match bound.make("get", ()).await? {
                Some(bound) => bound.item(0).await,
                None => Ok(None),
            }
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_ingress_context:{name}"))
}

/// The refusal of a message that belongs to another profile.
fn other_profile() -> HermesError {
    refusal("profile_mismatch")
}

/// `Path(path).resolve()`.
async fn real_path<'a>(path: &Live<'a>) -> Step<Live<'a>> {
    let path = path.other("pathlib:Path").part_of("", [path]).await?;
    path.part_of("resolve", ()).await
}

/// `json.dumps(value, sort_keys=True, separators=(",", ":"))` of an object in Python.
async fn sorted_json(any: &Live<'_>, value: Value) -> Step<String> {
    let items = (",", ":");
    let named = json!({"sort_keys": true, "separators": Tuple { items }});
    any.other("json:dumps").call_named("", [value], named).await
}

/// The connection to the relay, and the mark of its account.
async fn relay_connector<'a>(app: &Live<'a>, source: &Live<'_>) -> Step<(Live<'a>, String)> {
    let refused = || refusal("permission_denied");
    let line = app.child("_transport").await?.ok_or_else(refused)?;
    if !line
        .is_one_of(&["gateway.relay.ws_transport:WebSocketRelayTransport"])
        .await?
    {
        return Err(refused());
    }
    let (id, secret, is_revoked, is_closing): (Value, Value, Value, Value) = fields(
        &line,
        &["_gateway_id", "_upgrade_secret", "auth_revoked", "_closing"],
    )
    .await?;
    if !is_true(&id) || !is_true(&secret) || is_true(&is_revoked) || is_true(&is_closing) {
        return Err(refused());
    }
    let name: Value = source.field("platform.value").await?;
    if line.child("_ws").await?.is_none()
        || line
            .make("descriptor_for_platform", [&name])
            .await?
            .is_none()
        || line.make("_bot_id_for", [name]).await?.is_none()
    {
        return Err(refused());
    }
    let url: Value = line.field("_url").await?;
    let account = sorted_json(&line, json!([url, id, line.child("_identities").await?])).await?;
    let mark = hex_hmac(shown(&secret).as_bytes(), &[account.as_bytes()]);
    Ok((line, mark))
}

/// Binds the origin to the sender, with the secret of the connection.
async fn seal(line: &Live<'_>, source: &Live<'_>, origin: &Live<'_>) -> Step<String> {
    let known = json!([
        origin,
        source.make("to_dict", ()).await?,
        source.child("is_bot").await?
    ]);
    let text = sorted_json(line, known).await?;
    let secret: String = line.field("_upgrade_secret").await?;
    Ok(hex_hmac(secret.as_bytes(), &[text.as_bytes()]))
}

/// A sender, and the profile whose bot got its message.
struct Place<'b, 'a> {
    gateway: &'b Live<'a>,
    source: &'b Live<'a>,
    profile: &'b Value,
}

/// The connection and the folders of the profiles that a message belongs to.
struct Bound<'a> {
    app: Live<'a>,
    home: Live<'a>,
    runtime_home: Live<'a>,
    origin: Live<'a>,
}

impl<'a> Place<'_, 'a> {
    /// The profile that runs the turn.
    async fn runtime_profile(
        &self,
        main: Value,
        is_served: impl Fn(&Value) -> bool,
        relay: bool,
    ) -> Step<Value> {
        let paths = [
            "platform.value",
            "scope_id",
            "chat_id",
            "thread_id",
            "parent_chat_id",
            "user_id",
            "profile",
        ];
        let [app, server, chat, thread, parent, user, profile]: [Value; 7] =
            fields(self.source, &paths).await?;
        let named = json!({
            "guild_id": server, "chat_id": chat, "thread_id": thread, "parent_chat_id": parent,
            "adapter_profile": self.profile, "user_id": user,
        });
        let mut found = Vec::new();
        for route in self
            .gateway
            .part("config.profile_routes")
            .await?
            .items()
            .await?
        {
            let fits: Value = route.call_named("matches", [&app], named.clone()).await?;
            if is_true(&fits) {
                found.push(route);
            }
        }
        let is_producer = ["webhook", "api_server", "msgraph_webhook"]
            .iter()
            .any(|name| app == *name);
        if is_true(&profile) && is_producer {
            // The address of the request names the profile.
            return Ok(profile);
        }
        let mut best = Vec::new();
        for route in found {
            let rank: i64 = route.field("specificity").await?;
            best.push((rank, route));
        }
        if let Some(most) = best.iter().map(|(rank, _)| *rank).max() {
            let mut best = best.iter().filter(|(rank, _)| *rank == most);
            return match (best.next(), best.next()) {
                (Some((_, route)), None) => route.field("profile").await,
                _ => Err(refusal("admission_conflict")),
            };
        }
        if relay && self.profile.is_null() && is_served(&profile) {
            return Ok(profile);
        }
        Ok(main)
    }

    /// The one connection of the chat app that this profile has.
    async fn app(&self, relay: bool) -> Step<Live<'a>> {
        let gateway = self.gateway;
        let app = if relay {
            Some(gateway.other("gateway.config:Platform.RELAY"))
        } else {
            self.source.child("platform").await?
        };
        let mut found = vec![(Value::Null, gateway.make("adapters.get", [&app]).await?)];
        if let Some(others) = gateway.child("_profile_adapters").await? {
            for name in gateway
                .function::<Vec<Value>>("builtins:list", [&others])
                .await?
            {
                let apps = others.part_of("__getitem__", [&name]).await?;
                found.push((name, apps.make("get", [&app]).await?));
            }
        }
        let missing = || refusal("not_found");
        let own = found.iter().find(|(name, _)| name == self.profile);
        let own = own.and_then(|(_, app)| app.clone()).ok_or_else(missing)?;
        let mut count = 0;
        for app in found.iter().filter_map(|(_, app)| app.as_ref()) {
            count += usize::from(app.same(&own).await?);
        }
        if count == 1 { Ok(own) } else { Err(missing()) }
    }

    /// The folder of the profile that runs the turn, when more than one profile uses this gateway.
    async fn served_home(&self, home: &Live<'a>, relay: bool) -> Step<Live<'a>> {
        let gateway = self.gateway;
        // Only the list that the gateway made at its start counts, and not a folder on the disk.
        let list = gateway.child("config._runtime_profile_homes").await?;
        let list = list.ok_or_else(other_profile)?;
        let mut homes: Vec<(Value, Live<'a>)> = Vec::new();
        for item in list.items().await? {
            let name: Value = item.value(0).await?;
            let path = real_path(&item.part_of("__getitem__", [1]).await?).await?;
            for (known, home) in &homes {
                if *known == name || gateway.function("operator:eq", (home, &path)).await? {
                    return Err(other_profile());
                }
            }
            homes.push((name, path));
        }
        let start = gateway.other("hermes_constants:get_process_hermes_home");
        let start = start.part_of("", ()).await?.part_of("resolve", ()).await?;
        let mut main = None;
        for (name, path) in &homes {
            if gateway.function("operator:eq", (path, &start)).await? {
                main = Some(name.clone());
                break;
            }
        }
        let main = main
            .filter(|main| !main.is_null())
            .ok_or_else(other_profile)?;
        let bot = if is_true(self.profile) {
            self.profile.clone()
        } else {
            main.clone()
        };
        let find = |name: &Value| {
            homes
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, path)| path.clone())
        };
        let of_bot = find(&bot).ok_or_else(other_profile)?;
        if !gateway
            .function::<bool>("operator:eq", (of_bot, home))
            .await?
        {
            return Err(other_profile());
        }
        let runs = self
            .runtime_profile(bot, |name| find(name).is_some(), relay)
            .await?;
        let named: Value = self.source.field("profile").await?;
        let named = if is_true(&named) { named } else { main };
        let home = find(&runs)
            .filter(|_| named == runs)
            .ok_or_else(other_profile)?;
        if home.call("is_dir", ()).await? {
            Ok(home)
        } else {
            Err(other_profile())
        }
    }

    async fn bind(&self) -> Step<Bound<'a>> {
        let (gateway, source) = (self.gateway, self.source);
        let relay: Value = source.field("delivered_via_upstream_relay").await?;
        let relay = relay == true;
        let app = self.app(relay).await?;
        let home = match gateway.child("_native_transport_homes").await? {
            Some(homes) => homes.make("get", [self.profile]).await?,
            None => None,
        };
        let home = home.ok_or_else(other_profile)?;
        if !home.call::<bool>("is_dir", ()).await? {
            return Err(other_profile());
        }
        let has_more = gateway.is_on("config.multiplex_profiles").await?;
        if !has_more && source.is_on("profile").await? {
            return Err(other_profile());
        }
        let runtime_home = if has_more {
            self.served_home(&home, relay).await?
        } else {
            home.clone()
        };
        // The profile must have an owner in this gateway.
        let find = "gateway.session_authorities:authority_for_home";
        if gateway
            .made_by(find, (gateway, &runtime_home))
            .await?
            .is_none()
        {
            return Err(other_profile());
        }
        let name: Value = source.field("platform.value").await?;
        let (line, mark) = if relay {
            let (line, mark) = relay_connector(&app, source).await?;
            (Some(line), json!(mark))
        } else {
            let mark: Value = gateway
                .call("_adapter_credential_fingerprint", [&app])
                .await?;
            let profile = if is_true(self.profile) {
                shown(self.profile)
            } else {
                String::new()
            };
            let plain = json!(format!("adapter:{}:{profile}", shown(&name)));
            (None, if is_true(&mark) { mark } else { plain })
        };
        let text = async |path: &Live<'a>| path.function::<Value>("builtins:str", [path]).await;
        let mut origin = json!({
            "transport_home": text(&home).await?, "runtime_home": text(&runtime_home).await?,
            "platform": name, "connector": mark,
        });
        if has_more {
            origin["transport_profile"] = self.profile.clone();
        }
        let origin = gateway.other("builtins:dict").part_of("", [origin]).await?;
        if let Some(line) = line {
            let mark = seal(&line, source, &origin).await?;
            origin.put("", "relay", mark).await?;
        }
        Ok(Bound {
            app,
            home,
            runtime_home,
            origin,
        })
    }
}

/// `_binding` of Hermes. A test can replace it.
async fn bind<'a>(gateway: &Live<'a>, source: &Live<'a>, profile: &Value) -> Step<Bound<'a>> {
    let found = own(gateway, "_binding")
        .part_of("", (gateway, source, profile))
        .await?;
    let part = async |index: usize| found.part_of("__getitem__", [index]).await;
    Ok(Bound {
        app: part(0).await?,
        home: part(1).await?,
        runtime_home: part(2).await?,
        origin: part(3).await?,
    })
}

/// The origin of a message that comes in now. `None` is a message that no chat app gave to this gateway.
async fn capture(call: &Call) -> Step<Option<Live<'_>>> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let Some(bound) = own(&gateway, "_callback").make("get", ()).await? else {
        return Ok(None);
    };
    let is_own = async |bound: &Live<'_>, index: usize, object: &Live<'_>| -> Step<bool> {
        match bound.item(index).await? {
            Some(item) => item.same(object).await,
            None => Ok(false),
        }
    };
    if !is_own(&bound, 0, &gateway).await? || !is_own(&bound, 1, &event).await? {
        return Ok(None);
    }
    let profile: Value = bound.value(3).await?;
    let source = event.part("source").await?;
    let found = bind(&gateway, &source, &profile).await?;
    if source.is_on("delivered_via_upstream_relay").await? {
        let line = found.app.part("_transport").await?;
        let refused = || refusal("permission_denied");
        let relay = own(&gateway, "_relay_callback").make("get", ()).await?;
        let relay = relay.ok_or_else(refused)?;
        if !is_own(&relay, 0, &line).await? || !is_own(&relay, 1, &event).await? {
            return Err(refused());
        }
    } else {
        let owner = gateway.make("_transport_owner", [&source]).await?;
        let owner = owner.ok_or_else(|| refusal("not_found"))?;
        if !is_own(&owner, 0, &found.app).await? {
            return Err(refusal("not_found"));
        }
    }
    let now = bound.item(2).await?;
    if !gateway
        .function::<bool>("operator:eq", (&found.home, now))
        .await?
    {
        return Err(refusal("not_found"));
    }
    Ok(Some(found.origin))
}

/// Finds the connection of a message of the queue again. The answer is the folder of the profile that runs the turn.
async fn restore<'a>(gateway: &Live<'a>, source: &Live<'a>, origin: &Live<'a>) -> Step<Live<'a>> {
    if !origin.is_one_of(&["builtins:dict"]).await? {
        return Err(refusal("invalid_params"));
    }
    let copy = own(gateway, "copy").part_of("", [source]).await?;
    let relay: bool = origin.call("__contains__", ["relay"]).await?;
    copy.set("delivered_via_upstream_relay", relay).await?;
    let profile: Value = origin.call("get", ["transport_profile"]).await?;
    let found = bind(gateway, &copy, &profile).await?;
    if !gateway
        .function::<bool>("operator:eq", (origin, &found.origin))
        .await?
    {
        return Err(other_profile());
    }
    source.set("delivered_via_upstream_relay", relay).await?;
    source
        .set("_transport_adapter_ref", made("weakref:ref", &[&found.app]))
        .await?;
    // The answer must go out through the same bot after a restart.
    let named = json!({"runner": gateway, "adapter": found.app, "transport_profile": profile});
    let identity = gateway.other("gateway.session_identity:canonical_identity");
    identity.make_named("", [source], named).await?;
    source
        .set("_authorization_profile_home", &found.home)
        .await?;
    Ok(found.runtime_home)
}

/// Asks the chat app again for the roles of a sender. The two answers: the roles count, and the app was asked.
async fn check_roles(call: &Call) -> Step<Tuple<(bool, bool)>> {
    let gateway = Live::argument(call, "runner");
    let source = Live::argument(call, "source");
    let answer = |roles, asked| Tuple {
        items: (roles, asked),
    };
    if !source.is_on("role_authorized").await? {
        return Ok(answer(false, false));
    }
    let origin = Live::optional(call, "provenance");
    let origin = origin.ok_or_else(|| refusal("invalid_params"))?;
    if source.is_on("delivered_via_upstream_relay").await? {
        return Err(refusal("invalid_params"));
    }
    restore(&gateway, &source, &origin).await?;
    let app = gateway.make("_adapter_for_source", [&source]).await?;
    let named = json!({"allow_adapter_delegation": false});
    let may: Value = gateway
        .call_named("_is_user_authorized_for_source", [&source], named)
        .await?;
    if is_true(&may) {
        // The sender has the right without a role.
        return Ok(answer(true, false));
    }
    let class = made("builtins:type", &[&app]);
    let known = (class, "reauthorize_native_roles", Value::Null);
    let check = gateway.made_by("builtins:getattr", known).await?;
    let check = check.ok_or_else(|| refusal("permission_denied"))?;
    let home: Value = origin.call("__getitem__", ["transport_home"]).await?;
    let home = made("pathlib:Path", &[home]);
    let scope = gateway.other("gateway.profile_scope_prefetch:prepared_profile_runtime_scope");
    let work = check.call::<Value>("", (&app, &source));
    let is_allowed = scope.within("", [home], work).await?;
    // The connection can be another one now, and then this answer does not count.
    restore(&gateway, &source, &origin).await?;
    let now = gateway.make("_adapter_for_source", [&source]).await?;
    let is_same = match (&now, &app) {
        (Some(now), Some(app)) => now.same(app).await?,
        (None, None) => true,
        _ => false,
    };
    if !is_same {
        return Err(refusal("not_found"));
    }
    if is_allowed != true {
        return Err(refusal("permission_denied"));
    }
    Ok(answer(true, true))
}
