//! Speaks an answer while the model writes it. The text goes to the speech engine one sentence at a time.
//!
//! The model writes in its own thread and must not wait, so the sentences go through a queue. When nobody heard
//! anything yet and something fails, the gateway speaks the whole answer at the end. When somebody heard a part, the
//! answer must not start again.

use serde_json::{Value, json};

use crate::gateway::{
    delivery::{Result, caught, objects::shown, python_text::strip, values::is_true},
    rules::{HermesError, Rule, live::Live},
};

/// The marks in the queue for a stop at once, and for the end of the text.
const STOP: &str = "gateway.streaming_tts_consumer:_ABORT";
const END: &str = "gateway.streaming_tts_consumer:_DONE";
/// The chat app does not take live sound.
const DECLINED: &str = "gateway.streaming_tts_consumer:_HandleDeclined";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.__init__",
        &[],
        |call| async { set_up(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._streamer_format",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let class = this.other("gateway.streaming_tts_consumer:AudioFormat");
            let engine = this.child("_streamer").await?;
            let mut about = json!({});
            for name in ["sample_rate", "channels", "sample_width"] {
                let own: Option<Value> = match &engine {
                    Some(engine) => engine.known_field(name).await?,
                    None => None,
                };
                let number = match own {
                    Some(number) => number,
                    None => class.field(name).await?,
                };
                about[name] = this.function("builtins:int", [number]).await?;
            }
            class.part_of_named("", (), about).await
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._enqueue_clauses",
        &[],
        |call, clauses: Vec<Value>, full_msg: String, log_errors: bool| async {
            let this = Live::argument(call, "self");
            queue_up(&this, &clauses, &full_msg, log_errors).await
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.on_delta",
        &["_aborted", "_finished", "active"],
        |call| async {
            let this = Live::argument(call, "self");
            let is_on = |name: &str| call.need(name).is_some_and(|on: Value| is_true(&on));
            if is_on("_aborted") || is_on("_finished") || !is_on("active") {
                return Ok(());
            }
            let sentences: Vec<Value> = match Live::optional(call, "text") {
                Some(text) => this.call("_chunker.feed", [text]).await?,
                None => this.call("_chunker.flush", ()).await?,
            };
            let text = "streaming TTS queue full, dropping clause";
            queue_up(&this, &sentences, text, true).await
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.finish",
        &["_aborted", "_finished", "active"],
        |call| async {
            let this = Live::argument(call, "self");
            let is_on = |name: &str| call.need(name).is_some_and(|on: Value| is_true(&on));
            if is_on("_finished") {
                return Ok(());
            }
            this.set("_finished", true).await?;
            if is_on("_aborted") || !is_on("active") {
                return Ok(());
            }
            let rest: Vec<Value> = this.call("_chunker.flush", ()).await?;
            let text = "streaming TTS queue full while flushing tail";
            queue_up(&this, &rest, text, false).await?;
            // Without this mark the other side waits forever, so it takes the place of a sentence.
            while !put(&this, this.other(END), true).await? {}
            Ok(())
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._put_sentinel",
        &[],
        |call, mark_dropped: bool| async {
            let this = Live::argument(call, "self");
            match this
                .run("_queue.put_nowait", [this.given("sentinel")])
                .await
            {
                Err(error) if error.class_name() == "Full" => {}
                done => return done.map(|()| true),
            }
            match this.run("_queue.get_nowait", ()).await {
                Err(error) if error.class_name() == "Empty" => return Ok(!mark_dropped),
                done => done?,
            }
            if mark_dropped {
                this.set("_dropped", true).await?;
            }
            Ok(false)
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.start",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if let Some(task) = this.child("_task").await? {
                return Ok(Some(task));
            }
            let work = this.later("_run", ()).await?;
            let task = this.later("_loop.create_task", [work]).await?;
            this.set("_task", &task).await?;
            Ok(task)
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._settle",
        &["_handle.audible", "_dropped", "_partial"],
        |call, failed: bool| async {
            let this = Live::argument(call, "self");
            let is_on = |name: &str| call.need(name).is_some_and(|on: Value| is_true(&on));
            let (is_heard, is_bad) = (is_on("_handle.audible"), failed || is_on("_dropped"));
            this.set("_completed", is_heard && !is_bad).await?;
            this.set("_partial", is_on("_partial") || (is_heard && is_bad))
                .await?;
            this.set("_suppress_whole_file", is_heard).await
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._open_handle",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if this.child("_streamer").await?.is_some() {
                let format = this.part_of("_streamer_format", ()).await?;
                this.set("_audio_format", format).await?;
            }
            let place = (
                this.child("_chat_id").await?,
                this.child("_audio_format").await?,
            );
            let topic = json!({ "metadata": this.child("_metadata").await? });
            let open = this.make_named("_adapter.begin_streaming_tts", place, topic);
            let stream = caught(open.await)?.unwrap_or_else(|error| {
                let error = error.text();
                tracing::debug!("begin_streaming_tts failed: {error}");
                None
            });
            this.set("_handle", &stream).await?;
            Ok(stream.is_some())
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._run",
        &[],
        |call| async { run(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._synthesise_and_write",
        &[],
        |call| async { speak(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer._safe_abort",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let Some(stream) = this.child("_handle").await? else {
                return Ok(());
            };
            let why = json!({ "error": this.given("reason") });
            let done = this
                .run_named("_adapter.abort_streaming_tts", [stream], why)
                .await;
            if let Some(stream) = this.child("_handle").await? {
                stream.set("aborted", true).await?;
            }
            caught(done)?.ok();
            Ok(())
        }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.abort",
        &[],
        |call| async { stop(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.wait_complete",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if let Some(task) = this.child("_task").await? {
                let task = this.other("asyncio:shield").later("", [task]).await?;
                let time = json!({ "timeout": this.given("timeout") });
                let wait = this.other("asyncio:wait_for");
                // Here a cancel also ends only the wait.
                wait.run_named("", [task], time).await.ok();
            }
            this.field::<Value>("_completed").await
        }
    ),
];

/// Puts sentences into the queue. It never waits: a full queue loses the rest of them.
async fn queue_up(
    this: &Live<'_>,
    sentences: &[Value],
    when_full: &str,
    logs_errors: bool,
) -> Result<()> {
    for sentence in sentences {
        match caught(this.run("_queue.put_nowait", [sentence]).await)? {
            Ok(()) => continue,
            Err(error) if error.class_name() == "Full" => {
                this.set("_dropped", true).await?;
                tracing::debug!("{when_full}");
            }
            Err(_) if logs_errors => tracing::debug!("streaming TTS on_delta error"),
            Err(_) => {}
        }
        break;
    }
    Ok(())
}

async fn set_up(this: &Live<'_>) -> Result<()> {
    for name in ["adapter", "chat_id", "loop", "metadata"] {
        this.set(&format!("_{name}"), this.given(name)).await?;
    }
    let settings = this.given("tts_config");
    let engine = this.other("speech.synthesis.streaming:resolve_streaming_provider");
    // Without an engine that can stream, the gateway speaks the whole answer at the end.
    let engine = engine.make("", [&settings]).await?;
    this.set("_streamer", &engine).await?;
    let cutter = this.other("speech.synthesis.streaming:SentenceChunker");
    let cutter = cutter.part_of("from_config", [settings]).await?;
    this.set("_chunker", cutter).await?;
    let format = if engine.is_some() {
        this.part_of("_streamer_format", ()).await?
    } else if let Some(format) = this.given("audio_format").child("").await? {
        format
    } else {
        this.other("gateway.streaming_tts_consumer:AudioFormat")
            .part_of("", ())
            .await?
    };
    this.set("_audio_format", format).await?;
    let queue = this.other("queue:Queue");
    let queue = queue
        .part_of_named("", (), json!({ "maxsize": 256 }))
        .await?;
    this.set("_queue", queue).await?;
    let lock = this.other("threading:Lock").part_of("", ()).await?;
    this.set("_lock", lock).await?;
    for name in ["_handle", "_task", "_strip_markdown"] {
        this.set(name, ()).await?;
    }
    for name in [
        "_completed",
        "_partial",
        "_aborted",
        "_finished",
        "_dropped",
        "_suppress_whole_file",
    ] {
        this.set(name, false).await?;
    }
    Ok(())
}

/// Puts a mark into the queue. The answer is `false` when the queue is full, and then one thing less is in it.
async fn put(this: &Live<'_>, mark: Live<'_>, counts: bool) -> Result<bool> {
    let about = json!({ "mark_dropped": counts });
    this.call_named("_put_sentinel", [mark], about).await
}

/// Speaks the sentences of the queue until the end of the text or a stop.
async fn run(this: &Live<'_>) -> Result<()> {
    let is_ready = this.is_on("active").await? && {
        let place = (
            this.child("_chat_id").await?,
            this.child("_audio_format").await?,
        );
        this.says("_adapter.supports_streaming_tts", place).await?
    };
    if !is_ready {
        let adapter = this.child("_adapter").await?;
        let name: Option<Value> = match &adapter {
            Some(adapter) => adapter.known_field("name").await?,
            None => None,
        };
        let name = name.as_ref().map_or_else(|| "?".to_owned(), shown);
        tracing::debug!("adapter {name} does not support streaming TTS");
        return Ok(());
    }
    this.set("_suppress_whole_file", false).await?;
    let done = match caught(drain(this).await) {
        Ok(Err(error)) => {
            let error = error.text();
            tracing::warn!("streaming TTS consumer error: {error}");
            this.run("_safe_abort", [error]).await
        }
        done => done.map(drop),
    };
    let clear = async {
        while !this.says("_queue.empty", ()).await? {
            this.run("_queue.get_nowait", ()).await?;
        }
        Ok(())
    };
    caught(clear.await)?.ok();
    done
}

async fn is_stopped(this: &Live<'_>) -> Result<bool> {
    this.is_on("_aborted").await
}

async fn drain(this: &Live<'_>) -> Result<()> {
    let to_thread = this.other("asyncio:to_thread");
    while !is_stopped(this).await? {
        let next = (this.part("_queue.get").await?, true, 0.1);
        let item = match to_thread.make("", next).await {
            Err(error) if error.class_name() == "Empty" => continue,
            item => item?,
        };
        if let Some(item) = &item
            && (item.same(&this.other(STOP)).await? || item.same(&this.other(END)).await?)
        {
            break;
        }
        if is_stopped(this).await? {
            break;
        }
        let Some(item) = item else {
            continue;
        };
        if !item.is_one_of(&["builtins:str"]).await? {
            continue;
        }
        match caught(this.run("_synthesise_and_write", [item]).await)? {
            Ok(()) => {}
            Err(error) if error.is(DECLINED) => return Ok(()),
            Err(error) => {
                let error = error.text();
                tracing::warn!("streaming TTS clause failed: {error}");
                return fail(this, &error).await;
            }
        }
    }
    if is_stopped(this).await? {
        return Ok(());
    }
    let Some(stream) = this.child("_handle").await? else {
        return Ok(());
    };
    let about = json!({ "interrupted": this.field::<Value>("_aborted").await? });
    let end = this.run_named("_adapter.finish_streaming_tts", [stream], about);
    if let Err(error) = caught(end.await)? {
        let error = error.text();
        tracing::debug!("finish_streaming_tts error: {error}");
        return fail(this, "finish_streaming_tts failed").await;
    }
    this.run_named("_settle", (), json!({ "failed": false }))
        .await
}

async fn fail(this: &Live<'_>, why: &str) -> Result<()> {
    this.run_named("_settle", (), json!({ "failed": true }))
        .await?;
    this.run("_safe_abort", [why]).await
}

/// Speaks one sentence. The sound goes to the chat app in small pieces.
async fn speak(this: &Live<'_>) -> Result<()> {
    let Some(engine) = this.child("_streamer").await? else {
        return Ok(());
    };
    if is_closed(this).await? {
        return Ok(());
    }
    if this.child("_strip_markdown").await?.is_none() {
        let simple = "speech.synthesis.text_normalize:_strip_markdown_for_tts";
        let done = this.set("_strip_markdown", this.other(simple)).await;
        if done.is_err() {
            // This Hermes has no speech part, and the text stays as it is.
            this.set("_strip_markdown", this.other("builtins:str"))
                .await?;
        }
    }
    let text: String = this.call("_strip_markdown", [this.given("clause")]).await?;
    let text = strip(&text);
    if text.is_empty() {
        return Ok(());
    }
    let sound = engine.part_of("stream", [text]).await?;
    let sound = this.other("builtins:iter").part_of("", [sound]).await?;
    let (to_thread, end) = (this.other("asyncio:to_thread"), this.other(END));
    loop {
        // The engine can wait for its server, so it works in another thread.
        let next = (this.other("builtins:next"), &sound, &end);
        let Some(piece) = to_thread.make("", next).await? else {
            continue;
        };
        if piece.same(&end).await? || is_stopped(this).await? || is_closed(this).await? {
            return Ok(());
        }
        if !piece.is_true().await? {
            continue;
        }
        let declined = || HermesError::new(DECLINED, "");
        if this.child("_handle").await?.is_none() && !this.says("_open_handle", ()).await? {
            return Err(declined());
        }
        let stream = this.child("_handle").await?.ok_or_else(declined)?;
        let was_heard = stream.is_on("audible").await?;
        this.run("_adapter.write_streaming_tts", (&stream, piece))
            .await?;
        if !was_heard {
            this.set("_suppress_whole_file", true).await?;
            stream.set("audible", true).await?;
        }
    }
}

/// Whether the chat app closed the stream.
async fn is_closed(this: &Live<'_>) -> Result<bool> {
    match this.child("_handle").await? {
        Some(stream) => stream.is_on("aborted").await,
        None => Ok(false),
    }
}

async fn stop(this: &Live<'_>) -> Result<()> {
    let mark = async {
        if is_stopped(this).await? {
            return Ok(false);
        }
        this.set("_aborted", true).await?;
        Ok(true)
    };
    if !this.hold("_lock", mark).await? {
        return Ok(());
    }
    let mut is_in = false;
    for _ in 0..3 {
        is_in = put(this, this.other(STOP), false).await?;
        if is_in {
            break;
        }
    }
    if !is_in {
        tracing::debug!("streaming TTS _ABORT sentinel could not be enqueued");
    }
    if this.child("_handle").await?.is_some() && !is_closed(this).await? {
        let end = async {
            let work = this.later("_safe_abort", [this.given("reason")]).await?;
            let start = (this.other("asyncio:create_task"), work);
            this.run("_loop.call_soon_threadsafe", start).await
        };
        caught(end.await)?.ok();
    }
    Ok(())
}
