//! The files that people give to a room: their way into the room, their way back to a person, and their way into the
//! message for a member. A picture goes to the member as a picture, and each other file as a line with its path.

use std::{
    fs::{self, Permissions},
    io::Write as _,
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use serde_json::{Value, json};

use super::{
    super::{
        files::{FILE_BYTES, LENIENT, is_hex},
        log::hash,
        service::Service,
        work::task_files,
    },
    transport::must_be,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, refusal},
    files::replace_private_file,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::{Live, Scope},
        macros::flow,
        values::{Bytes, HermesPath, Tuple, is_true},
    },
    turn::tools::{inside, tell},
};

const MODULE: &str = "gateway.session_hosted_attachments";
const MEDIA: &str = "gateway.session_ingress_media";
/// The start of the line with the path of a file in the message for a member.
const LINE: &str = "\n[Shared attachment] file: ";
const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
/// The errors about a file that stay the same with each new try.
const FOREVER: [&str; 2] = [
    "persistence.gateway.hosted_rooms:AttachmentError",
    "persistence.gateway.hosted_rooms:DriverValidationError",
];
/// These arguments stay in Python.
const KEPT: &[&str] = &["actor", "owner", "prepare", "rpc", "service"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_attachments:_authorize",
        |call, params: Dictionary, capability: Value| async {
            let service = Live::argument(call, "service");
            may(&service, &params, &capability).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:upload",
        |call, params: Dictionary| async {
            let service = Live::argument(call, "service");
            let room = may(&service, &params, &"session:submit".into()).await?;
            put(&service, &room, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:download",
        |call, params: Dictionary| async {
            let service = Live::argument(call, "service");
            let room = may(&service, &params, &"session:read".into()).await?;
            get(&service, &room, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:store_upload",
        |call, room_id: Value, params: Dictionary| async {
            put(&Live::argument(call, "service"), &room_id, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:read_download",
        |call, room_id: Value, params: Dictionary| async {
            get(&Live::argument(call, "service"), &room_id, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:append_user_event",
        |call,
         room_id: Value,
         event_id: Value,
         payload: Dictionary,
         gateway_id: Value,
         epoch: Value| async {
            let message = Message {
                room: room_id,
                event: event_id,
                owner: (gateway_id, epoch),
                payload,
            };
            let service = Service(Live::argument(call, "service"));
            let files = open(&service.0).await?;
            let done = message.write(&service, &files.object()?).await;
            files.leave(done).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:prepare_before_submit",
        |call| async { prepare(&Live::argument(call, "prepare")).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:submission_payload",
        |call, prompt: String, attachments: Value| async {
            of_rpc(&Live::argument(call, "rpc"), &prompt, &attachments).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:bound_submission_payload",
        |call,
         room_id: Value,
         member_id: Value,
         prompt: String,
         attachments: Value,
         transferred: Option<Vec<Input>>| async {
            let owner = Live::argument(call, "owner");
            let turn = Turn {
                room: room_id,
                member: member_id,
                transferred,
            };
            turn.payload(&owner, &prompt, &attachments).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:committed_submission_payload",
        |call, prompt: String, attachments: Value| async {
            let rpc = Live::argument(call, "rpc");
            committed(&rpc, &prompt, &attachments).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_attachments:_attested_inputs",
        |call, attachments: Value, digests: Value| async {
            let near = Live::name(call, MODULE_NAME);
            let kept = kept(&near, &attachments, &digests).await?;
            let kept = kept.into_iter().map(|items| Tuple { items });
            Ok(kept.collect::<Vec<_>>())
        }
    ),
    flow!(
        "gateway.session_hosted_attachments:attested_submission_payload",
        |call, prompt: String, attachments: Value, digests: Value| async {
            let near = Live::name(call, MODULE_NAME);
            attested(&near, &prompt, &attachments, &digests).await
        }
    ),
    flow!(
        "gateway.session_hosted_attachments:verify_attested_documents",
        |call, attachments: Value, digests: Value| async {
            let near = Live::name(call, MODULE_NAME);
            check(&near, &attachments, &digests).await
        }
    ),
];

/// Any name of the module, to call Python from here.
const MODULE_NAME: &str = "gateway.session_hosted_attachments:_room_attachments";

type Input = Tuple<(Dictionary, Bytes)>;

/// Whether the person may do this with the room. It gives the room.
async fn may(service: &Live<'_>, params: &Dictionary, right: &Value) -> Done<Value> {
    let actor = service.given("actor");
    let own: Value = service.field("authority.profile_id").await?;
    if actor.field::<Value>("profile_id").await? != own {
        return Err(refusal("profile_mismatch"));
    }
    if !actor
        .call::<bool>("capabilities.__contains__", [right])
        .await?
    {
        return Err(refusal("permission_denied"));
    }
    let room = params.value("room_id");
    let subject = inside(&actor, "subject");
    tell(service, "authorize_room", (subject, &room)).await?;
    tell(service, "_owned_authority", [&room]).await?;
    tell(service, "_room", [&room]).await?;
    Ok(room)
}

/// The files of the rooms of a service.
async fn open<'a>(owner: &Live<'a>) -> Done<Scope<'a>> {
    owner.other(MODULE_NAME).open("", [owner], json!({})).await
}

/// Keeps a file for a message that comes later.
async fn put(service: &Live<'_>, room: &Value, params: &Dictionary) -> Done<Dictionary> {
    let wrong = || refusal("invalid_params");
    let text = params.value("data_base64");
    let text = text
        .as_str()
        .filter(|text| text.len() <= FILE_BYTES.div_ceil(3) * 4);
    let data = LENIENT.decode(text.ok_or_else(wrong)?);
    let data = data.map_err(|error| {
        let error = HermesError::new("binascii:Error", error.to_string());
        wrong().because(&error)
    })?;
    let mut named = Dictionary::default();
    named.put("room_id", room.clone());
    for name in ["upload_id", "kind", "name", "mime"] {
        named.put(name, params.value(name));
    }
    named.put("data", json!(Bytes(data)));
    let files = open(service).await?;
    let store = files.object()?;
    let done = store.call_named("put", (), named.into()).await;
    files.leave(done).await
}

/// A file of a message, for a person who looks at the room.
async fn get(service: &Live<'_>, room: &Value, params: &Dictionary) -> Done<Dictionary> {
    let event = params.some("event_id").cloned();
    let event = event.ok_or_else(|| refusal("invalid_params"))?;
    let (gateway, epoch) = Service(service.clone()).owned(room).await?;
    let named = json!({
        "room_id": room, "attachment_id": params.value("attachment_id"), "event_id": event,
        "authority_gateway_id": gateway, "authority_epoch": epoch,
    });
    let files = open(service).await?;
    let store = files.object()?;
    let read = async {
        let saved = store.part_of_named("read_viewer", (), named).await?;
        let mut file: Dictionary = saved.field("attachment").await?;
        let Bytes(data) = saved.field("data").await?;
        file.put("data_base64", BASE64_STANDARD.encode(data));
        Ok(file)
    };
    let done = read.await;
    files.leave(done).await
}

/// A message of a person that goes into the log of a room.
struct Message {
    room: Value,
    event: Value,
    /// The gateway of the room, and the number of its time as the owner.
    owner: (Value, Value),
    payload: Dictionary,
}

impl Message {
    async fn write<'a>(&self, service: &Service<'a>, files: &Live<'a>) -> Done<Option<Live<'a>>> {
        tell(files, "prepare", ()).await?;
        let manifest = self.payload.value("attachments");
        let mut taken = Value::Null;
        if is_true(&manifest) {
            let room = service.room(&self.room).await?;
            let members = room.value("members");
            let members = members.as_array().map_or_default(Vec::as_slice);
            let members = members.iter().map(|member| member["member_id"].clone());
            let named = json!({
                "room_id": self.room, "event_id": self.event, "manifest": manifest,
                "recipient_member_ids": members.collect::<Vec<_>>(), "viewer_access": true,
                "hold_until_event": true,
            });
            let commit = "commit_message_with_receipt";
            let done: Tuple<(Value, Value)> = files.call_named(commit, (), named).await?;
            taken = done.items.1;
        }
        let named = json!({
            "placement": inside(&service.0, "placement"), "room_id": self.room,
            "event_id": self.event, "kind": "message.user",
            "actor": {"kind": "user", "id": "desktop"}, "payload": self.payload,
            "authority_gateway_id": self.owner.0, "authority_epoch": self.owner.1,
        });
        let append = service.0.other("gateway.hosted_rooms:append_event");
        let store = [inside(&service.0, "store")];
        let error = match except(append.make_named("", store, named).await)? {
            Ok(done) => return Ok(done),
            Err(error) => error,
        };
        if is_true(&taken) {
            let named = json!({
                "room_id": self.room, "event_id": self.event, "attachment_ids": taken,
            });
            files.make_named("abort_message_commit", (), named).await?;
        }
        Err(error)
    }
}

/// Gets the files of a turn ready. An error here started no work, and the error says so. An error that stays the same
/// with each try ends the turn, and after another one the room tries again later.
async fn prepare<'a>(work: &Live<'a>) -> Done<Option<Live<'a>>> {
    let error = match except(work.make("", ()).await)? {
        Ok(done) => return Ok(done),
        Err(error) => error,
    };
    let is_refused = is_a(work, &error, &[REFUSAL]).await?
        && ["invalid_params", "permission_denied"]
            .contains(&str_of(error.field("reason")).as_str());
    let is_final = is_refused || is_a(work, &error, &FOREVER).await?;
    let mark = if is_final {
        "refused_before_submit"
    } else {
        "not_admitted"
    };
    let set = "builtins:setattr";
    work.function::<()>(set, (&error, mark, true)).await?;
    Err(error.with(mark, true))
}

async fn of_rpc(rpc: &Live<'_>, prompt: &str, attachments: &Value) -> Done<Value> {
    let turn = Turn {
        room: rpc.field("room_id").await?,
        member: rpc.field("member_id").await?,
        transferred: rpc.known_field("hosted_attachment_data").await?.flatten(),
    };
    turn.payload(rpc, prompt, attachments).await
}

/// The member of a turn, and the bytes of its files when they came from another program.
struct Turn {
    room: Value,
    member: Value,
    transferred: Option<Vec<Input>>,
}

impl Turn {
    /// The message for the member. Both kinds of gateways use it, so a file reaches a member in the same way.
    async fn payload(&self, owner: &Live<'_>, prompt: &str, attachments: &Value) -> Done<Value> {
        if !is_true(attachments) {
            return Ok(json!({"text": prompt}));
        }
        let manifest = task_files(attachments)?;
        let sizes: Vec<_> = manifest.iter().map(|file| file.value("size")).collect();
        let check = format!("{MEDIA}:validate_media_batch_size");
        owner.function::<()>(&check, [sizes]).await?;
        if let Some(inputs) = &self.transferred
            && !inputs.iter().map(|input| &input.items.0).eq(&manifest)
        {
            return Err(refusal("permission_denied"));
        }
        let mut kept = Vec::new();
        for (index, file) in manifest.iter().enumerate() {
            let input = self.transferred.as_ref().map(|inputs| &inputs[index]);
            let data = match input {
                Some(input) => input.items.1.0.clone(),
                None => self.read(owner, file).await?,
            };
            if json!(data.len()) != file.value("size") {
                return Err(refusal("permission_denied"));
            }
            kept.push(keep(owner, &str_of(&file.value("name")), &data).await?);
        }
        let restore = format!("{MEDIA}:restore_native_media");
        let paths: Vec<Value> = owner.function(&restore, [kept]).await?;
        let (mut pictures, mut text) = (Vec::new(), prompt.to_owned());
        for (path, file) in paths.iter().map(super::homes::path_of).zip(&manifest) {
            if is_picture(file) {
                let path = copy_picture(owner, &path, &str_of(&file.value("name"))).await?;
                pictures.push(json!({"path": path, "mime": file.value("mime")}));
            } else {
                text.extend([LINE, &path.to_string_lossy(), "\n"]);
            }
        }
        let mut payload = json!({"text": text});
        if !pictures.is_empty() {
            payload["attachments"] = pictures.into();
        }
        Ok(payload)
    }

    async fn read(&self, owner: &Live<'_>, file: &Dictionary) -> Done<Vec<u8>> {
        let named = json!({
            "room_id": self.room, "attachment_id": file.value("attachment_id"),
            "event_id": file.value("event_id"), "recipient_member_id": self.member,
        });
        let files = open(owner).await?;
        let store = files.object()?;
        let read = async {
            let saved = store.part_of_named("read", (), named).await?;
            must_be(&saved.field("attachment").await?, file)?;
            let Bytes(data) = saved.field("data").await?;
            Ok(data)
        };
        let done = read.await;
        files.leave(done).await
    }
}

fn is_picture(file: &Dictionary) -> bool {
    let mime = file.value("mime");
    mime.as_str().is_some_and(|mime| PICTURES.contains(&mime))
}

/// Puts the bytes to the files of this gateway that a turn can use. The place has the hash of the bytes in its name,
/// so a second try finds the same file.
async fn keep(near: &Live<'_>, name: &str, data: &[u8]) -> Done<Value> {
    let folder = tempfile::Builder::new()
        .prefix("hermes-room-input-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir();
    let folder = folder.map_err(|error| HermesError::os(&error))?;
    let path = folder.path().join(name);
    let write = || {
        let mut new = fs::OpenOptions::new();
        let mut file = new.write(true).create_new(true).mode(0o600).open(&path)?;
        file.write_all(data)
    };
    write().map_err(|error| HermesError::os(&error))?;
    let capture = format!("{MEDIA}:capture_native_media");
    let kept: Vec<Value> = near.function(&capture, [[HermesPath { path }]]).await?;
    let kept = kept.into_iter().next();
    kept.ok_or_else(|| HermesError::new("builtins:IndexError", "list index out of range"))
}

/// Copies a picture to the folder from which a message can take pictures. Its name comes from its bytes.
async fn copy_picture(near: &Live<'_>, path: &Path, name: &str) -> Done<String> {
    let folder = "gateway.platforms.base:get_image_cache_dir";
    let folder: HermesPath = near.function(folder, ()).await?;
    let folder = crate::gateway::files::resolve(&folder.path);
    let copy = || {
        let data = fs::read(path)?;
        fs::create_dir_all(&folder)?;
        let target = folder.join(hash(&data) + &suffix(name));
        if !target.exists() {
            replace_private_file(&target, |file| file.write_all(&data))?;
        } else if target.is_symlink() || fs::read(&target)? != data {
            return Ok(None);
        }
        Ok(Some(target))
    };
    let target: Option<PathBuf> = copy().map_err(|error| HermesError::os(&error))?;
    let target = target.ok_or_else(|| refusal("storage_unavailable"))?;
    Ok(super::homes::text(&target))
}

/// The end of a name with its dot, as `Path.suffix` of Python.
fn suffix(name: &str) -> String {
    let end = Path::new(name).extension();
    end.map_or_default(|end| format!(".{}", end.to_string_lossy()))
}

/// The message as the queue of the member keeps it.
pub(super) async fn committed(
    rpc: &Live<'_>,
    prompt: &str,
    attachments: &Value,
) -> Done<Dictionary> {
    // A test can put another function in the place of this one.
    let build = format!("{MODULE}:submission_payload");
    let payload: Dictionary = rpc.function(&build, (rpc, prompt, attachments)).await?;
    let admit = format!("{MEDIA}:admit_attachments");
    let more: Dictionary = rpc.function(&admit, [payload.value("attachments")]).await?;
    let mut kept = Dictionary::default();
    kept.put("text", payload.value("text"));
    kept.update(more);
    Ok(kept)
}

/// The files of a turn and their places here. The place of a file follows from its name and its hash.
async fn kept(
    near: &Live<'_>,
    attachments: &Value,
    digests: &Value,
) -> Done<Vec<(Dictionary, Value)>> {
    let manifest = task_files(attachments)?;
    let digests = digests.as_array().filter(|digests| {
        let is_digest = |digest: &Value| {
            digest
                .as_str()
                .is_some_and(|text| text.len() == 64 && is_hex(text))
        };
        digests.len() == manifest.len() && digests.iter().all(is_digest)
    });
    let digests = digests.ok_or_else(|| refusal("permission_denied"))?;
    let root = format!("{MEDIA}:_media_root");
    let root: HermesPath = near.function(&root, ()).await?;
    let files = manifest.into_iter().zip(digests).map(|(file, digest)| {
        let (mut name, digest) = (str_of(&file.value("name")), str_of(digest));
        if is_picture(&file) {
            name = format!("{digest}{}", suffix(&name));
        }
        let path = super::homes::text(&root.path.join(&digest).join(name));
        let kept = json!({"path": path, "sha256": digest, "size": file.value("size")});
        (file, kept)
    });
    Ok(files.collect())
}

/// The message as [`committed`] gives it, from the hashes alone. The files do not move for it.
pub(super) async fn attested(
    near: &Live<'_>,
    prompt: &str,
    attachments: &Value,
    digests: &Value,
) -> Done<Value> {
    if !is_true(attachments) {
        return Ok(json!({"text": prompt}));
    }
    let (mut media, mut kinds, mut text) = (Vec::new(), Vec::new(), prompt.to_owned());
    for (file, kept) in kept(near, attachments, digests).await? {
        if is_picture(&file) {
            media.push(kept);
            kinds.push(file.value("mime"));
        } else {
            text.extend([LINE, &str_of(&kept["path"]), "\n"]);
        }
    }
    let mut payload = json!({"text": text});
    if !media.is_empty() {
        payload["attachments_v1"] = json!({"media": media, "media_types": kinds});
    }
    Ok(payload)
}

/// Whether all files that are no pictures still have their hashes. The message has only their paths, so the member
/// reads what is there.
pub(super) async fn check(near: &Live<'_>, attachments: &Value, digests: &Value) -> Done<()> {
    if !is_true(attachments) {
        return Ok(());
    }
    let files = kept(near, attachments, digests).await?;
    let files = files.into_iter().filter(|(file, _)| !is_picture(file));
    let files: Vec<_> = files.map(|(_, kept)| kept).collect();
    let restore = format!("{MEDIA}:restore_native_media");
    near.function::<Value>(&restore, [files]).await.map(drop)
}
