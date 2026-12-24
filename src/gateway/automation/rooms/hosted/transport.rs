//! The talk between two programs of this computer that serve different bots. It uses the private socket of a gateway,
//! which only programs of the same person can open. The program of the room proves each step, and the program of the
//! bot does the work. No program opens the database of the other one.

use std::time::Duration;

use base64::{
    DecodeError,
    prelude::{BASE64_STANDARD, Engine as _},
};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::{
    super::{log::hash, work::task_files},
    inputs, is_real, is_yes, loads, mismatch, no_json,
    rpc::identity,
    seats::retired,
    wrong,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, has_only, refusal, storage},
    busy::made,
    python::{equal, json_dumps, json_dumps_compact, sorted, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Bytes, HermesPath, Object, Plain, Set, Tuple, is_true, is_word},
    },
    turn::tools::{inside, tell},
};

const REQUEST: &str = "gateway.session_hosted_transport:owner_request";
const SOURCE: &str = "gateway.session_hosted_transport:install_hosted_transport.<locals>.source";
const TARGET: &str = "gateway.session_hosted_transport:install_hosted_transport.<locals>.target";
/// The room checked the step already, so the way to the member has nothing left to ask.
const ALLOW: &str =
    "gateway.session_hosted_transport:install_hosted_transport.<locals>.produce.<locals>.<lambda>";
