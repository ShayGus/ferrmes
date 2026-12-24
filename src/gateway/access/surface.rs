//! How a person reads the answer of one turn: in the app window, in a small window on top of another program, or as
//! speech. It is `gateway/session_surface.py` of Hermes.
//!
//! This belongs to one turn and not to the conversation. Hermes saves it with the message, and the model gets a note.
//! The name of the client is only a label. Nothing decides with it.

use serde_json::{Map, Value, json};

use super::{
    ask::is_a,
    dictionary::{field, is_dictionary},
};
use crate::gateway::{
    commands::step::bound,
    python::first_letters,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set, is_true, members},
    },
};

const FIELDS: [&str; 5] = [
    "surface",
    "voice_context",
    "interrupted",
    "voice_turn",
    "voice_aside",
];
const REPLY_FORMS: &str = ":REPLY_SURFACES";
const SMALL_WINDOW: &str = "hud";
const SPEECH: &str = "voice-live";
/// Letters of the talk before the turn. The newest ones count.
const LONGEST_TALK: usize = 6000;
const ADMIT: &str = "gateway.session_surface:admit_surface";
const NOTE: &str = "gateway.session_surface:surface_note";

type Refused = Result<Value, HermesError>;

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.session_surface:submit_surface_fields",
        &[],
        |call| {
            let params: Value = call.get("params")?;
            let params = params.as_object().filter(|_| is_dictionary(&params))?;
            let given = |name: &&str| Some(((*name).to_owned(), params.get(*name)?.clone()));
            Answer::of(&FIELDS.iter().filter_map(given).collect::<Map<_, _>>())
        },
    ),
    Rule::flow(ADMIT, &[REPLY_FORMS], |call| {
        Box::pin(async move {
            let params: Value = call.get("params")?;
            Some(Answer::result(admit(&call, &params).await))
        })
    }),
    Rule::flow(
        "gateway.session_surface:restore_surface",
        &[REPLY_FORMS],
        |call| {
            Box::pin(async move {
                let saved: Value = call.get("committed")?;
                let is_known = saved.as_object().is_some_and(|fields| {
                    let mut names = fields.keys().map(String::as_str);
                    !fields.is_empty()
                        && names.all(|name| name == "client" || FIELDS.contains(&name))
                });
                if !is_known {
                    return Some(Answer::raises(refusal()));
                }
                Some(match admit(&call, &saved).await {
                    Ok(again) if again.get("surface_v1") == Some(&saved) => {
                        Answer::of(&Object::argument("committed"))?
                    }
                    Ok(_) => Answer::raises(refusal()),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::flow("gateway.session_surface:_hud_note", &[], |call| {
        Box::pin(async move {
            let write = Live::name(&call, "agent.prompt_builder:hud_surface_note");
            let args = json!([Object::argument("valid_tool_names")]);
            Some(Answer::result(write.call::<Value>("", args).await))
        })
    }),
    Rule::flow("gateway.session_surface:_voice_live_note", &[], |call| {
        Box::pin(async move {
            let saved: Value = call.get("committed")?;
            let write = Live::name(&call, "speech.voice.live_policy:voice_live_turn_note");
            let talk = field(&saved, "voice_context").filter(|talk| is_true(talk));
            let args = json!([talk.unwrap_or(&json!(""))]);
            Some(Answer::result(write.call::<Value>("", args).await))
        })
    }),
    Rule::flow(NOTE, &[], |call| {
        Box::pin(async move {
            let saved: Value = call.get("committed")?;
            Some(Answer::result(note(&call, &saved).await))
        })
    }),
    Rule::flow(
        "gateway.session_surface:execution_surface_row",
        &[REPLY_FORMS],
        |call| Box::pin(async move { Some(Answer::result(own_form(&call).await)) }),
    ),
    Rule::flow("gateway.session_surface:surface_voice_turn", &[], |call| {
        Box::pin(async move {
            let turn = turn(&call).await;
            Some(Answer::result(turn.map(|turn| is_spoken(&turn))))
        })
    }),
    Rule::flow("gateway.session_surface:surface_turn_client", &[], |call| {
        Box::pin(async move {
            let own = Live::name(&call, "gateway.session_context:bound_turn_client");
            let client: Result<Value, _> = match own.call("", json!([])).await {
                Ok(Value::Null) => {
                    let turn = turn(&call).await;
                    turn.map(|turn| field(&turn, "client").cloned().unwrap_or_default())
                }
                own => own,
            };
            Some(Answer::result(client))
        })
    }),
    Rule::flow("gateway.session_surface:surface_turn_note", &[], |call| {
        Box::pin(async move {
            Some(Answer::result(match turn(&call).await {
                Ok(turn) if is_true(&turn) => {
                    let agent = Live::argument(&call, "agent");
                    note_for_agent(&agent, &turn).await
                }
                turn => turn.map(|_| "".into()),
            }))
        })
    }),
    Rule::flow(
        "gateway.session_surface:arm_surface_turn",
        &[REPLY_FORMS],
        |call| {
            Box::pin(async move {
                let notes = members(&call.get("notes")?)?.clone();
                let [voice, spoken]: [Value; 2] =
                    [call.get("voice_turn")?, call.get("spoken_reply")?];
                let done = prepare(&call, notes, is_true(&voice), is_true(&spoken));
                Some(Answer::result(done.await))
            })
        },
    ),
    flow!("gateway.session_surface:surface_turn_scope", |call| bound(
        call,
        "gateway.session_surface:_surface_turn",
        Object::argument("committed")
    )),
];

fn refusal() -> HermesError {
    let class = "persistence.core.errors:AuthorityRefusal";
    let error = HermesError::new(class, "invalid_params").with("reason", "invalid_params");
    error.with("field", Value::Null).with("detail", Value::Null)
}

/// The forms of an answer in a program: the desktop app and the two terminal programs.
fn is_reply_form(call: &Call, name: &Value) -> bool {
    let forms: Option<Set<Value>> = call.need(REPLY_FORMS);
    forms.is_some_and(|Set { items, .. }| items.contains(name))
}

/// Checks what a client says about a turn, and makes the form that Hermes saves.
async fn admit(call: &Call, params: &Value) -> Refused {
    let given = |name| field(params, name);
    let form = given("surface");
    if form.is_some_and(|form| {
        ![SMALL_WINDOW, SPEECH].contains(&form.as_str().unwrap_or_default())
            && !is_reply_form(call, form)
    }) {
        return Err(refusal());
    }
    // Only speech has a talk before the turn. Elsewhere a client could give the model a text that nobody sees.
    let talk = given("voice_context");
    if talk.is_some_and(|talk| form != Some(&json!(SPEECH)) || !talk.is_string()) {
        return Err(refusal());
    }
    let flags = ["interrupted", "voice_turn"].map(|name| (name, given(name)));
    if flags
        .iter()
        .any(|(_, flag)| flag.is_some_and(|flag| !flag.is_boolean()))
    {
        return Err(refusal());
    }
    let client = given("client");
    if let Some(client) = client {
        let check = Live::name(call, "gateway.session_surface:client_problem");
        let problem: Value = check.call("", json!([client])).await?;
        if !problem.is_null() {
            return Err(refusal());
        }
    }
    let read = Live::name(call, "agent.voice_turn_route:parse_voice_aside");
    let aside = json!([given("voice_aside")]);
    let mode: Value = match read.call("", aside).await {
        Err(error) if is_a(&read, &error, &["builtins:ValueError"]).await? => return Err(refusal()),
        mode => mode?,
    };
    let mut saved = Map::new();
    if let Some(form) = form.filter(|form| is_true(form)) {
        saved.insert("surface".to_owned(), form.clone());
    }
    if let Some(talk) = talk.and_then(Value::as_str).filter(|talk| !talk.is_empty()) {
        let too_many = talk.chars().count().saturating_sub(LONGEST_TALK);
        let newest = &talk[first_letters(talk, too_many).len()..];
        saved.insert("voice_context".to_owned(), newest.into());
    }
    for (name, flag) in flags {
        if flag == Some(&Value::Bool(true)) {
            saved.insert(name.to_owned(), true.into());
        }
    }
    if is_true(&mode) {
        let aside = json!({"spoken": true, "mode": mode});
        saved.insert("voice_aside".to_owned(), aside);
    }
    if let Some(client) = client {
        let write = Live::name(call, "gateway.session_surface:normalized_client");
        let client = write.call("", json!([client])).await?;
        saved.insert("client".to_owned(), client);
    }
    Ok(if saved.is_empty() {
        json!({})
    } else {
        json!({"surface_v1": saved})
    })
}

/// The note for the model. It is empty for an answer in the app window.
async fn note(call: &Call, saved: &Value) -> Refused {
    let near = Live::argument(call, "committed");
    let mut notes: Vec<String> = Vec::new();
    if field(saved, "interrupted").is_some_and(is_true) {
        let stopped = near.other("speech.synthesis.streaming:SPEECH_INTERRUPTED_NOTE");
        notes.push(stopped.field("").await?);
    }
    let form = field(saved, "surface").and_then(Value::as_str);
    let write = match form {
        Some(SMALL_WINDOW) => "_hud_note",
        Some(SPEECH) => "_voice_live_note",
        _ => "",
    };
    if !write.is_empty() {
        let write = near.other(&format!("gateway.session_surface:{write}"));
        let args = ["committed", "valid_tool_names"].map(Object::argument);
        let text: Option<String> = write.call("", json!(args)).await?;
        notes.extend(text);
    }
    notes.retain(|note| !note.is_empty());
    Ok(notes.join("\n\n").into())
}

/// A chat with a bot keeps its own form, also when a person reads it in a terminal.
async fn own_form(call: &Call) -> Refused {
    let row = Live::argument(call, "row");
    let unchanged = json!(Object::argument("row"));
    let payload: Value = row.call("__getitem__", json!(["payload"])).await?;
    let saved = field(&payload, "surface_v1").filter(|saved| is_true(saved));
    let Some((saved, form)) = saved.and_then(|saved| Some((saved, field(saved, "surface")?)))
    else {
        return Ok(unchanged);
    };
    if !is_reply_form(call, form) {
        return Ok(unchanged);
    }
    let authority = Live::argument(call, "authority");
    let id = json!(Object::argument("ref.session_id"));
    let sessions = authority.child("sessions").await?;
    let sessions = sessions.unwrap_or_else(|| authority.clone());
    let session = sessions.make("__getitem__", json!([id])).await?;
    let source = match session {
        Some(session) => session.child("source").await?,
        None => None,
    };
    let policy = row.other("gateway.session_policy:policy_for_source");
    let args = json!([Object::argument("authority.runner"), source]);
    let policy = policy.make("", args).await?;
    let launch: Option<Value> = match policy {
        Some(policy) => Some(policy.field("platform").await?),
        None => None,
    };
    let launch = launch.filter(|launch| is_reply_form(call, launch) && launch != form);
    let Some(launch) = launch else {
        return Ok(unchanged);
    };
    let ask = row.other("asyncio:to_thread");
    let is_bot = Object::name("gateway.session_local_migration:canonical_bot_chat");
    let args = json!([is_bot, Object::argument("authority.persistence"), id]);
    let is_bot: Value = ask.call("", args).await?;
    if !is_true(&is_bot) {
        return Ok(unchanged);
    }
    let mut saved = saved.clone();
    saved["surface"] = launch;
    let copy = row.other("builtins:dict");
    let content = row.make("__getitem__", json!(["payload"])).await?;
    let content = copy
        .make_named("", json!([content]), json!({"surface_v1": saved}))
        .await?;
    copy.call_named("", json!([row]), json!({"payload": content}))
        .await
}

/// What Hermes saved for the turn that runs now.
async fn turn(call: &Call) -> Refused {
    let turn = Live::name(call, "gateway.session_surface:_surface_turn");
    turn.call("get", json!([])).await
}

fn is_spoken(turn: &Value) -> bool {
    field(turn, "voice_turn").is_some_and(is_true)
}

async fn note_for_agent(agent: &Live<'_>, turn: &Value) -> Refused {
    let tools = agent.child("valid_tool_names").await?;
    let write = agent.other(NOTE);
    write.call("", json!([turn, tools])).await
}

/// Gives the agent what it must know for this one turn. Each field is set, because the agent stays for the next turn.
async fn prepare(
    call: &Call,
    mut notes: Vec<Value>,
    is_voice: bool,
    has_speech: bool,
) -> Result<(), HermesError> {
    let turn = turn(call).await?;
    let form = field(&turn, "surface");
    let agent = Live::argument(call, "agent");
    let launch: Value = agent.known_field("platform").await?.unwrap_or_default();
    let is_special = form == Some(&json!(SMALL_WINDOW)) || form == Some(&json!(SPEECH));
    let reply_form = match form.filter(|form| is_true(form)) {
        _ if !is_reply_form(call, &launch) => Value::Null,
        // A special form has its own note.
        Some(_) if is_special => "".into(),
        Some(form) => form.clone(),
        None => launch,
    };
    let aside = field(&turn, "voice_aside").and_then(|aside| field(aside, "mode"));
    agent.set("_reply_surface", reply_form).await?;
    let is_spoken = is_spoken(&turn);
    agent
        .set("_voice_turn_pending", is_voice || is_spoken)
        .await?;
    let is_talk = form == Some(&json!(SPEECH));
    agent.set("_voice_reasoning_only_pending", is_talk).await?;
    agent
        .set("_spoken_reply_pending", has_speech || is_spoken)
        .await?;
    agent.set("_voice_aside_pending", aside).await?;
    if is_true(&turn) {
        notes.push(note_for_agent(&agent, &turn).await?);
    }
    let notes: Vec<_> = notes.iter().filter_map(Value::as_str).collect();
    let notes: Vec<_> = notes.into_iter().filter(|note| !note.is_empty()).collect();
    agent
        .set("_gateway_turn_context_notes", notes.join("\n\n"))
        .await
}
