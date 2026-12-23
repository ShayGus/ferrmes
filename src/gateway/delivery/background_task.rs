//! The work of `/bg`: another agent does it, and its answer comes into the same chat.

use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    media::{PICTURES, VIDEOS, ending},
    objects::{shown, translated},
    python_text::{len, rstrip, words},
    values::is_true,
};
use crate::gateway::{
    python::first_letters,
    rules::{Rule, live::Live, values::Tuple},
};

const RUN: &str =
    "gateway.run_background:GatewayBackgroundMixin._run_background_task_inner.<locals>.run_sync";
const PREVIEW: usize = 60;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_background:_bg_prompt_preview",
        &[],
        |_call, prompt: Value, limit: usize| preview(&prompt, limit)
    ),
    flow!(
        "gateway.run_background:GatewayBackgroundMixin._run_background_task",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let args = [
                "prompt",
                "source",
                "task_id",
                "event_message_id",
                "media_urls",
                "media_types",
            ];
            let args = args.map(|name| this.given(name));
            let work = this.run("_run_background_task_inner", args);
            this.within("_profile_scope_for_source", [this.given("source")], work)
                .await
        }
    ),
    flow!(
        "gateway.run_background:GatewayBackgroundMixin._run_background_task_inner",
        &[],
        |call, prompt: String, task_id: Value| async {
            let this = Live::argument(call, "self");
            let source = this.given("source");
            let Some(adapter) = this.make("_delivery_adapter_for", [&source]).await? else {
                let app = source.part("platform").await?;
                let app: String = this.function("builtins:str", [app]).await?;
                let task = shown(&task_id);
                tracing::warn!("No adapter for platform {app} in background task {task}");
                return Ok(());
            };
            let args = (&source, this.given("event_message_id"));
            let metadata = this.make("_thread_metadata_for_source", args).await?;
            let copies = this.other("contextlib:ExitStack").part_of("", ()).await?;
            let task = Task {
                chat: source.part("chat_id").await?,
                this,
                source,
                adapter,
                metadata,
                prompt,
                id: task_id,
            };
            let mut done = caught(task.run(&copies).await);
            if let Ok(Err(_)) = done {
                tracing::error!("Background task {} failed", shown(&task.id));
                done = caught(task.warn().await);
            }
            copies.run("close", ()).await?;
            done.map(drop)
        }
    ),
    inner!(RUN, &[], |call, prompt: Value, task_id: Value| async {
        let this = Live::argument(call, "self");
        // `/bg` can make the first agent of the gateway, before any turn.
        let engage = this.other("gateway.session_context:engage_session_context");
        engage.run("", ()).await?;
        // The chat of this task ends with its answer, so nothing can come into it later.
        let end = this.other("gateway.session_context:declare_stateless_channel");
        end.run("", ()).await?;
        let backup = this.make("_refresh_fallback_model", ()).await?;
        let backup = json!({ "fallback_model": backup });
        let agent = this.given("make").part_of_named("", (), backup).await?;
        for (field, method) in [
            ("daybreak_surface", "_daybreak_surface"),
            ("daybreak", "_load_daybreak"),
        ] {
            let is_on: Value = this.call(method, [this.given("source")]).await?;
            agent.set(field, is_on == Value::Bool(true)).await?;
        }
        let message = json!({"user_message": prompt, "task_id": task_id});
        let done = agent.make_named("run_conversation", (), message).await;
        this.run("_cleanup_agent_resources", [&agent]).await?;
        done
    }),
];

/// The start of the request in one line, for the message that it failed.
fn preview(prompt: &Value, limit: usize) -> String {
    let text = Some(prompt).filter(|prompt| is_true(prompt));
    let text = text.map_or_else(String::new, shown);
    let text = words(&text).collect::<Vec<_>>().join(" ");
    if len(&text) <= limit {
        return text;
    }
    format!("{}…", rstrip(first_letters(&text, limit.saturating_sub(1))))
}

struct Task<'a> {
    this: Live<'a>,
    source: Live<'a>,
    chat: Live<'a>,
    adapter: Live<'a>,
    metadata: Option<Live<'a>>,
    prompt: String,
    id: Value,
}