const HOME_KEY: &str = "hermes_constants:hermes_home_key";
const FILES: &str = "gateway.hosted_room_attachments:HostedRoomAttachmentStore";
const OPERATIONS: [&str; 11] = [
    "resolve_exact",
    "create",
    "resume",
    "submit",
    "history",
    "results",
    "info",
    "interrupt",
    "discard",
    "approve",
    "withdraw",
];
const RIGHTS: [&str; 5] = [
    "session:create",
    "session:read",
    "session:submit",
    "session:control",
    "session:approve",
];
/// The reasons that a program gives to the other one. All others only say that it cannot answer now.
const REASONS: [&str; 9] = [
    "permission_denied",
    "profile_mismatch",
    "invalid_params",
    "unknown_execution",
    "stale_generation",
    "admission_conflict",
    "stale_hosted_task",
    "response_too_large",
    "request_too_large",
];
const MOST_IN_REQUEST: usize = 64 * 1024;
const MOST_IN_ANSWER: usize = 512 * 1024;
/// The bytes of a file in one answer. As base64 they need 480 KiB, and the rest of the answer has room too.
const PART: usize = 360 * 1024;
/// These arguments stay in Python.
const KEPT: &[&str] = &["authority", "loop", "peer", "ref", "server", "service"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(REQUEST, |call,
                    home: Value,
                    verb: Value,
                    params: Dictionary,
                    timeout: f64| async {
        let near = Live::name(call, REQUEST);
        let home: HermesPath = near.function("pathlib:Path", [home]).await?;
        Question { verb, params }.send(&near, home, timeout).await
    }),
    flow!(
        "gateway.session_hosted_transport:_attest",
        |call, binding: Dictionary, operation: String, params: Dictionary| async {
            let near = Live::name(call, REQUEST);
            attest(&near, &binding, &operation, params).await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:source_attachment_chunk",
        |call, member: Value, room_id: Value, manifest: Vec<Dictionary>, params: Dictionary| async {
            let files = Files::of(call, room_id, member).await?;
            files.part(&manifest, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_transport:source_attachment_digests",
        |call, member: Value, room_id: Value, manifest: Vec<Dictionary>| async {
            Files::of(call, room_id, member)
                .await?
                .digests(&manifest)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_transport:_attachment_data",
        |call, binding: Dictionary, attested: Dictionary, params: Dictionary| async {
            let near = Live::name(call, REQUEST);
            fetch(&near, &binding, &attested, &params).await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:_principal",
        |call, binding: Dictionary| async {
            let profile: Value = Live::argument(call, "authority")
                .field("profile_id")
                .await?;
            Ok(actor(&subject(&binding)?, &profile))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_transport:install_hosted_transport",
        |call| async {
            let own = Live::argument(call, "authority");
            let known = json!({"authority": own, "attest": own.given("attest")});
            let names = ["envelope", "peer"];
            let source = own.callback(SOURCE, known, &names).await?;
            let known = json!({"authority": own, "loop": own.given("loop")});
            let target = own.callback(TARGET, known, &names).await?;
            let new = json!({"hosted-attest": source, "hosted-producer": target});
            tell(&own.given("server"), "private_handlers.update", [new]).await
        }
    )
    .keeps(&["attest", "authority", "loop", "server"]),
    inner!(SOURCE, |call, envelope: Dictionary| async {
        let own = Live::argument(call, "authority");
        let (selected, params) = select(&own, envelope).await?;
        if !has_only(&params, &["selector", "operation", "params"]) {
            return Err(refusal("invalid_params"));
        }
        let operation = str_of(&params.value("operation"));
        let is_known = OPERATIONS.contains(&operation.as_str());
        if !is_known && operation != "execute" && operation != "attachment" {
            return Err(refusal("invalid_params"));
        }
        let attest = if selected.same(&own).await? {
            Some(own.given("attest"))
        } else {
            selected.child("hosted_room_service.attest").await?
        };
        let attest = attest.ok_or_else(|| refusal("runtime_draining"))?;
        let args = (params.value("selector"), operation, params.value("params"));
        let scope = own.other("gateway.session_hosted_transport:owner_scope");
        scope.within("", [&selected], attest.make("", args)).await
    })
    .keeps(&["attest", "authority", "peer"]),
    inner!(TARGET, |call, envelope: Dictionary| async {
        let own = Live::argument(call, "authority");
        let (selected, params) = select(&own, envelope).await?;
        let scope = own.other("gateway.session_hosted_transport:owner_scope");
        let work = produce(&selected, &params);
        scope.within("", [&selected], work).await
    })
    .keeps(KEPT),
    inner!(ALLOW, |_call| async { Done::Ok(true) }).keeps(&["operation", "task", "generation"]),
    flow!(
        "gateway.session_hosted_transport:check_remote_hosted_admission",
        |call| async {
            let own = Live::argument(call, "authority");
            let scope = own.other("gateway.session_hosted_transport:owner_scope");
            let check =
                own.other("gateway.session_hosted_transport:_check_remote_hosted_admission");
            let args = (&own, own.given("ref"), own.given("row"));
            scope.within("", [&own], check.make("", args)).await
        }
    )
    .keeps(&["authority", "ref", "row"]),
    flow!(
        "gateway.session_hosted_transport:_check_remote_hosted_admission",
        |call, row: Dictionary| async { check(&Live::argument(call, "authority"), &row).await }
    )
    .keeps(KEPT),
];

/// A request to the program of another profile.
struct Question {
    verb: Value,
    params: Dictionary,
}

impl Question {
    /// Sends the request. It never starts the other program, and it never opens its database.
    async fn send(self, near: &Live<'_>, home: HermesPath, timeout: f64) -> Done<Value> {
        if !is_real(near, &home).await? {
            return Err(refusal("permission_denied"));
        }
        let end = Instant::now() + Duration::from_secs_f64(timeout.max(0.0));
        let find = near.other("hermes_cli.gateway_runtime:discover_gateway_endpoint");
        let found = find.part_of_named("", [&home], json!({"timeout": timeout}));
        let found = found.await?;
        let state: Value = found.field("state").await?;
        let endpoint = found.child("endpoint").await?;
        let endpoint = endpoint.filter(|_| is_word(&state, "ready"));
        let endpoint = endpoint.ok_or_else(|| refusal("runtime_draining"))?;
        let profile: Value = endpoint.field("profile_id").await?;
        let key: Value = near.function(HOME_KEY, [&profile]).await?;
        if near.function::<Value>(HOME_KEY, [&home]).await? != key {
            return Err(refusal("profile_mismatch"));
        }
        // One program can serve more than one profile, so its socket can have another home.
        let mut params = self.params;
        params.put("profile_id", profile);
        let socket = "hermes_cli.gateway_runtime:control_home_for";
        let home: HermesPath = near.function(socket, (&home, &endpoint)).await?;
        let rest = end.saturating_duration_since(Instant::now());
        if rest.is_zero() {
            return Err(refusal("runtime_draining"));
        }
        let request = json!({"protocol": 1, "id": 1, "verb": self.verb, "params": params});
        let request =
            serde_json::from_value::<Plain>(request).and_then(|Plain(all)| json_dumps(&all));
        let mut request = request.map_err(|error| wrong(&error))?.into_bytes();
        request.push(b'\n');
        if request.len() > MOST_IN_REQUEST {
            return Err(refusal("request_too_large"));
        }
        let line = if cfg!(windows) {
            let ask = "gateway.runtime_bootstrap_windows:query_runtime_control";
            let args = (home, Bytes(request), rest.as_secs_f64());
            near.function::<Option<Bytes>>(ask, args).await?
        } else {
            exchange(near, &home, request, end).await?
        };
        let line = line.filter(|line| !line.0.is_empty());
        let line = line.ok_or_else(|| refusal("runtime_draining"))?;
        answer(near, &line.0).await
    }
}

/// Sends a line to the socket of a home and reads the line of the answer.
async fn exchange(
    near: &Live<'_>,
    home: &HermesPath,
    request: Vec<u8>,
    end: Instant,
) -> Done<Option<Bytes>> {
    let rest = || end.saturating_duration_since(Instant::now()).as_secs_f64();
    let open = near.other("hermes_cli.gateway_runtime_discovery:connect_private");
    let scope = open.open("", (home, rest()), json!({})).await?;
    let talk = async {
        let peer = scope.object()?;
        tell(&peer, "sendall", [Bytes(request)]).await?;
        let mut line = Vec::new();
        while Instant::now() < end {
            tell(&peer, "settimeout", [rest().max(0.001)]).await?;
            let Bytes(more) = peer.call("recv", [64 * 1024]).await?;
            let is_end = more.is_empty() || more.contains(&b'\n');
            line.extend(more);
            if is_end {
                break;
            }
            if line.len() > MOST_IN_ANSWER {
                return Ok(None);
            }
        }
        line.truncate(
            line.iter()
                .position(|sign| *sign == b'\n')
                .unwrap_or(line.len()),
        );
        Ok(Some(Bytes(line)))
    };
    let done = talk.await;
    scope.leave(done).await
}

/// The result in the line of an answer.
async fn answer(near: &Live<'_>, line: &[u8]) -> Done<Value> {
    let line = std::str::from_utf8(line).map_err(|_| no_json())?;
    let answer = Dictionary::or_empty(Some(&loads(near, line).await?));
    if !is_yes(&answer.value("ok")) {
        let error = answer.named("error").map_or_default(str_of);
        let reason = error.rsplit(": ").next().unwrap_or_default();
        let is_known = REASONS.contains(&reason);
        return Err(refusal(if is_known { reason } else { "runtime_draining" }));
    }
    let is_one = |name: &str| equal(&answer.value(name), &1.into());
    if !is_one("protocol") || !is_one("id") {
        return Err(refusal("runtime_draining"));
    }
    let result = answer.named("result").cloned();
    result.ok_or_else(|| HermesError::new("builtins:KeyError", "result"))
}

/// Asks the program of the room if this step is right. It says who owns the room.
async fn attest(
    near: &Live<'_>,
    binding: &Dictionary,
    operation: &str,
    mut params: Dictionary,
) -> Done<Dictionary> {
    let target = binding.value("target_home");
    params.put("_target_home", target.clone());
    let question = json!({
        "selector": binding.value("selector"), "operation": operation, "params": params,
    });
    let args = (binding.value("source_home"), "hosted-attest", question);
    let result: Value = match near.other(REQUEST).call("", args).await {
        Err(error) if is_a(near, &error, &[REFUSAL]).await? => return Err(error),
        Err(error) => {
            let expected = ["builtins:OSError", "builtins:ValueError"];
            return Err(if is_a(near, &error, &expected).await? {
                refusal("runtime_draining").because(&error)
            } else {
                error
            });
        }
        Ok(result) => result,
    };
    let result = Dictionary::of(&result).unwrap_or_default();
    let has_owner = result
        .value("owner")
        .as_str()
        .is_some_and(|owner| !owner.is_empty());
    if !has_owner || result.value("target_home") != target {
        return Err(refusal("permission_denied"));
    }
    Ok(result)
}

/// The files of a room, for one member. Only the program of the room reads them.
pub(super) struct Files<'a> {
    store: Live<'a>,
    room: Value,
    member: Value,
}

impl<'a> Files<'a> {
    async fn of(call: &'a Call, room: Value, member: Value) -> Done<Self> {
        let owner = Live::argument(call, "service").part("authority").await?;
        Self::new(&owner, room, member).await
    }

    pub(super) async fn new(owner: &Live<'a>, room: Value, member: Value) -> Done<Self> {
        let store = storage(owner).await?;
        let store = owner.other(FILES).part_of("", [store]).await?;
        Ok(Self {
            store,
            room,
            member,
        })
    }

    fn named(&self, file: &Dictionary) -> Dictionary {
        let mut named = Dictionary::default();
        named.put("room_id", self.room.clone());
        named.put("attachment_id", file.value("attachment_id"));
        named.put("event_id", file.value("event_id"));
        named.put("recipient_member_id", self.member.clone());
        named
    }

    /// One part of a file, with the hash of the whole file. The other side checks the hash when it has all parts.
    pub(super) async fn part(
        &self,
        manifest: &[Dictionary],
        params: &Dictionary,
    ) -> Done<Dictionary> {
        let place = |name: &str| {
            let place = params.value(name).as_u64();
            place.and_then(|place| usize::try_from(place).ok())
        };
        let file = place("index").and_then(|index| manifest.get(index));
        let offset = place("offset");
        let (Some(file), Some(offset)) = (file, offset) else {
            return Err(refusal("permission_denied"));
        };
        if json!(offset).as_u64() >= file.value("size").as_u64() {
            return Err(refusal("permission_denied"));
        }
        let mut named = self.named(file);
        named.put("offset", offset);
        named.put("length", PART);
        let saved = self.store.part_of_named("read_range", (), named.into());
        let saved = saved.await?;
        let about: Dictionary = saved.field("attachment").await?;
        must_be(&about, file)?;
        let Bytes(data) = saved.field("data").await?;
        let mut answer = Dictionary::default();
        answer.put("data_base64", BASE64_STANDARD.encode(data));
        answer.put("sha256", about.value("sha256"));
        Ok(answer)
    }

    /// The hashes of all files of a turn, as they were at the upload.
    pub(super) async fn digests(&self, manifest: &[Dictionary]) -> Done<Vec<Value>> {
        let mut digests = Vec::new();
        for file in manifest {
            let named = self.named(file).into();
            let saved: Dictionary = self.store.call_named("describe", (), named).await?;
            must_be(&saved, file)?;
            digests.push(saved.value("sha256"));
        }
        Ok(digests)
    }
}

/// The file in the room must be the one that the turn names.
pub(super) fn must_be(saved: &Dictionary, file: &Dictionary) -> Done<()> {
    let is_same = |key: &&str| saved.value(key) == file.value(key);
    if ["kind", "name", "mime", "size"].iter().all(is_same) {
        Ok(())
    } else {
        Err(refusal("permission_denied"))
    }
}

type Input = Tuple<(Dictionary, Bytes)>;

/// Gets the bytes of all files of a turn. The names of the files on the other side do not come with them.
async fn fetch(
    near: &Live<'_>,
    binding: &Dictionary,
    attested: &Dictionary,
    params: &Dictionary,
) -> Done<Vec<Input>> {
    let manifest = attested.value("attachments");
    if !is_true(&manifest) {
        return Ok(Vec::new());
    }
    let manifest = task_files(&manifest)?;
    let digests = attested.value("attachment_digests");
    let digests = digests.as_array().filter(|all| all.len() == manifest.len());
    let digests = digests.ok_or_else(|| refusal("permission_denied"))?;
    let prompt = hash(str_of(&attested.value("prompt")));
    let mut inputs = Vec::new();
    for (index, (file, digest)) in manifest.iter().zip(digests).enumerate() {
        let size = file.value("size").as_u64().unwrap_or_default();
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let mut data = Vec::new();
        while data.len() < size {
            let question = json!({
                "task": params.value("task"),
                "execution_generation": params.value("execution_generation"),
                "prompt_sha256": prompt, "attachments": manifest, "index": index,
                "offset": data.len(),
            });
            let question = Dictionary::or_empty(Some(&question));
            let part = attest(near, binding, "attachment", question).await?;
            let bytes = part.value("data_base64");
            let bytes = BASE64_STANDARD.decode(bytes.as_str().unwrap_or_default());
            let broken = |error: DecodeError| HermesError::new("binascii:Error", error.to_string());
            let bytes = bytes.map_err(broken)?;
            let is_right = part.value("owner") == attested.value("owner")
                && bytes.len() == PART.min(size - data.len())
                && part.value("sha256") == *digest;
            if !is_right {
                return Err(refusal("permission_denied"));
            }
            data.extend(bytes);
        }
        if hash(&data) != str_of(digest) {
            return Err(refusal("permission_denied"));
        }
        inputs.push(Tuple {
            items: (file.clone(), Bytes(data)),
        });
    }
    Ok(inputs)
}

/// The person of a room of another program. The name has the home of that program, because two programs can have
/// owners with the same name.
fn subject(binding: &Dictionary) -> Done<String> {
    let identity = [binding.value("source_home"), binding.value("owner")];
    let identity = json_dumps_compact(&identity).map_err(|error| wrong(&error))?;
    Ok(format!("hosted-owner:{}", hash(identity)))
}

fn actor(subject: &str, profile: &Value) -> Value {
    let rights = Set {
        items: RIGHTS.to_vec(),
        is_frozen: true,
    };
    let actor = (subject, profile, rights, "hosted-owner-transport");
    made("gateway.session_contract:SessionActor", &actor)
}

/// The authority of the profile that a request names, and the rest of the request.
/// `gateway.session_hosted_transport:install_hosted_transport.<locals>.select` of Hermes.
async fn select<'a>(own: &Live<'a>, mut params: Dictionary) -> Done<(Live<'a>, Dictionary)> {
    let mismatch = || refusal("profile_mismatch");
    let profile = params.take("profile_id");
    let text = profile.as_str().ok_or_else(mismatch)?;
    let home: HermesPath = own.function("pathlib:Path", [text]).await?;
    if !home.path.is_absolute() || !is_real(own, &home).await? {
        return Err(mismatch());
    }
    let selected = match own.child("runner.session_authorities").await? {
        Some(served) => served.make("for_home", [&home]).await?,
        None => Some(own.clone()),
    };
    let selected = selected.ok_or_else(mismatch)?;
    if selected.field::<Value>("profile_id").await? != profile {
        return Err(mismatch());
    }
    let is_there = own.other("hermes_constants:assert_named_profile_home_live");
    tell(&is_there, "", [&home]).await?;
    Ok((selected, params))
}

/// Does a step of a room of another program with a bot of this one.
/// `gateway.session_hosted_transport:install_hosted_transport.<locals>.produce` of Hermes.
async fn produce<'a>(owner: &Live<'a>, envelope: &Dictionary) -> Done<Option<Live<'a>>> {
    let keys = ["source_home", "selector", "operation", "params"];
    let selector = Dictionary::of(&envelope.value("selector")).unwrap_or_default();
    let operation = str_of(&envelope.value("operation"));
    if !has_only(envelope, &keys)
        || !OPERATIONS.contains(&operation.as_str())
        || !has_only(&selector, &["room_id", "member_id", "profile"])
    {
        return Err(refusal("invalid_params"));
    }
    let mut params = envelope.part("params");
    let home: String = owner.field("profile_id").await?;
    let name = "gateway.session_authorities:served_profile_name";
    let path = HermesPath {
        path: home.clone().into(),
    };
    let name: Value = owner.function(name, [path]).await?;
    if selector.value("profile") != name {
        return Err(refusal("profile_mismatch"));
    }
    let mut binding = Dictionary::default();
    binding.put("source_home", envelope.value("source_home"));
    binding.put("selector", selector.clone());
    binding.put("target_home", home.clone());
    // The program of the room checks each step, and also each part of a file, before anything runs here.
    let attested = attest(owner, &binding, &operation, params.clone()).await?;
    binding.put("owner", attested.value("owner"));
    let may = ["operation", "task", "generation"];
    let may = owner.callback(ALLOW, json!({}), &may).await?;
    let mut named = selector;
    named.put("principal", actor(&subject(&binding)?, &home.into()));
    named.put("authorize", json!(may));
    let rpc = owner.other("gateway.session_hosted_rpc:HostedRoomAuthorityRPC");
    let rpc = rpc.part_of_named("", (owner, owner.given("loop")), named.into());
    let rpc = rpc.await?;
    let text = json_dumps(&sorted(binding.clone().into()));
    let named = json!({
        "epoch": inside(owner, "epoch"), "session_id": inside(&rpc, "ref.session_id"),
        "binding": text.map_err(|error| wrong(&error))?,
    });
    let store = storage(owner).await?;
    store
        .make_named("hosted_rooms.bind_transport", (), named)
        .await?;
    if operation == "submit" {
        let files = fetch(owner, &binding, &attested, &params).await?;
        rpc.set("hosted_attachment_data", files).await?;
        // Only the text that the program of the room has on its disk goes to the member.
        params.take("prompt_sha256");
        params.put("prompt", attested.value("prompt"));
        let manifest = attested.some("attachments").cloned();
        params.put("attachments", manifest);
        let task = identity(&params.part("task"));
        params.put(
            "task",
            json!(task.ok_or_else(|| refusal("invalid_params"))?),
        );
        // Nobody waits here for the end. The program of the room asks for it.
        params.put("on_terminal", json!(Object::name("builtins:id")));
    }
    rpc.make_named("_call", [operation], params.into()).await
}

/// An error about a wrong value says only that the turn may not run.
pub(super) fn as_denied(error: HermesError) -> HermesError {
    let class = error.class_name();
    if error.is(REFUSAL) || class == "OSError" || error.is_cancel() {
        error
    } else {
        refusal("permission_denied").because(&error)
    }
}

/// Asks the program of the room again, right before a turn of it runs here. It gives false for a chat that has
/// nothing to do with another program. When anything is not as before, the turn does not run.
async fn check(owner: &Live<'_>, row: &Dictionary) -> Done<bool> {
    let place = owner.given("ref");
    let store = storage(owner).await?;
    let chat = [inside(&place, "session_id")];
    let stored: Option<String> = store.call("hosted_rooms.transport_binding", chat).await?;
    let Some(stored) = stored else {
        return Ok(false);
    };
    let request = str_of(&row.value("request_id"));
    let read = async {
        let binding = loads(owner, &stored).await?;
        let turn = loads(owner, request.get(7..).unwrap_or_default()).await?;
        Ok((binding, turn))
    };
    let (binding, turn) = read.await.map_err(as_denied)?;
    let binding = Dictionary::or_empty(Some(&binding));
    let turn = turn.as_array().map_or_default(Vec::as_slice);
    let [task, attempt] = turn else {
        return Err(mismatch("the request names no turn"));
    };
    let profile: Value = owner.field("profile_id").await?;
    let same = "gateway.owner_identity:same_owner";
    let args = (row.value("principal_id"), subject(&binding)?);
    let is_same = request.starts_with("hosted:")
        && owner.function(same, args).await?
        && place.field::<Value>("profile_id").await? == profile
        && binding.value("target_home") == profile;
    if !is_same {
        return Err(mismatch("binding mismatch"));
    }
    let mut params = Dictionary::default();
    params.put("task", task.clone());
    params.put("execution_generation", attempt.clone());
    let attested = attest(owner, &binding, "execute", params).await?;
    if attested.value("owner") != binding.value("owner") {
        return Err(mismatch("owner changed"));
    }
    // The files do not come again. The row must be the one that the text, the files and their hashes give.
    let digests = attested.value("attachment_digests");
    let manifest = attested.value("attachments");
    let prompt = str_of(&attested.value("prompt"));
    let expected = inputs::attested(owner, &prompt, &manifest, &digests).await;
    let expected = expected.map_err(as_denied)?;
    if !equal(&row.value("payload"), &expected) {
        return Err(mismatch("input changed"));
    }
    if is_yes(&attested.value("retired")) {
        return Err(retired());
    }
    // A file that is broken here is a fault of this computer, and not of the room.
    inputs::check(owner, &manifest, &digests).await?;
    Ok(true)
}
