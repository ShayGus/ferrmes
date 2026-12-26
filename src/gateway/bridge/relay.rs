//! Convert Relay's Python enum, tuple and frozen dataclass to the shared wire format.

use ferrmes_channels::{RelayDescriptor, SessionSource, test_kit};
use serde_json::{Value, json};

use super::{Answer, Arguments, Homes};

const DESCRIPTOR: &str = "gateway.relay.descriptor:CapabilityDescriptor";
const MESSAGE_TYPE: &str = "gateway.platforms.event:MessageType";

pub(super) fn media_base(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let dial: String = args.get("relay_dial_url")?;
    Some(Answer::from_value(
        test_kit::relay_media_base(&dial).map(Value::String),
    ))
}

pub(super) fn provision_url(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let dial: String = args.get("relay_dial_url")?;
    Some(Answer::from_value(
        test_kit::relay_provision_url(&dial).map(Value::String),
    ))
}

pub(super) fn context(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let context = args.plain("context")?;
    Some(Answer::Ok(test_kit::relay_context(&context).into()))
}

fn source(src: &SessionSource) -> Option<Value> {
    let relay = src.relay.as_ref()?;
    Some(json!({"$":"gateway.session:SessionSource", "f":{
        "platform":{"$enum":"gateway.config:Platform", "v":src.platform.as_str()},
        "chat_id":src.chat_id, "chat_type":src.chat_kind.as_str(), "chat_name":src.chat_name,
        "user_id":src.user_id, "user_name":src.user_name, "thread_id":src.thread_id,
        "chat_topic":src.chat_topic, "message_id":src.message_id,
        "is_bot":src.is_bot, "shared_session":src.shared_session,
        "user_id_alt":relay.user_id_alt, "chat_id_alt":relay.chat_id_alt,
        "scope_id":relay.scope_id, "guild_id":relay.scope_id,
        "parent_chat_id":relay.parent_chat_id, "profile":relay.profile,
        "auto_thread_created":relay.auto_thread_created,
        "auto_thread_initial_name":relay.auto_thread_initial_name,
        "prospective_thread_id":relay.prospective_thread_id,
        "delivered_via_upstream_relay":src.relay.is_some()
    }}))
}

fn config(args: &Arguments) -> Value {
    args.get::<std::path::PathBuf>("$HERMES_HOME")
        .and_then(|home| std::fs::read_to_string(home.join("config.yaml")).ok())
        .and_then(|yaml| ferrmes_yaml::safe_load(&yaml).ok())
        .map_or(Value::Null, |yaml| yaml.to_json())
}

pub(super) fn event(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let raw = args.plain("raw")?;
    raw.as_object()?;
    let event = test_kit::relay_event(&raw, &config(args))?;
    let source = source(&event.source)?;
    let reply = event.reply_to.unwrap_or_default();
    let files = &event.attachments;
    let id = (!event.message_id.is_empty()).then_some(event.message_id);
    Some(Answer::Ok(
        json!({"$":"gateway.platforms.event:MessageEvent", "f":{
            "text":event.text, "message_type":{"$enum":MESSAGE_TYPE, "v":event.kind.as_str()},
            "source":source, "message_id":id, "user_id":event.user_id, "user_name":event.user_name,
            "platform_update_id":event.platform_update_id, "edit_revision":event.edit_revision,
            "media_urls":files.iter().map(|f| &f.path).collect::<Vec<_>>(),
            "media_types":files.iter().map(|f| &f.media_type).collect::<Vec<_>>(),
            "media_filenames":files.iter().map(|f| f.original_name.as_deref().unwrap_or_default()).collect::<Vec<_>>(),
            "media_text_inlined":event.media_text_inlined,
            "reply_to_message_id":reply.message_id, "reply_to_text":reply.text,
            "reply_to_author_id":reply.author_id, "reply_to_author_name":reply.author_name,
            "reply_to_is_own_message":reply.is_own, "reply_expected":event.reply_expected,
            "channel_context":event.channel_context, "channel_prompt":event.channel_prompt,
            "allow_gateway_control":event.allow_gateway_control
        }}),
    ))
}

pub(super) fn slack_parent(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let input: String = args.get("text")?;
    let tag: Value = args.get("message_type")?;
    if tag["$enum"] != MESSAGE_TYPE {
        return None;
    }
    let kind = test_kit::relay_message_kind(&tag["v"]);
    let (text, kind) = test_kit::slack_parent(&input, kind, &config(args));
    Some(Answer::Ok(
        json!({"$tuple":[text, {"$enum":MESSAGE_TYPE, "v":kind.as_str()}]}),
    ))
}

pub(super) fn descriptor(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let data: String = args.get("data")?;
    let descriptor: RelayDescriptor = serde_json::from_str(&data).ok()?;
    let mut fields = serde_json::to_value(&descriptor).ok()?;
    fields["supported_ops"] = json!({"$tuple":descriptor.supported_ops});
    Some(Answer::Ok(json!({"$":DESCRIPTOR,"f":fields})))
}

pub(super) fn supports_op(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let mut instance: Value = args.get("self")?;
    if instance["$"] != DESCRIPTOR {
        return None;
    }
    let mut fields = instance["f"].take();
    let ops = fields["supported_ops"].get_mut("$tuple")?.take();
    fields["supported_ops"] = ops;
    let descriptor: RelayDescriptor = serde_json::from_value(fields).ok()?;
    let op: String = args.get("op")?;
    Some(Answer::Ok(descriptor.supports_op(&op).into()))
}
