//! `/api/sessions`: a program lists the chats of the agent, reads them and changes them.
//!
//! Ported from `gateway/platforms/api_server.py`, `gateway/platforms/api_server_store.py` and
//! `gateway/platforms/api_server_bot_chat.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use axum::{http::StatusCode, response::Response};
use ferrmes_channels::{ApiCall, python_text};
use ferrmes_storage::{
    BOT_CHAT, ChatList, NewChatOfProgram, NoNewChat, NoRemoval, PageCursor, PageRequest, Reader,
    Store, StoreError, TitleError, clean_title,
};
use ferrmes_tools::json_fmt::python_int;
use ferrmes_types::{
    Json, JsonObject, MessageId, NewSession, SessionDetails, SessionId as SavedId,
    SessionLineageKind, SessionParent, Source,
};
use serde_json::{Map, Value, json};

use super::{
    Api, LONGEST_NAME, crash, crash_by, removed,
    reply::{Kind, Refused, saved_json},
    request::{breaks_a_header, field, is_on},
    turns::{is_unsafe_name, now},
};
use crate::gateway::{
    chat_apps::native_inputs_store, ids::random_hex, is_python_truthy, storage::StorageError,
    text::strip,
};

/// The most messages of one page, and the number without a wish of the caller.
const MOST_MESSAGES: usize = 500;
/// The most characters that can stay of a long tool result.
const LONGEST_PREVIEW: u32 = 65_536;

/// `_parse_nonnegative_int`
fn count_in(call: &ApiCall, name: &str, usual: u32, most: u32) -> u32 {
    let count = call.query(name).as_deref().and_then(python_int);
    let count = count.filter(|count| *count >= 0);
    count.map_or(usual, |count| {
        u32::try_from(count).unwrap_or(most).min(most)
    })
}

fn flag_in(call: &ApiCall, name: &str) -> bool {
    call.query(name)
        .is_some_and(|value| is_on(&value.into(), false))
}

/// `_normalize_session_source`: what the list of chats shows as the program of a chat.
fn source_of(body: &Map<String, Value>) -> &'static str {
    let source = field(body, "source");
    let source = Some(source).filter(|source| is_python_truthy(source));
    let source = source.map_or_else(String::new, python_text);
    match &*strip(&source).to_lowercase() {
        "hermes_browser" | "browser" => "hermes_browser",
        "cli" => "cli",
        "telegram" => "telegram",
        "discord" => "discord",
        "slack" => "slack",
        "desktop" => "desktop",
        "dashboard" => "dashboard",
        _ => "api_server",
    }
}

/// The name that a request gives to its new chat, or a new name.
fn name_of_new(body: &Map<String, Value>) -> String {
    let names = ["id", "session_id"].map(|name| field(body, name));
    let name = names.into_iter().find(|name| is_python_truthy(name));
    name.map_or_else(
        || format!("api_{:.0}_{}", now().trunc(), &random_hex()[..8]),
        |name| strip(&python_text(name)).to_owned(),
    )
}

/// An answer with one thing.
fn one(kind: &str, name: &str, value: Json) -> JsonObject {
    let mut body = JsonObject::default();
    body.insert("object", kind.into());
    body.insert(name, value);
    body
}

fn is_marked(row: &JsonObject, name: &str) -> bool {
    row.get(name) == Some(&true.into())
}

impl Api {
    /// What aiohttp answers when `state.db` breaks.
    pub(super) fn broken(problem: &StorageError) -> Refused {
        crash_by(problem.log_message())
    }

    pub(super) async fn read<T: Send + 'static>(
        &self,
        work: impl Fn(&Reader) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, Refused> {
        let read = self.gateway.storage.read(work).await;
        read.map_err(|problem| Self::broken(&problem))
    }

    pub(super) async fn change<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, Refused> {
        let changed = self.gateway.storage.write(work).await;
        changed.map_err(|problem| Self::broken(&problem))
    }

    pub(super) fn no_session(&self, id: &str) -> Refused {
        let message = format!("Session not found: {id}");
        let kind = Kind::code("session_not_found");
        self.refuse(StatusCode::NOT_FOUND, &message, kind)
    }

    /// The chat of a path, as the answers show it (`_get_existing_session_or_404`).
    async fn known(&self, id: &str) -> Result<(SavedId, JsonObject), Refused> {
        let name = SavedId::new(id).map_err(|_| self.no_session(id))?;
        let asked = name.clone();
        let row = self.read(move |db| db.chat_record(&asked)).await?;
        Ok((name, row.ok_or_else(|| self.no_session(id))?))
    }