impl<'a> Task<'a> {
    async fn run(&self, copies: &Live<'a>) -> Result<()> {
        let this = &self.this;
        let settings = this
            .other("gateway.run:_load_gateway_config")
            .part_of("", ())
            .await?;
        let about = json!({"source": self.source, "user_config": settings});
        let runtime = this
            .part_of_named("_resolve_session_agent_runtime", (), about)
            .await?;
        let (Some(model), Some(runtime)) = (runtime.item(0).await?, runtime.item(1).await?) else {
            return Ok(());
        };
        let key: Value = runtime.call("get", ["api_key"]).await?;
        if !is_true(&key) {
            let text = translated(this, "gateway.background.no_credentials", json!({})).await?;
            let about = json!({ "metadata": self.metadata });
            return self
                .adapter
                .run_named("send", (&self.chat, text), about)
                .await;
        }
        let make = self.agent(&settings, &model, &runtime).await?;
        let known = json!({
            "self": this, "make": make, "source": self.source, "task_id": self.id,
            "prompt": self.with_pictures().await?,
        });
        let work = this.callback(RUN, known, &[]).await?;
        let result = this.make("_run_in_executor_with_context", [work]).await?;
        let answer = self.answer(result.as_ref()).await?;
        self.send(answer, copies).await
    }

    /// A function that makes the agent, with all its settings.
    async fn agent(
        &self,
        settings: &Live<'a>,
        model: &Live<'a>,
        runtime: &Live<'a>,
    ) -> Result<Live<'a>> {
        let this = &self.this;
        let source = &self.source;
        let app = this.other("gateway.run:_platform_config_key");
        let app: Value = app.call("", [source.part("platform").await?]).await?;
        let tools = this
            .part_of("_resolve_turn_toolsets", (settings, source, &app))
            .await?;
        let routing = this.part("_provider_routing").await?;
        let turns: Value = this
            .function("gateway.run:_current_max_iterations", ())
            .await?;
        let about = json!({"source": source, "model": model});
        let thinking = "_resolve_session_reasoning_config";
        let thinking = this.make_named(thinking, (), about).await?;
        this.set("_reasoning_config", &thinking).await?;
        let about = json!({ "source": source });
        let tier: Value = this
            .call_named("_resolve_session_service_tier", (), about)
            .await?;
        let args = (&self.prompt, model, runtime);
        let route = "_resolve_turn_agent_config";
        let route = this
            .part_of_named(route, args, json!({ "tier": tier }))
            .await?;
        let from = async |map: &Live<'a>, name: &str| map.make("get", [name]).await;

