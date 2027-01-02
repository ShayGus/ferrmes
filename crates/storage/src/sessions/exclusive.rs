//! A chat that a program makes with a name of its own. It must be a new one.

use ferrmes_types::{Json, JsonObject, SessionId, Timestamp};

use super::{
    RETIRED_PREFIX,
    titles::{TitleError, clean_title, free},
};
use crate::{Store, StoreError, hermes_format::json::object_if_any, schema::meta};

#[derive(Clone, Copy, Debug)]
pub struct NewChatOfProgram<'a> {
    pub source: &'a str,
    pub model: Option<&'a str>,
    pub model_config: &'a JsonObject,
    pub system_prompt: Option<&'a str>,
    pub title: Option<&'a str>,
}

/// Why a program cannot have the chat.
#[derive(Debug, thiserror::Error)]
pub enum NoNewChat {
    #[error("Session already exists")]
    Exists,
    #[error("Session was deleted; its id cannot be reused")]
    Deleted,
    #[error("{0}")]
    Title(TitleError),
    #[error("{0}")]
    Store(#[from] StoreError),
}

impl Store {
    /// Hermes: `create_exclusive` in `persistence/sqlite/conversation/sessions.py`.
    ///
    /// # Errors
    ///
    /// If there is or was a chat with this id, if another chat has the title, or if the file does not work.
    pub fn create_new_chat(
        &mut self,
        id: &SessionId,
        chat: &NewChatOfProgram<'_>,
    ) -> Result<(), NoNewChat> {
        let refusal = self.write(|tx| {
            let exists = tx
                .prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
                .exists([id.as_str()])?;
            if exists {
                return Ok(Some(NoNewChat::Exists));
            }
            if meta::has(tx, &format!("{RETIRED_PREFIX}{id}"))? {
                return Ok(Some(NoNewChat::Deleted));
            }
            let title = match chat.title.map(clean_title).transpose() {
                Ok(title) => title.flatten(),
                Err(error) => return Ok(Some(NoNewChat::Title(error))),
            };
            if let Some(title) = &title
                && let Some(holder) = free(tx, id, title)?
            {
                let title = title.clone();
                return Ok(Some(NoNewChat::Title(TitleError::Taken { title, holder })));
            }
            let config = object_if_any(chat.model_config);
            tx.prepare_cached(
                "INSERT INTO sessions (id, source, model, model_config, system_prompt, started_at, title)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )?
            .execute((
                id.as_str(),
                chat.source,
                chat.model,
                config.as_ref().map(Json::as_str),
                chat.system_prompt,
                Timestamp::now().as_secs_f64(),
                title,
            ))?;
            Ok(None)
        })?;
        refusal.map_or(Ok(()), Err)
    }
}