    /// `GET /api/sessions`
    pub(super) async fn list_sessions(&self, call: ApiCall) -> Result<Response, Refused> {
        let title = call.query("title").unwrap_or_default();
        let title = strip(&title).to_owned();
        let (limit, offset) = (
            count_in(&call, "limit", 50, 200),
            count_in(&call, "offset", 0, 1_000_000),
        );
        let list = ChatList {
            source: call.query("source").filter(|source| !source.is_empty()),
            search: title.clone(),
            with_children: flag_in(&call, "include_children"),
            // A list of all hidden chats is not for programs.
            with_hidden: !title.is_empty() && flag_in(&call, "include_hidden"),
            limit,
            offset,
        };
        let mut rows = self.listed(&list).await?;
        if rows.is_empty() && !title.is_empty() {
            let asked = (title.clone(), list.source.clone(), list.with_hidden);
            let restarted = self
                .read(move |db| db.restarted_chat(&asked.0, asked.1.as_deref(), asked.2))
                .await?;
            rows.extend(restarted);
        }
        // The chat of the bot can be in the archive by an accident.
        if rows.is_empty()
            && title == BOT_CHAT
            && let Ok(true) = self.change(Store::bring_back_bot_chat).await
        {
            rows = self.listed(&list).await.unwrap_or_default();
        }
        // The pinned chats can stand behind the page.
        let on_page = rows.iter().filter(|row| !is_marked(row, "pinned")).count();
        let has_more = on_page >= limit as usize;
        let mut body = one("list", "data", rows.iter().map(Json::from).collect());
        body.insert("limit", i64::from(limit).into());
        body.insert("offset", i64::from(offset).into());
        body.insert("has_more", has_more.into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// The chats of a list. A title has to be the whole one.
    async fn listed(&self, list: &ChatList) -> Result<Vec<JsonObject>, Refused> {
        let asked = list.clone();
        let mut rows = self.read(move |db| db.chats(&asked)).await?;
        if !list.search.is_empty() {
            rows.retain(|row| {
                let title = row.get("title").and_then(Json::to_text);
                let title = title.and_then(|title| title.into_string().ok());
                title.is_some_and(|title| strip(&title) == list.search)
            });
        }
        Ok(rows)
    }

    /// `POST /api/sessions`
    pub(super) async fn create_session(&self, mut call: ApiCall) -> Result<Response, Refused> {
        let body = self.read_object(&mut call).await?;
        self.check_bot_chat(&body)?;
        let id = name_of_new(&body);
        let wrong_id = |message: &str| self.bad_request(message, "invalid_session_id");
        if breaks_a_header(&id) || is_unsafe_name(&id) {
            return Err(wrong_id("Invalid session ID"));
        }
        let name = SavedId::new(id.as_str()).map_err(|_| wrong_id("Invalid session ID"))?;
        if id.chars().count() > LONGEST_NAME {
            return Err(wrong_id("Session ID too long"));
        }
        let prompt = match field(&body, "system_prompt") {
            Value::Null => None,
            Value::String(prompt) => Some(prompt.clone()),
            _ => {
                let message = "system_prompt must be a string";
                return Err(self.bad_request(message, "invalid_system_prompt"));
            }
        };
        let source = source_of(&body);
        let asked = self.model_for_new(&body);
        self.check_fixed(&asked)?;
        let mut config = JsonObject::default();
        if !asked.model.is_empty() || !asked.provider.is_empty() {
            config.insert("browser_model_lock", asked.lock().into());
        }
        let model = Some(asked.model).filter(|model| !model.is_empty());
        let title = Some(field(&body, "title")).filter(|title| !title.is_null());
        let title = title.map(python_text);
        let created = self
            .change(move |store| {
                let chat = NewChatOfProgram {
                    source,
                    model: model.as_deref(),
                    model_config: &config,
                    system_prompt: prompt.as_deref(),
                    title: title.as_deref(),
                };
                match store.create_new_chat(&name, &chat) {
                    Err(NoNewChat::Store(problem)) => Err(problem),
                    done => Ok(done.map(|()| name)),
                }
            })
            .await?;
        let conflict = |problem: &NoNewChat, code| {
            let message = format!("{problem}: {id}");
            self.refuse(StatusCode::CONFLICT, &message, Kind::code(code))
        };
        let name = match created {
            Ok(name) => name,
            Err(problem @ NoNewChat::Exists) => return Err(conflict(&problem, "session_exists")),
            Err(problem @ NoNewChat::Deleted) => return Err(conflict(&problem, "session_deleted")),
            Err(NoNewChat::Title(problem @ (TitleError::Taken { .. } | TitleError::OfTheBot))) => {
                return Err(self.bad_request(&problem.to_string(), "invalid_title"));
            }
            // Hermes has no answer for a title that is too long here.
            Err(_) => return Err(crash()),
        };
        let row = self.read(move |db| db.chat_record(&name)).await?;
        let row = row.ok_or_else(crash)?;
        let body = one("hermes.session", "session", (&row).into());
        Ok(saved_json(StatusCode::CREATED, &body))
    }

    /// The chat of the bot has the model and the words of its profile (`create_peer_bot_chat`).
    fn check_bot_chat(&self, body: &Map<String, Value>) -> Result<(), Refused> {
        let title = Some(field(body, "title")).filter(|title| is_python_truthy(title));
        let has_name = ["id", "session_id"]
            .iter()
            .any(|name| is_python_truthy(field(body, name)));
        if has_name || title.is_none_or(|title| strip(&python_text(title)) != BOT_CHAT) {
            return Ok(());
        }
        let is_known = |name: &str| matches!(name, "title" | "source");
        let mut others: Vec<_> = body
            .keys()
            .filter(|name| !is_known(name))
            .cloned()
            .collect();
        if others.is_empty() {
            return Ok(());
        }
        others.sort_unstable();
        let code = "bot_chat_parameters_unsupported";
        let message = format!(
            "Bot Chat creation refused: {code} ({}); the Bot Chat is created with the profile's own model and prompt",
            others.join(", ")
        );
        Err(self.bad_request(&message, code))
    }

    /// `GET /api/sessions/{session_id}`
    pub(super) async fn get_session(&self, id: &str) -> Result<Response, Refused> {
        let (_, row) = self.known(id).await?;
        let body = one("hermes.session", "session", (&row).into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// `PATCH /api/sessions/{session_id}`
    pub(super) async fn change_session(
        &self,
        id: &str,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        const FLAGS: [&str; 4] = ["pinned", "archived", "hidden", "unread"];
        let (name, before) = self.known(id).await?;
        let body = self.read_object(&mut call).await?;
        let is_known = |name: &str| FLAGS.contains(&name) || matches!(name, "title" | "end_reason");
        let mut others: Vec<_> = body
            .keys()
            .filter(|name| !is_known(name))
            .cloned()
            .collect();
        if !others.is_empty() {
            others.sort_unstable();
            let message = format!("Unsupported session fields: {}", others.join(", "));
            return Err(self.bad_request(&message, "unsupported_session_field"));
        }
        for flag in FLAGS {
            if body.get(flag).is_some_and(|value| !value.is_boolean()) {
                let message = format!("'{flag}' must be a boolean");
                return Err(self.bad_request(&message, "invalid_session_field"));
            }
        }
        if let Some(title) = body.get("title") {
            let title = Some(title).filter(|title| !title.is_null());
            self.name_session(&name, title.map_or_else(String::new, python_text))
                .await?;
        }
        let flag = |flag: &str| body.get(flag).and_then(Value::as_bool);
        let (archived, hidden) = (flag("archived"), flag("hidden"));
        let (pinned, unread) = (flag("pinned"), flag("unread"));
        let reason = Some(field(&body, "end_reason")).filter(|reason| is_python_truthy(reason));
        let reason = reason.map(python_text);
        let changed = name.clone();
        self.change(move |store| {
            if let Some(on) = archived {
                store.set_archived(&changed, on)?;
            }
            if let Some(on) = hidden {
                store.set_hidden(&changed, on)?;
            }
            // A pinned chat is not hidden, so this one is the last of the two.
            if let Some(on) = pinned {
                store.set_pinned(&changed, on)?;
            }
            if let Some(on) = unread {
                store.set_read(&changed, !on)?;
            }
            if let Some(reason) = reason {
                store.end_session(&changed, &reason)?;
            }
            Ok(())
        })
        .await?;
        let after = self.read(move |db| db.chat_record(&name)).await?;
        let row = after.unwrap_or(before);
        let body = one("hermes.session", "session", (&row).into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// Gives a title to a chat. An empty one takes the old title away.
    async fn name_session(&self, id: &SavedId, title: String) -> Result<(), Refused> {
        let id = id.clone();
        let named = self.change(move |store| {
            let named = clean_title(&title).and_then(|title| match title {
                Some(title) => store.set_title(&id, &title),
                None => store.clear_title(&id),
            });
            match named {
                Err(TitleError::Store(problem)) => Err(problem),
                named => Ok(named),
            }
        });
        match named.await? {
            Ok(_) => Ok(()),
            Err(problem) => Err(self.bad_request(&problem.to_string(), "invalid_title")),
        }
    }

    /// `DELETE /api/sessions/{session_id}`
    pub(super) async fn delete_session(&self, id: &str) -> Result<Response, Refused> {
        let (name, _) = self.known(id).await?;
        let asked = name.clone();
        let files = native_inputs_store(self.gateway.home.path());
        let files = std::path::absolute(&files).unwrap_or(files);
        let files = files.to_string_lossy().into_owned();
        let removed = self.change(move |store| match store.delete_chat(&name, &files) {
            Err(NoRemoval::Store(problem)) => Err(problem),
            removed => Ok(removed),
        });
        let removed = match removed.await? {
            Ok(removed) => removed,
            Err(problem @ NoRemoval::InUse(_)) => return Err(self.in_use(&problem)),
            // In Hermes, the running turn holds the lease of the chat.
            Err(NoRemoval::Busy) if self.is_working(&asked).await? => {
                return Err(self.in_use(&NoRemoval::InUse(asked)));
            }
            Err(problem) => return Err(crash_by(problem.to_string())),
        };
        removed::after_removal(&self.gateway, &removed)
            .await
            .map_err(crash_by)?;
        let mut body = one("hermes.session.deleted", "id", id.into());
        body.insert("deleted", (!removed.is_empty()).into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// Whether a turn of this chat runs now.
    async fn is_working(&self, id: &SavedId) -> Result<bool, Refused> {
        let asked = id.clone();
        let owner = self.read(move |db| db.logical_owner(&asked)).await?;
        let names = [id.as_str(), owner.as_str()];
        let mut sessions = names
            .into_iter()
            .filter_map(|name| self.gateway.any_session(&name.to_owned().into()));
        Ok(sessions.any(|session| session.running_for().is_some()))
    }

    fn in_use(&self, problem: &NoRemoval) -> Refused {
        let kind = Kind::code("session_active_turn");
        self.refuse(StatusCode::CONFLICT, &problem.to_string(), kind)
    }

    /// The live part of a chat of a path.
    async fn live_part_of(&self, id: &str) -> Result<SavedId, Refused> {
        let (name, _) = self.known(id).await?;
        self.read(move |db| db.resume_target(&name)).await
    }

    /// `GET /api/sessions/{session_id}/messages`
    pub(super) async fn session_messages(
        &self,
        id: &str,
        call: ApiCall,
    ) -> Result<Response, Refused> {
        let live = self.live_part_of(id).await?;
        let wrong = |message: &str| self.bad_request(message, "invalid_pagination");
        let order = call.query("order");
        if !matches!(order.as_deref(), None | Some("oldest" | "latest")) {
            return Err(wrong("order must be one of: oldest, latest"));
        }
        let number = |text: String| {
            let number = python_int(&text).filter(|number| *number >= 0);
            number.map(|number| i64::try_from(number).unwrap_or(i64::MAX))
        };
        let offset = call.query("offset").map_or(Some(0), number);
        let wanted = call.query("limit").map(number);
        let (Some(offset), None | Some(Some(_))) = (offset, wanted) else {
            return Err(wrong("limit and offset must be non-negative integers"));
        };
        let limit = wanted.flatten();
        let preview = call.query("tool_preview_chars");
        let preview = preview.filter(|preview| !preview.is_empty());
        let preview = preview.map(|preview| {
            let count = python_int(&preview).and_then(|count| u32::try_from(count).ok());
            count.filter(|count| (1..=LONGEST_PREVIEW).contains(count))
        });
        if preview == Some(None) {
            return Err(wrong(
                "tool_preview_chars must be an integer between 1 and 65536",
            ));
        }
        let with_archived = flag_in(&call, "include_compacted");
        let before = match call.query("before_cursor") {
            None => None,
            Some(_) if order.as_deref() == Some("oldest") => {
                return Err(wrong("before_cursor is incompatible with order=oldest"));
            }
            Some(_) if offset > 0 => {
                return Err(wrong("before_cursor is incompatible with offset"));
            }
            Some(text) => {
                let cursor =
                    PageCursor::from_text(&text).map_err(|problem| wrong(&problem.to_string()))?;
                if !cursor.is_for(with_archived) {
                    return Err(wrong("before_cursor view does not match include_compacted"));
                }
                Some(cursor)
            }
        };
        let is_latest = order.as_deref() == Some("latest")
            || before.is_some()
            || (order.is_none() && limit.is_none());
        let limit = limit.map_or(MOST_MESSAGES, |limit| {
            usize::try_from(limit)
                .unwrap_or(MOST_MESSAGES)
                .min(MOST_MESSAGES)
        });
        if with_archived {
            let asked = live.clone();
            if self.read(move |db| db.lacks_order(&asked)).await? {
                let asked = live.clone();
                self.change(move |store| store.order_messages(&asked))
                    .await?;
            }
        }
        let request = PageRequest {
            with_archived,
            limit,
            offset: usize::try_from(offset).unwrap_or(usize::MAX),
            is_latest,
            before,
            preview: preview.flatten(),
        };
        let asked = live.clone();
        let page = self
            .read(move |db| db.message_page(&asked, &request))
            .await?;
        let page =
            page.ok_or_else(|| wrong("before_cursor does not belong to this session lineage"))?;
        let order = order.unwrap_or_else(|| if is_latest { "latest" } else { "oldest" }.to_owned());
        let mut place = json!({
            "limit": limit, "offset": offset, "order": order, "returned": page.messages.len(),
        });
        if is_latest {
            place["has_more"] = page.has_more.into();
            place["next_cursor"] = page.next.map(|next| next.to_text()).into();
        }
        let mut body = one("list", "session_id", live.as_str().into());
        body.insert("data", page.messages.iter().map(Json::from).collect());
        body.insert("pagination", place.into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// `GET /api/sessions/{session_id}/messages/{message_id}`
    pub(super) async fn session_message(
        &self,
        id: &str,
        message: &str,
    ) -> Result<Response, Refused> {
        let missing = || {
            let kind = Kind::code("message_not_found");
            self.refuse(StatusCode::NOT_FOUND, "Message not found", kind)
        };
        let row = python_int(message).filter(|row| *row >= 1);
        let row = row.ok_or_else(missing)?;
        let live = self.live_part_of(id).await?;
        let row = MessageId::new(i64::try_from(row).map_err(|_| crash())?);
        let asked = live.clone();
        let found = self
            .read(move |db| db.displayed_message(&asked, row))
            .await?;
        let found = found.ok_or_else(missing)?;
        let mut body = one("hermes.message", "session_id", live.as_str().into());
        body.insert("data", (&found).into());
        Ok(saved_json(StatusCode::OK, &body))
    }

    /// `POST /api/sessions/{session_id}/fork`
    pub(super) async fn fork_session(
        &self,
        id: &str,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        let name = SavedId::new(id).map_err(|_| self.no_session(id))?;
        let asked = name.clone();
        let source = self
            .read(move |db| Ok((db.session(&asked)?, db.title(&asked)?)))
            .await?;
        let (Some(source), title_of_source) = source else {
            return Err(self.no_session(id));
        };
        let body = self.read_object(&mut call).await?;
        let fork = name_of_new(&body);
        let wrong_id = || self.bad_request("Invalid session ID", "invalid_session_id");
        if breaks_a_header(&fork) {
            return Err(wrong_id());
        }
        let fork = SavedId::new(fork).map_err(|_| wrong_id())?;
        let asked = fork.clone();
        if self.read(move |db| db.chat_record(&asked)).await?.is_some() {
            let message = format!("Session already exists: {fork}");
            let kind = Kind::code("session_exists");
            return Err(self.refuse(StatusCode::CONFLICT, &message, kind));
        }
        let chat = NewSession {
            id: fork.clone(),
            source: Source::new("api_server").map_err(|_| crash())?,
            details: SessionDetails {
                model: source.details.model,
                system_prompt: source.details.system_prompt,
                ..SessionDetails::default()
            },
            model_config: JsonObject::default(),
            parent: Some(SessionParent {
                id: name.clone(),
                kind: SessionLineageKind::Branch,
            }),
        };
        let new = fork.clone();
        self.change(move |store| {
            // The new chat comes first, so that a failure does not end the old one.
            store.create_session(&chat)?;
            store.end_session(&name, "branched")?;
            store.copy_messages(&name, &new)
        })
        .await?;
        let title = match field(&body, "title") {
            Value::Null => {
                let base = title_of_source.filter(|title| !title.is_empty());
                let base = base.unwrap_or_else(|| "fork".to_owned());
                let asked = base.clone();
                let next = self.gateway.storage.read(move |db| db.next_title(&asked));
                next.await.unwrap_or_else(|_| format!("{base} fork"))
            }
            title => python_text(title),
        };
        self.name_session(&fork, title).await?;
        let asked = fork.clone();
        let row = self.read(move |db| db.chat_record(&asked)).await?;
        let row = row.map_or_else(
            || Json::from(json!({"id": fork.as_str(), "parent_session_id": id})),
            |row| (&row).into(),
        );
        let body = one("hermes.session", "session", row);
        Ok(saved_json(StatusCode::CREATED, &body))
    }
}
