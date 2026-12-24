//! Sends a post without a bot, for example from a timed job.

use std::path::Path;

use serde_json::{Value, json};

use super::{own, seconds, server_of};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{first_letters, is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

pub(in crate::gateway) const RULES: &[Rule] = &[flow!(
    "plugins.platforms.mattermost.adapter:_standalone_send",
    |call, chat_id: Value, message: Value, thread_id: Value, media_files: Option<Vec<Value>>| async {
        let config = Live::argument(call, "pconfig");
        let (server, token) = server_of(&config).await?;
        let (server, token) = (
            server.trim_end_matches('/').to_owned(),
            strip(&token).to_owned(),
        );
        if server.is_empty() || token.is_empty() {
            let text =
                "Mattermost standalone send: MATTERMOST_URL and MATTERMOST_TOKEN must both be set";
            return own(&config, "send_error").call::<Value>("", [text]).await;
        }
        let base = |name: &str| config.other(&format!("gateway.platforms.base:{name}"));
        let named = json!({"platform_env_var": "MATTERMOST_PROXY"});
        let proxy: Value = base("resolve_proxy_url").call_named("", (), named).await?;
        let mut post = json!({"channel_id": chat_id, "message": message});
        if is_true(&thread_id) {
            post["root_id"] = thread_id;
        }
        let send = Send {
            near: &config,
            server,
            token,
            chat: chat_id,
            proxy: &proxy,
        };
        let error = match except(send.all(post, media_files.unwrap_or_default()).await)? {
            Ok(Ok(id)) => {
                let chat = send.chat;
                return Ok(json!({
                    "success": true, "platform": "mattermost", "chat_id": chat, "message_id": id,
                }));
            }
            Ok(Err(text)) => return own(&config, "send_error").call("", [text]).await,
            Err(error) => error,
        };
        // The text of an error can hold the password of the proxy.
        let describe = base("describe_proxy_error");
        let text: Option<String> = describe.call("", (json!(error), &proxy)).await?;
        let text = text.filter(|text| !text.is_empty());
        let text = text.unwrap_or_else(|| error.text());
        let is_network = is_a(&config, &error, &["aiohttp:ClientError"]).await?;
        let place = if is_network { " (network)" } else { "" };
        let text = format!("Mattermost send failed{place}: {text}");
        own(&config, "send_error").call("", [text]).await
    }
)];

/// The most letters of an error of the server.
const LONGEST: usize = 400;

/// A post without a bot.
struct Send<'a, 'b> {
    near: &'a Live<'b>,
    server: String,
    token: String,
    chat: Value,
    proxy: &'a Value,
}

/// The value, or the words of the server for its problem.
type Said<T> = Result<T, String>;

impl Send<'_, '_> {
    /// Gives the files to the server, and then posts. The answer has the id of the post.
    async fn all(&self, mut post: Value, files: Vec<Value>) -> Step<Said<Value>> {
        let near = self.near;
        let settings = near.other("gateway.platforms.base:proxy_kwargs_for_aiohttp");
        let settings = settings.part_of("", [self.proxy]).await?;
        let (mut session, request): (Value, Value) =
            (settings.value(0).await?, settings.value(1).await?);
        session["timeout"] = seconds(60);
        let scope = near
            .other("aiohttp:ClientSession")
            .open("", (), session)
            .await?;
        let session = scope.object()?;
        let work = async {
            let mut ids = Vec::new();
            for file in files {
                let path = file.get("path").unwrap_or(&file);
                if !is_true(path) || !Path::new(&str_of(path)).exists() {
                    continue;
                }
                match self.give(&session, &str_of(path), &request).await? {
                    Ok(more) => ids.extend(more),
                    Err(problem) => return Ok(Err(problem)),
                }
            }
            if !ids.is_empty() {
                post["file_ids"] = json!(ids);
            }
            let mut named = request.clone();
            named["headers"] = self.headers();
            named["headers"]["Content-Type"] = json!("application/json");
            named["json"] = post;
            let answer = self.post(&session, "posts", named).await?;
            Ok(match answer {
                Ok(answer) => Ok(answer.get("id").cloned().unwrap_or_default()),
                Err((status, text)) => Err(format!("Mattermost API error ({status}): {text}")),
            })
        };
        let done: Step<_> = work.await;
        scope.leave(done).await
    }

    fn headers(&self) -> Value {
        json!({"Authorization": format!("Bearer {}", self.token)})
    }

    /// Gives a file to the server. The answer has its ids.
    async fn give(
        &self,
        session: &Live<'_>,
        path: &str,
        request: &Value,
    ) -> Step<Said<Vec<Value>>> {
        let form = self.near.other("aiohttp:FormData").part_of("", ()).await?;
        form.call::<Value>("add_field", ("channel_id", &self.chat))
            .await?;
        let file = self.near.other("pathlib:Path").part_of("", [path]).await?;
        let read = own(self.near, "asyncio.to_thread");
        let bytes = read.part_of("", [file.part("read_bytes").await?]).await?;
        let name = Path::new(path).file_name().unwrap_or_default();
        let about = json!({"filename": name.to_string_lossy()});
        form.call_named::<Value>("add_field", ("files", bytes), about)
            .await?;
        let mut named = request.clone();
        named["data"] = json!(form);
        named["headers"] = self.headers();
        Ok(match self.post(session, "files", named).await? {
            Ok(answer) => {
                let files = answer.get("file_infos").and_then(Value::as_array);
                let ids = files
                    .into_iter()
                    .flatten()
                    .filter_map(|file| file.get("id"));
                Ok(ids.filter(|id| is_true(id)).cloned().collect())
            }
            Err((status, text)) => Err(format!("Mattermost file upload failed ({status}): {text}")),
        })
    }

    /// One request. A problem has the number and the text of the server.
    async fn post(
        &self,
        session: &Live<'_>,
        path: &str,
        named: Value,
    ) -> Step<Result<Value, (i64, String)>> {
        let url = format!("{}/api/v4/{path}", self.server);
        let scope = session.open("post", [url], named).await?;
        let answer = scope.object()?;
        let read = async {
            let status: i64 = answer.field("status").await?;
            if matches!(status, 200 | 201) {
                return answer.call::<Value>("json", ()).await.map(Ok);
            }
            let text = str_of(&answer.call::<Value>("text", ()).await?);
            Ok::<_, HermesError>(Err((status, first_letters(&text, LONGEST).to_owned())))
        };
        scope.leave(read.await).await
    }
}