        let mut about = Map::new();
        about.insert(
            "model".to_owned(),
            json!(route.make("__getitem__", ["model"]).await?),
        );
        let runtime = route.part_of("__getitem__", ["runtime"]).await?;
        let saves = this.other("gateway.run:_checkpoint_agent_kwargs");
        let saves = saves.part_of("", [settings]).await?;
        for part in [runtime, saves] {
            for pair in part.part_of("items", ()).await?.items().await? {
                about.insert(pair.value(0).await?, json!(pair.item(1).await?));
            }
        }
        for (name, field) in [
            ("providers_allowed", "only"),
            ("providers_ignored", "ignore"),
            ("providers_order", "order"),
            ("provider_sort", "sort"),
            ("provider_data_collection", "data_collection"),
        ] {
            about.insert(name.to_owned(), json!(from(&routing, field).await?));
        }
        for name in ["service_tier", "request_overrides"] {
            about.insert(name.to_owned(), json!(from(&route, name).await?));
        }
        for name in [
            "user_id",
            "user_id_alt",
            "user_name",
            "chat_id",
            "chat_name",
            "chat_type",
            "thread_id",
        ] {
            about.insert(name.to_owned(), json!(source.child(name).await?));
        }
        let strict: Value = routing.call("get", ("require_parameters", false)).await?;
        let more = json!({
            "max_iterations": turns, "quiet_mode": true, "verbose_logging": false,
            "enabled_toolsets": tools.item(0).await?, "disabled_toolsets": tools.item(1).await?,
            "reasoning_config": thinking, "provider_require_parameters": strict,
            "session_id": self.id, "platform": app, "side_agent": true,
            "persistence": this.child("persistence").await?,
        });
        about.extend(more.as_object().cloned().unwrap_or_default());
        let later = this.other("functools:partial");
        later
            .part_of_named("", [this.other("run_agent:AIAgent")], about.into())
            .await
    }

    /// The request with a text about each picture that came with it.
    async fn with_pictures(&self) -> Result<Value> {
        let list = async |name: &str| {
            let list: Option<Vec<Value>> = self.this.given(name).field("").await?;
            Result::<_>::Ok(list.unwrap_or_default())
        };
        let kinds = list("media_types").await?;
        let is_picture = |place: usize| {
            let kind = kinds.get(place).and_then(Value::as_str);
            kind.is_some_and(|kind| kind.starts_with("image/"))
        };
        let pictures = list("media_urls").await?.into_iter().enumerate();
        let pictures = pictures.filter(|(place, _)| is_picture(*place));
        let pictures: Vec<_> = pictures.map(|(_, path)| path).collect();
        if pictures.is_empty() {
            return Ok(json!(self.prompt));
        }
        let args = (&self.prompt, pictures);
        let text = self.this.call("_enrich_message_with_vision", args).await;
        Ok(caught(text)?.unwrap_or_else(|error| {
            let error = error.text();
            tracing::warn!("Background task vision enrichment failed: {error}");
            json!(self.prompt)
        }))
    }

    async fn answer(&self, result: Option<&Live<'a>>) -> Result<Value> {
        let Some(result) = result else {
            return Ok("".into());
        };
        if !result.is_true().await? {
            return Ok("".into());
        }
        let mut answer: Value = result.call("get", ("final_response", "")).await?;
        if !is_true(&answer) {
            let error: Value = result.call("get", ["error"]).await?;
            if !is_true(&error) {
                return Ok("".into());
            }
            let about = json!({ "error": error });
            answer = translated(result, "gateway.shared.error_prefix", about)
                .await?
                .into();
        }
        let messages = result.make("get", ("messages", json!([]))).await?;
        let repair = "gateway.run_background:repair_explicit_computer_use_media_paths";
        result.function(repair, (answer, messages)).await
    }

    async fn send(&self, answer: Value, copies: &Live<'a>) -> Result<()> {
        let adapter = &self.adapter;
        let dots = if len(&self.prompt) > PREVIEW {
            "..."
        } else {
            ""
        };
        let start = first_letters(&self.prompt, PREVIEW);
        let about = json!({ "preview": format!("{start}{dots}") });
        let head = translated(adapter, "gateway.background.complete_header", about).await?;
        let mut text = Value::Null;
        let mut pictures: Vec<Tuple<(Value, Value)>> = Vec::new();
        let mut files: Vec<Tuple<(String, Value)>> = Vec::new();
        if is_true(&answer) {
            let found = adapter.part_of("extract_media", [answer]).await?;
            let base = adapter.other("gateway.run_background:BasePlatformAdapter");
            let allowed = "filter_media_delivery_paths";
            let allowed = base.part_of(allowed, [found.item(0).await?]).await?;
            let copy = "gateway.platforms.docker_media_paths:stage_docker_media";
            let copy = adapter
                .other(copy)
                .part_of("", (allowed, json!([]), copies))
                .await?;
            files = copy.value(0).await?;
            let found = adapter
                .part_of("extract_images", [found.item(1).await?])
                .await?;
            (pictures, text) = (found.value(0).await?, found.value(1).await?);
        }
        let message = |text: &str| {
            json!({
                "chat_id": self.chat, "content": format!("{head}{text}"),
                "metadata": self.metadata,
            })
        };
        if is_true(&text) {
            adapter
                .run_named("send", (), message(&shown(&text)))
                .await?;
        } else if pictures.is_empty() && files.is_empty() {
            let nothing = "gateway.background.no_response";
            let nothing = translated(adapter, nothing, json!({})).await?;
            adapter.run_named("send", (), message(&nothing)).await?;
        }
        for Tuple {
            items: (address, about),
        } in pictures
        {
            let picture = json!({
                "chat_id": self.chat, "image_url": address, "caption": about,
                "metadata": self.metadata,
            });
            caught(adapter.run_named("send_image", (), picture).await)?.ok();
        }
        for Tuple {
            items: (path, is_voice),
        } in files
        {
            caught(self.send_file(&path, &is_voice).await)?.ok();
        }
        Ok(())
    }

    async fn send_file(&self, path: &str, is_voice: &Value) -> Result<()> {
        let kind = ending(path);
        let check = "gateway.platforms.base:should_send_media_as_audio";
        let app = self.source.part("platform").await?;
        let mut file = json!({"chat_id": self.chat, "metadata": self.metadata});
        let is_audio = self.adapter.function(check, (app, &kind, is_voice)).await?;
        let (method, name) = if is_audio {
            file["is_voice"] = is_voice.clone();
            ("send_voice", "audio_path")
        } else if VIDEOS.contains(&kind.as_str()) {
            ("send_video", "video_path")
        } else if PICTURES.contains(&kind.as_str()) {
            ("send_image_file", "image_path")
        } else {
            ("send_document", "file_path")
        };
        file[name] = path.into();
        self.adapter.run_named(method, (), file).await
    }

    /// Says in the chat that the task failed, if the user wants such messages.
    async fn warn(&self) -> Result<()> {
        let may = self
            .this
            .other("gateway.bot_peer_notices:automatic_notices_allowed");
        if !may.says("", [&self.source]).await? {
            return Ok(());
        }
        let start = preview(&json!(self.prompt), PREVIEW);
        let about = json!({ "preview": start });
        let text = translated(&self.this, "gateway.background.failed", about).await?;
        let about = json!({
            "metadata": self.metadata, "logical_platform": self.source.part("platform").await?,
        });
        self.adapter
            .run_named("emit_warning", (&self.chat, text), about)
            .await
    }
}
