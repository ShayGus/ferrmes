//! Takes each message of the bot in its order: who may write, what is a command, and what starts a turn.
//!
//! The order of the checks, the texts and the log lines are from `gateway/run_inbound.py` and `gateway/run_busy.py`
//! of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{
    Arc, LazyLock, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering::Relaxed},
};

use ferrmes_approval::SlashAccessPolicy;
use ferrmes_channels::{
    Channel as _, ChatKind, MessageEvent, MessageKind, ProcessingOutcome, RawMessage, Recipient,
    SlashConfirm, TelegramChannel, send_with_retry,
};
use ferrmes_plugins::{PluginCommand, PluginError};
use ferrmes_storage::AdmissionIntent;
use ferrmes_terminal_tool::QuickEnd;
use ferrmes_tools::json_fmt::python_int;
use ferrmes_types::{Content, NewMessage, PlatformMessageId, UserMessage};
use regex::Regex;
use serde_json::{Map, Value, json};
use tokio::{
    select,
    sync::{SetOnce, mpsc},
    task::spawn_blocking,
    time::{Instant, sleep_until},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{debug, error, info, warn};

use super::{
    cards::Card,
    chats::{self, Place},
    commands::{Busy, BusyMode, CommandError, Order, Reply, seconds_of},
    config::HomeChannel,
    confirm::{Answered, Asks, Confirm, Destructive, Said},
    delivery::recipient,
    display::{Display, Switch},
    live::Moment,
    model::{self, Question},
    mute::{self, Mutes},
    origin::with_origin,
    own_commands::{self, Does, Failure, Quick, answer_of},
    pause::Paused,
    queue::{self, AdmitOutcome, QueueError},
    registry::{self, Command, Found, Line},
    runner::Bot,
    strangers::Entry,
    talk::{Doing, Ended, MOST_WAITING, Run, Talk, Talks, Waits, Way},
    topics::{self, Area, Cooldowns, texts},
    turn::{Answer, Turns, tell_of_error},
    typing::Typing,
    waiting::Waiter,
    wording::GENERIC_FAILURE,
};
use crate::gateway::{Gateway, plugins};

const RUN: &str = "gateway.run";
const BASE: &str = "gateway.platforms.base";
const NAME: &str = "Telegram";
/// The words that answer a question about a dangerous command, with the command that they stand for.
const APPROVAL_WORDS: [(&[&str], Command, &str); 4] = [
    (
        &["approve", "yes", "ok", "okay", "confirm", "y", "👍"],
        Command::Approve,
        "",
    ),
    (
        &["always", "approve always", "always approve"],
        Command::Approve,
        "always",
    ),
    (
        &["session", "approve session", "session approve"],
        Command::Approve,
        "session",
    ),
    (
        &["deny", "no", "reject", "cancel", "n", "👎"],
        Command::Deny,
        "",
    ),
];

/// A person who asks the bot in plain words to start itself again. The model must not do it from inside a turn.
#[expect(clippy::expect_used, reason = "the pattern is part of the program")]
static ASKS_FOR_RESTART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:please\s+)?restart\s+(?:(?:the\s+)?(?:(?:hermes|ferrmes)\s+)?gateway|hermes|ferrmes)[.!?\s]*$")
        .expect("the pattern is right")
});

/// One durable admission waiting in a conversation's per-`Talk` FIFO pipeline so `Desk::work`
/// stays responsive even while `state.db` is busy or locked.
pub(super) struct PendingAdmit {
    gateway: Arc<Gateway>,
    bot: Arc<Bot>,
    channel: Arc<TelegramChannel>,
    place: Place,
    talk: Arc<Talk>,
    event: MessageEvent,
    admit_epoch: u64,
    preclaimed_run: Option<Run>,
    as_turn_reply: bool,
    shows_warnings: bool,
    ack: Option<String>,
    interrupt: bool,
}

/// Runs all pending durable admissions for one `Talk` in strict arrival order.
async fn run_admit_pipeline(talk: Arc<Talk>, mut rx: mpsc::UnboundedReceiver<PendingAdmit>) {
    loop {
        let item = match rx.try_recv() {
            Ok(item) => item,
            Err(mpsc::error::TryRecvError::Empty) => {
                let mut slot = talk
                    .admit_queue
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let Ok(item) = rx.try_recv() else {
                    *slot = None;
                    return;
                };
                item
            }
            Err(mpsc::error::TryRecvError::Disconnected) => return,
        };
        process_pending_admit(item).await;
    }
}

async fn process_pending_admit(item: PendingAdmit) {
    let PendingAdmit {
        gateway,
        bot,
        channel,
        place,
        talk,
        event,
        admit_epoch,
        preclaimed_run,
        as_turn_reply,
        shows_warnings,
        ack,
        interrupt,
    } = item;
    if talk.admit_epoch() != admit_epoch {
        if let Some(run) = preclaimed_run {
            talk.finish_drain_aborted(run);
        }
        return;
    }
    let typing = preclaimed_run.map(|_| {
        let to = recipient(&event);
        let shows_typing = bot.live.profile().typing_indicator;
        Typing::start(Arc::clone(&channel), to, shows_typing)
    });
    let waiter = Waiter {
        channel: Arc::clone(&channel),
        event: event.clone(),
        is_first: preclaimed_run.is_some(),
        is_marked: false,
    };
    let request = queue::request_id(&event);
    let (admitted, waits) = admit(&gateway, &bot, &place, &talk, &request, waiter).await;
    if let Some(typing) = typing {
        typing.stop().await;
    }
    match admitted {
        Ok(AdmitOutcome::Admitted {
            owner,
            admission_id,
        }) => {
            if talk.admit_epoch() != admit_epoch {
                queue::cancel_fenced_admission(&gateway, &admission_id).await;
                if waits {
                    talk.waiting.take(&request);
                }
                if let Some(run) = preclaimed_run {
                    talk.finish_drain_aborted(run);
                }
                return;
            }
            if let Some(text) = ack.filter(|_| !event.source.is_bot) {
                let to = recipient(&event);
                bot.desk.spawn(send(Arc::clone(&channel), to, text));
            }
            if interrupt {
                talk.interrupt_running();
            }
            let drain_run = preclaimed_run.or_else(|| talk.wake_or_begin_drain());
            if let Some(run) = drain_run {
                let turns = Turns {
                    gateway,
                    bot: Arc::clone(&bot),
                    place,
                    talk,
                };
                bot.desk.spawn(turns.drain(channel, run, owner));
            }
            return;
        }
        Ok(AdmitOutcome::Reply(text)) => {
            send_admit_reply(&bot, &channel, &event, text, as_turn_reply, true);
        }
        Ok(AdmitOutcome::AlreadyTerminal | AdmitOutcome::UnknownSettled) => {
            if preclaimed_run.is_some() {
                channel.on_processing_start(&event).await;
                channel
                    .on_processing_complete(&event, ProcessingOutcome::Success, None)
                    .await;
            }
        }
        Err(problem) => {
            error!(target: "gateway.platforms.base", "[{NAME}] Error admitting message: {problem}");
            let text = if shows_warnings {
                GENERIC_FAILURE
            } else {
                "Sorry, I encountered an error."
            };
            let text = text.to_owned();
            send_admit_reply(&bot, &channel, &event, text, as_turn_reply, false);
        }
    }
    if let Some(run) = preclaimed_run {
        release_unused_drain(&gateway, &bot, &channel, &place, &talk, run).await;
    }
}

/// Saves the message, and says if its sender waits for the turn of a saved one. The wait begins first, because the turn can
/// take the message before this task hears that it is saved.
async fn admit(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    place: &Place,
    talk: &Talk,
    request: &str,
    waiter: Waiter,
) -> (Result<AdmitOutcome, QueueError>, bool) {
    let (channel, event) = (Arc::clone(&waiter.channel), waiter.event.clone());
    let waits = !event.message_id.is_empty() && talk.waiting.add(request, waiter);
    let intent = AdmissionIntent::Queue;
    let admitted =
        queue::admit_telegram_message(gateway, bot, place, &event, Some(&channel), intent).await;
    if waits && !matches!(admitted, Ok(AdmitOutcome::Admitted { .. })) {
        talk.waiting.take(request);
    }
    (admitted, waits)
}

fn send_admit_reply(
    bot: &Bot,
    channel: &Arc<TelegramChannel>,
    event: &MessageEvent,
    text: String,
    as_turn_reply: bool,
    has_sound: bool,
) {
    if text.is_empty() {
        return;
    }
    let channel = Arc::clone(channel);
    let event = event.clone();
    let to = Recipient {
        notify: has_sound.then_some(true),
        ..recipient(&event)
    };
    if as_turn_reply {
        bot.desk.spawn(async move {
            channel.on_processing_start(&event).await;
            send(Arc::clone(&channel), to, text).await;
            channel
                .on_processing_complete(&event, ProcessingOutcome::Success, None)
                .await;
        });
    } else {
        bot.desk.spawn(send(channel, to, text));
    }
}

async fn release_unused_drain(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    channel: &Arc<TelegramChannel>,
    place: &Place,
    talk: &Arc<Talk>,
    run: Run,
) {
    let ended = talk.finish_drain_or_rescan(run);
    if ended == Ended::Command {
        bot.desk.release(Arc::clone(channel), Arc::clone(talk));
    }
    if ended == Ended::Rescan
        && let Ok(Some(entry)) = chats::entry(gateway, place).await
        && let Some(sid) = entry["session_id"]
            .as_str()
            .and_then(|id| ferrmes_types::SessionId::new(id).ok())
        && let Ok(owner) = gateway
            .storage
            .read(move |reader| reader.logical_owner(&sid))
            .await
    {
        let turns = Turns {
            gateway: Arc::clone(gateway),
            bot: Arc::clone(bot),
            place: place.clone(),
            talk: Arc::clone(talk),
        };
        bot.desk.spawn(turns.drain(Arc::clone(channel), run, owner));
    }
}

/// Something that the connection gives to the desk.
enum Arrived {
    Message(Arc<TelegramChannel>, Box<MessageEvent>),
    /// A message of a group that nobody sent to the bot.
    Observed(Box<MessageEvent>),
    /// Messages of this conversation waited long enough for more.
    Held(Arc<TelegramChannel>, Arc<Talk>),
    /// Somebody pressed a button below the question of a command.
    Confirmed(Arc<TelegramChannel>, Box<Confirm>, Said),
    /// Startup restore finished (or timed out); drain any queued live inbound messages.
    RestoreFinished,
    /// No command has this conversation any more.
    Done(Arc<TelegramChannel>, Arc<Talk>),
}

/// Work that can wait long for a server or a program. Other conversations go on beside it.
enum Slow {
    Command(Command, String),
    /// The person said yes to this model.
    Switch(Box<model::Switch>),
    /// The words for `sh -c`, or why there are none.
    Quick(Result<Vec<String>, String>),
    /// The command of a plugin, and how the person wrote it.
    Plugin(String, Line),
}

impl Slow {
    async fn run(self, order: &Order<'_>) -> Result<Reply, Failure> {
        let reply = match self {
            Self::Command(command, args) => order.answer(command, &args).await,
            Self::Switch(switch) => order.switch_after_question(&switch).await.into(),
            Self::Quick(words) => {
                let agent = &order.gateway.agent;
                let end = match words {
                    Ok(words) => agent.terminal().run_quick(words).await,
                    Err(problem) => QuickEnd::Failed(problem),
                };
                answer_of(end, agent.redactor()).into()
            }
            Self::Plugin(name, line) => return order.call_plugin(name, &line.args).await,
        };
        Ok(reply)
    }

    /// The name for the text that says that no such command is there.
    fn typed(&self) -> Option<String> {
        match self {
            Self::Plugin(_, line) => Some(line.name.clone()),
            _ => None,
        }
    }
}

/// Gives the conversation free when a slow command ends, also when it fails.
struct Parked {
    bot: Arc<Bot>,
    channel: Arc<TelegramChannel>,
    talk: Arc<Talk>,
}

impl Drop for Parked {
    fn drop(&mut self) {
        let (channel, talk) = (Arc::clone(&self.channel), Arc::clone(&self.talk));
        self.bot.desk.release(channel, talk);
    }
}

/// What a command shows in the chat.
enum Shown {
    Text(String),
    Card(Box<Card>),
    Question(SlashConfirm),
}

impl Shown {
    /// `beside`: a text goes straight to this place, and not the way of an answer to a message.
    async fn send(self, answer: Answer<'_>, beside: Option<Recipient>) -> ProcessingOutcome {
        let (channel, to) = (answer.channel, recipient(answer.event));
        let text = match self {
            Self::Text(text) => Some(text),
            // The text is for a chat that does not take the buttons.
            Self::Card(card) => Box::pin(card.show(channel)).await,
            Self::Question(question) => match channel.send_slash_confirm(&to, &question).await {
                Ok(_) => None,
                Err(problem) => {
                    debug!(target: RUN, "send_slash_confirm failed: {}", problem.text);
                    Some(question.text)
                }
            },
        };
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            return ProcessingOutcome::Success;
        };
        let Some(to) = beside else {
            return answer.send(&text).await;
        };
        send(Arc::clone(channel), to, text).await;
        ProcessingOutcome::Success
    }
}

/// The place where all messages of the bot come together.
pub(super) struct Desk {
    inbox: mpsc::UnboundedSender<Arrived>,
    /// The desk takes it when it starts.
    waiting: Mutex<Option<mpsc::UnboundedReceiver<Arrived>>>,
    /// Set once `topics::prepare` and `chats::restore` complete.
    ready: SetOnce<()>,
    /// Routes of authorized human inbound messages queued while startup restore is running.
    queued_restore_routes: Mutex<std::collections::HashSet<String>>,
    pub(super) talks: Talks,
    /// The numbers of the questions before a command.
    questions: AtomicU64,
    pub(super) cooldowns: Cooldowns,
    /// The turns and the answers on their way.
    work: TaskTracker,
    is_closed: CancellationToken,
    /// `/model` holds it, so that two of them do not mix what they save.
    pub(super) switching: tokio::sync::Mutex<()>,
}

impl Desk {
    pub(super) fn new() -> Self {
        let (inbox, waiting) = mpsc::unbounded_channel();
        Self {
            inbox,
            waiting: Mutex::new(Some(waiting)),
            ready: SetOnce::new(),
            queued_restore_routes: Mutex::default(),
            talks: Talks::default(),
            questions: AtomicU64::new(1),
            cooldowns: Cooldowns::default(),
            work: TaskTracker::new(),
            is_closed: CancellationToken::new(),
            switching: tokio::sync::Mutex::default(),
        }
    }

    pub(super) async fn wait_ready(&self) {
        self.ready.wait().await;
    }

    pub(super) fn finish_restore(&self) {
        self.put(Arrived::RestoreFinished);
    }

    pub(super) fn has_queued_inbound_for_route(&self, route: &str) -> bool {
        self.queued_restore_routes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(route)
    }

    pub(super) fn take(&self, channel: Arc<TelegramChannel>, event: MessageEvent) {
        self.put(Arrived::Message(channel, Box::new(event)));
    }

    pub(super) fn observe(&self, event: MessageEvent) {
        self.put(Arrived::Observed(Box::new(event)));
    }

    pub(super) fn confirm(&self, channel: Arc<TelegramChannel>, confirm: Box<Confirm>, said: Said) {
        self.put(Arrived::Confirmed(channel, confirm, said));
    }

    /// Takes what this conversation kept behind something that is over.
    pub(super) fn go_on_with(&self, channel: Arc<TelegramChannel>, talk: Arc<Talk>) {
        self.put(Arrived::Held(channel, talk));
    }

    /// Ends the time in which a command has the conversation. The first one that waits is next.
    pub(super) fn release(&self, channel: Arc<TelegramChannel>, talk: Arc<Talk>) {
        self.put(Arrived::Done(channel, talk));
    }

    fn put(&self, arrived: Arrived) {
        if self.inbox.send(arrived).is_err() {
            debug!(target: RUN, "A message came after the end of the bot");
        }
    }

    /// Works until the bot stops. Each message waits for the one before it, but not for the turn that it started.
    pub(super) async fn work(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
        let desk = &bot.desk;
        let waiting = desk.waiting.lock();
        let waiting = waiting.unwrap_or_else(PoisonError::into_inner).take();
        let Some(mut waiting) = waiting else {
            return;
        };
        topics::prepare(gateway).await;
        chats::restore(gateway).await;
        desk.ready.set(()).ok();
        let mut restore_queue: Vec<(Arc<TelegramChannel>, MessageEvent)> = Vec::new();
        while let Some(Some(arrived)) = desk.is_closed.run_until_cancelled(waiting.recv()).await {
            match arrived {
                Arrived::Message(channel, event) => {
                    if bot.is_startup_restore_in_progress() {
                        info!(
                            target: RUN,
                            "Queued inbound message during gateway startup restore: platform=telegram chat={}",
                            event.source.chat_id
                        );
                        if bot.access.may_use(&event.source) {
                            let now = bot.live.now();
                            let area = Area::of(gateway, &event.source).await;
                            let place =
                                Place::of(gateway, &now, &event.source, area.splits_threads());
                            desk.queued_restore_routes
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .insert(place.route);
                        }
                        restore_queue.push((channel, *event));
                        continue;
                    }
                    let talk = Box::pin(Self::handle(gateway, bot, &channel, *event)).await;
                    if let Some(talk) = talk {
                        Self::go_on(gateway, bot, &channel, &talk).await;
                    }
                }
                Arrived::RestoreFinished => {
                    desk.queued_restore_routes
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clear();
                    let drained = restore_queue.len();
                    for (channel, event) in restore_queue.drain(..) {
                        let talk = Box::pin(Self::handle(gateway, bot, &channel, event)).await;
                        if let Some(talk) = talk {
                            Self::go_on(gateway, bot, &channel, &talk).await;
                        }
                    }
                    if drained > 0 {
                        info!(
                            target: RUN,
                            "Drained {drained} inbound message(s) queued during startup restore"
                        );
                    }
                }
                Arrived::Held(channel, talk) => {
                    let pauses = bot.live.pauses();
                    let is_over = talk
                        .end_of_hold(pauses)
                        .is_some_and(|end| end <= Instant::now());
                    if is_over {
                        Box::pin(Self::let_go(gateway, bot, &channel, &talk)).await;
                    }
                    Self::go_on(gateway, bot, &channel, &talk).await;
                }
                Arrived::Observed(event) => observe(gateway, bot, &event).await,
                Arrived::Confirmed(channel, confirm, said) => {
                    let now = bot.live.now();
                    let event = confirm.event.clone();
                    if let Some(visit) = Visit::new(gateway, bot, &channel, now, event).await {
                        let talk = Arc::clone(&visit.talk);
                        visit.run_confirmed(*confirm, said).await;
                        Self::go_on(gateway, bot, &channel, &talk).await;
                    }
                }
                Arrived::Done(channel, talk) => {
                    let interrupts = BusyMode::of(&bot.live.now()) == BusyMode::Interrupt;
                    if let Some(next) = talk.unpark(interrupts) {
                        Box::pin(Self::handle(gateway, bot, &channel, next)).await;
                    }
                    Self::go_on(gateway, bot, &channel, &talk).await;
                }
            }
        }
    }

    /// Takes no more messages and waits for the answers on their way.
    pub(super) async fn close(&self) {
        self.is_closed.cancel();
        self.work.close();
        self.work.wait().await;
    }

    pub(super) fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.work.spawn(work);
    }

    /// Why no turn can start in this conversation now.
    pub(super) async fn refusal(gateway: &Gateway, place: &Place) -> Option<String> {
        let home = gateway.home.path().to_owned();
        let paused = spawn_blocking(move || Paused::of(&home)).await;
        if let Ok(Some(paused)) = paused {
            return Some(paused.notice());
        }
        refusal_at_the_end(gateway, false).or_else(|| gateway.active.refusal(&place.route))
    }

    /// Returns the conversation of the message, if it reached one.
    async fn handle(
        gateway: &Arc<Gateway>,
        bot: &Arc<Bot>,
        channel: &Arc<TelegramChannel>,
        mut event: MessageEvent,
    ) -> Option<Arc<Talk>> {
        if event.allow_gateway_control {
            coerce_restart(&mut event);
        }
        let admits = Arc::clone(bot);
        let look = Look::with(gateway, bot, &event, move |event| {
            admits.access.admit(event)
        });
        let (entry, look) = look.await?;
        match entry {
            Entry::Admitted => {}
            Entry::Dropped => return None,
            Entry::Answer(text) => {
                let to = plain(&event.source.chat_id, None);
                bot.desk.spawn(send(Arc::clone(channel), to, text));
                return None;
            }
            Entry::TellOwner(owner, text) => {
                let display = Display::new(look.now.choices.settings.clone());
                if display.shows_warnings() {
                    bot.desk.spawn(tell_owner(Arc::clone(channel), owner, text));
                }
                return None;
            }
        }
        let mut visit = Visit::new(gateway, bot, channel, look.now, event).await?;
        visit.of_plugins = look.of_plugins;
        let talk = Arc::clone(&visit.talk);
        let line = Line::of(&visit.event);
        let is_message = line.is_none();
        // Only these wait (`should_bypass_active_session`).
        if let Some(line) = line.filter(|line| matches!(line.find(), Found::Unknown))
            && talk.is_held_up()
        {
            if talk.comes_later(&visit.event) {
                return Some(talk);
            }
            if let Some(visit) = visit.own_command_beside(line) {
                visit.wait_behind_another();
            } else {
                talk.block_later();
            }
            return Some(talk);
        }
        if is_message && (talk.has_turn() || talk.holds()) {
            let can_wait = visit.waits_for_more();
            if can_wait && talk.keeps_behind(&visit.event) {
                return Some(talk);
            }
            if !talk.takes(&visit.event) {
                Box::pin(Self::let_go(gateway, bot, channel, &talk)).await;
            }
            if can_wait {
                visit.hold();
                return Some(talk);
            }
        }
        if !is_message {
            talk.block_later();
        }
        Box::pin(visit.work(look.paused.as_ref(), look.is_muted)).await;
        Some(talk)
    }

    /// Takes the messages whose lane is free now.
    async fn go_on(
        gateway: &Arc<Gateway>,
        bot: &Arc<Bot>,
        channel: &Arc<TelegramChannel>,
        talk: &Talk,
    ) {
        while let Some(event) = talk.next_behind() {
            Box::pin(Self::handle(gateway, bot, channel, event)).await;
        }
    }

    /// Gives the messages that waited for more to the conversation (`_flush` in `gateway/session_ingress_burst.py`).
    async fn let_go(
        gateway: &Arc<Gateway>,
        bot: &Arc<Bot>,
        channel: &Arc<TelegramChannel>,
        talk: &Talk,
    ) {
        let Some(event) = talk.release() else {
            return;
        };
        let Some(((), look)) = Look::with(gateway, bot, &event, |_| ()).await else {
            return;
        };
        if let Some(visit) = Visit::new(gateway, bot, channel, look.now, event).await {
            Box::pin(visit.work(look.paused.as_ref(), look.is_muted)).await;
        }
    }
}

/// What the files say about a message. The read can wait for the disk.
struct Look {
    now: Moment,
    paused: Option<Paused>,
    is_muted: bool,
    /// The commands of the plugins, if the message can be one of them.
    of_plugins: Vec<PluginCommand>,
}

impl Look {
    /// Also asks `first` about the message, before all other reads. `None`: the log says why.
    async fn with<T: Send + 'static>(
        gateway: &Arc<Gateway>,
        bot: &Arc<Bot>,
        event: &MessageEvent,
        first: impl FnOnce(&MessageEvent) -> T + Send + 'static,
    ) -> Option<(T, Self)> {
        let (gateway, bot, event) = (Arc::clone(gateway), Arc::clone(bot), event.clone());
        let look = spawn_blocking(move || (first(&event), Self::of(&gateway, &bot, &event))).await;
        look.inspect_err(|problem| {
            error!(target: RUN, "[{NAME}] Error handling message: {problem}");
        })
        .ok()
    }

    fn of(gateway: &Gateway, bot: &Bot, event: &MessageEvent) -> Self {
        let home = gateway.home.path();
        let line = Line::of(event);
        let is_own = line
            .as_ref()
            .is_some_and(|line| matches!(line.find(), Found::Unknown | Found::OnlyInTerminal(_)));
        let is_muted = line.is_none()
            && Mutes::of(home).is_muted(
                &mute::key(&event.source.chat_id),
                seconds_of(event.received_at),
            );
        Self {
            now: bot.live.now(),
            paused: Paused::of(home),
            is_muted,
            of_plugins: if is_own {
                own_commands::of_plugins(home)
            } else {
                Vec::new()
            },
        }
    }
}

fn refusal_at_the_end(gateway: &Gateway, beside_a_turn: bool) -> Option<String> {
    let action = if gateway.ownership.wants_restart() {
        "restarting"
    } else {
        "shutting down"
    };
    let refused = if beside_a_turn {
        // Hermes: `gateway.busy.drain_rejected`.
        "another turn"
    } else {
        // Hermes: `gateway.busy.drain_rejected_new_work`.
        "new work"
    };
    let is_ending = gateway.drain.is_cancelled();
    is_ending.then(|| format!("⏳ Gateway is {action} and is not accepting {refused} right now."))
}

/// A whole direct message such as `restart the gateway` is the command, and never a task for the model.
fn coerce_restart(event: &mut MessageEvent) {
    let is_asked = event.kind == MessageKind::Text
        && event.source.chat_kind == ChatKind::Direct
        && ASKS_FOR_RESTART.is_match(super::strip(&event.text));
    if is_asked {
        "/restart".clone_into(&mut event.text);
    }
}

fn plain(chat: &str, thread: Option<String>) -> Recipient {
    Recipient {
        chat_id: chat.to_owned(),
        thread_id: thread,
        reply_to: None,
        notify: None,
        telegram: None,
    }
}

/// A `SystemExit` or a Ctrl-C in the command of a plugin ends the gateway. Python can be busy with other work.
async fn end_after(problem: PluginError) {
    let end = spawn_blocking(move || {
        if problem.is_exit() {
            plugins::end_after_command(&problem);
        }
    });
    if let Err(problem) = end.await {
        error!(target: RUN, "{problem}");
    }
}

/// The end of a command that stopped with an error of the program.
async fn fail(gateway: &Gateway, channel: &TelegramChannel, event: &MessageEvent, problem: &str) {
    let failed = ProcessingOutcome::Failure;
    channel.on_processing_complete(event, failed, None).await;
    error!(target: BASE, "[{NAME}] Error handling message: {problem}");
    tell_of_error(gateway, channel, &recipient(event)).await;
}

pub(super) async fn send(channel: Arc<TelegramChannel>, to: Recipient, text: String) {
    if let Err(problem) = send_with_retry(&*channel, &to, &text).await {
        error!(target: BASE, "[{NAME}] Failed to send response: {}", problem.text);
    }
}

async fn tell_owner(channel: Arc<TelegramChannel>, owner: HomeChannel, text: String) {
    let to = plain(&owner.chat_id, owner.thread_id);
    if let Err(problem) = channel.send(&to, &text).await {
        warn!(target: RUN, "Could not tell the owner about an ignored DM on telegram: {}", problem.text);
    }
}

/// A message of a group that nobody sent to the bot goes into the chat, for the next question there.
async fn observe(gateway: &Arc<Gateway>, bot: &Arc<Bot>, event: &MessageEvent) {
    let now = bot.live.now();
    let place = Place::of(gateway, &now, &event.source, false);
    match save_observed(gateway, &place, event).await {
        Ok(()) => info!(
            target: "hermes_plugins.platforms__telegram.adapter",
            "[{NAME}] Telegram group message observed (no bot trigger): chat={} from={}",
            event.source.chat_id,
            event.user_id.as_deref().unwrap_or("unknown")
        ),
        Err(problem) => warn!(
            target: "hermes_plugins.platforms__telegram.adapter",
            "[{NAME}] Failed to observe Telegram group message: {problem}"
        ),
    }
}

async fn save_observed(
    gateway: &Arc<Gateway>,
    place: &Place,
    event: &MessageEvent,
) -> Result<(), String> {
    let route = chats::route(gateway, place, &event.source).await;
    let (id, _) = route.map_err(|problem| problem.to_string())?;
    let mut message = NewMessage::from(UserMessage {
        content: Content::Text(event.text.clone()),
    });
    message.details.observed = true;
    message.details.platform_message_id = PlatformMessageId::new(event.message_id.clone()).ok();
    if let Some(media) = &event.telegram_observed_media {
        let media = json!({
            "kind": media.kind.as_str(), "name": media.name, "length": media.length,
        });
        let named = Map::from_iter([("observed_media".to_owned(), media)]);
        message.details.display_metadata = named.into();
    }
    let saved = gateway
        .storage
        .write(move |store| store.append(&id, &message))
        .await;
    saved.map(drop).map_err(|problem| problem.log_message())
}

/// One message that may come in, with all that decides about it.
struct Visit<'v> {
    gateway: &'v Arc<Gateway>,
    bot: &'v Arc<Bot>,
    channel: &'v Arc<TelegramChannel>,
    now: Moment,
    area: Area,
    place: Place,
    talk: Arc<Talk>,
    event: MessageEvent,
    user: String,
    policy: SlashAccessPolicy,
    of_plugins: Vec<PluginCommand>,
    /// A turn or another command has the conversation. The answer to this message then has no marks of its own.
    is_beside: bool,
    /// The command takes the way of a message to a busy conversation, whose answers are notices.
    is_noted: bool,
}

impl<'v> Visit<'v> {
    /// `None`: nobody can say who may run a command here. The log says why.
    async fn new(
        gateway: &'v Arc<Gateway>,
        bot: &'v Arc<Bot>,
        channel: &'v Arc<TelegramChannel>,
        now: Moment,
        event: MessageEvent,
    ) -> Option<Self> {
        let area = Area::of(gateway, &event.source).await;
        let place = Place::of(gateway, &now, &event.source, area.splits_threads());
        let policy = match bot.access.commands(event.source.chat_kind) {
            Ok(policy) => policy,
            Err(problem) => {
                error!(target: RUN, "[{NAME}] Error handling message: {problem}");
                return None;
            }
        };
        let user = event.user_id.clone();
        let user = user.or_else(|| event.source.user_id.clone());
        let talk = bot.desk.talks.of(&place.route);
        Some(Self {
            gateway,
            bot,
            channel,
            now,
            is_beside: talk.is_parked() || talk.has_turn(),
            is_noted: false,
            talk,
            of_plugins: Vec::new(),
            area,
            place,
            event,
            user: user.unwrap_or_default(),
            policy,
        })
    }

    fn order(&self) -> Order<'_> {
        Order {
            gateway: self.gateway,
            bot: self.bot,
            now: &self.now,
            area: &self.area,
            place: &self.place,
            talk: &self.talk,
            event: &self.event,
            user: &self.user,
            policy: &self.policy,
        }
    }

    /// The place of an answer beside a turn or a command.
    fn beside(&self) -> Option<Recipient> {
        self.is_beside.then(|| Recipient {
            notify: (!self.is_noted).then_some(true),
            ..recipient(&self.event)
        })
    }

    fn say(&self, text: String) {
        if !text.is_empty() {
            let to = Recipient {
                notify: Some(true),
                ..recipient(&self.event)
            };
            self.bot
                .desk
                .spawn(send(Arc::clone(self.channel), to, text));
        }
    }

    /// Says what happens to a message while the conversation is busy. It comes without a sound, and another bot gets
    /// none, because it would answer (`_send_busy_reply`).
    fn note(&self, text: String) {
        if !text.is_empty() && !self.event.source.is_bot {
            let (channel, to) = (Arc::clone(self.channel), recipient(&self.event));
            self.bot.desk.spawn(send(channel, to, text));
        }
    }

    fn say_as_turn(&self, text: String) {
        self.show(Shown::Text(text));
    }

    /// An answer to a message that starts no turn. The chat shows the same marks as for a turn.
    fn show(&self, shown: Shown) {
        let (gateway, bot) = (Arc::clone(self.gateway), Arc::clone(self.bot));
        let (channel, event) = (Arc::clone(self.channel), self.event.clone());
        let place = self.place.clone();
        let beside = self.beside();
        let has_marks = beside.is_none();
        self.bot.desk.spawn(async move {
            if has_marks {
                channel.on_processing_start(&event).await;
            }
            let answer = Answer {
                gateway: &gateway,
                bot: &bot,
                channel: &channel,
                place: &place,
                event: &event,
            };
            let outcome = Box::pin(shown.send(answer, beside)).await;
            if has_marks {
                channel.on_processing_complete(&event, outcome, None).await;
            }
        });
    }

    /// The message is a command that nothing can run.
    fn fail(&self, problem: String) {
        let (gateway, channel) = (Arc::clone(self.gateway), Arc::clone(self.channel));
        let event = self.event.clone();
        self.bot.desk.spawn(async move {
            channel.on_processing_start(&event).await;
            fail(&gateway, &channel, &event, &problem).await;
        });
    }

    /// Runs a slow command beside the messages of other conversations. If nothing else has this one, the next commands
    /// of a plugin or the settings wait for its end, and `/stop` ends it.
    fn run_apart(self, slow: Slow) {
        let (gateway, bot) = (Arc::clone(self.gateway), Arc::clone(self.bot));
        let channel = Arc::clone(self.channel);
        let end = if self.is_beside {
            None
        } else {
            self.talk.park()
        };
        let parked = end.is_some().then(|| Parked {
            bot: Arc::clone(&bot),
            channel: Arc::clone(&channel),
            talk: Arc::clone(&self.talk),
        });
        let Self {
            now,
            area,
            place,
            talk,
            event,
            user,
            policy,
            of_plugins,
            is_beside,
            is_noted,
            ..
        } = self;
        let desk = &self.bot.desk;
        desk.spawn(async move {
            let _parked = parked;
            let visit = Visit {
                gateway: &gateway,
                bot: &bot,
                channel: &channel,
                now,
                area,
                place,
                talk,
                event,
                user,
                policy,
                of_plugins,
                is_beside,
                is_noted,
            };
            Box::pin(visit.wait_for(slow, end.unwrap_or_default())).await;
        });
    }

    async fn wait_for(self, slow: Slow, end: CancellationToken) {
        let (channel, event) = (self.channel, self.event.clone());
        // A yes to a question gets no marks of its own.
        let has_marks = !self.is_beside && !matches!(slow, Slow::Switch(_));
        let typed = slow.typed();
        let shows_typing = has_marks && self.bot.live.profile().typing_indicator;
        let typing = Typing::start(Arc::clone(channel), recipient(&event), shows_typing);
        if has_marks {
            channel.on_processing_start(&event).await;
        }
        let order = self.order();
        let done = select! {
            done = slow.run(&order) => Some(done),
            () = end.cancelled() => None,
            () = self.bot.desk.is_closed.cancelled() => None,
        };
        let mut outcome = if done.is_some() {
            ProcessingOutcome::Success
        } else {
            ProcessingOutcome::Cancelled
        };
        let reply = match done.transpose() {
            Ok(reply) => reply,
            Err(Failure::OfCommand) if self.is_beside && self.talk.is_running() => {
                return self.message_beside_a_turn(Row::Commands);
            }
            Err(Failure::OfCommand) if self.is_beside && self.talk.is_held_up() => {
                return self.wait_behind_another();
            }
            Err(Failure::OfCommand) => typed.map(|name| unknown(&name).into()),
            Err(Failure::OfProgram(problem, message)) => {
                typing.stop().await;
                fail(self.gateway, channel, &event, &message).await;
                return end_after(problem).await;
            }
        };
        let shown = match reply {
            Some(Reply::Text(text)) => Some(Shown::Text(text)),
            Some(Reply::Card(card)) => Some(Shown::Card(card)),
            Some(Reply::Question(question)) => Some(self.question(question)),
            Some(Reply::Nothing | Reply::Turn(_)) | None => None,
        };
        let is_heard = !self.is_noted || !event.source.is_bot;
        if let Some(shown) = shown.filter(|_| is_heard) {
            let answer = Answer {
                gateway: self.gateway,
                bot: self.bot,
                channel,
                place: &self.place,
                event: &event,
            };
            outcome = Box::pin(shown.send(answer, self.beside())).await;
        }
        typing.stop().await;
        if has_marks {
            channel.on_processing_complete(&event, outcome, None).await;
        }
    }

    fn question(&self, question: Question) -> Shown {
        let Question {
            title,
            text,
            switch,
        } = question;
        self.ask(Asks::Switch(switch), title, text)
    }

    /// The conversation waits for a yes from now on.
    fn ask(&self, asks: Asks, title: String, text: String) -> Shown {
        let approvers = approvers_of(&self.now.choices.settings["approvals"]["approvers"]);
        let id = self.bot.desk.questions.fetch_add(1, Relaxed).to_string();
        let event = self.event.clone();
        self.talk
            .ask(Confirm::new(id.clone(), asks, event, approvers));
        Shown::Question(SlashConfirm {
            id,
            session_key: self.place.route.clone(),
            title,
            text,
        })
    }

    fn waits_for_approval(&self) -> bool {
        let approvals = self.gateway.agent.approvals();
        approvals.has_blocking_approval(&self.place.route)
    }

    async fn work(self, paused: Option<&Paused>, is_muted: bool) {
        let line = Line::of(&self.event);
        let found = line.as_ref().map(Line::find);
        if let Some(paused) = paused
            && matches!(found, None | Some(Found::Unknown | Found::Renamed(_)))
            && !self.talk.is_running()
            && !self.talk.has_question()
            && !self.waits_for_approval()
        {
            if !is_muted {
                let chat = &self.event.source.chat_id;
                info!(target: RUN, "Gateway turn paused by global emergency stop (platform=telegram chat={chat})");
                self.say_as_turn(paused.notice());
            }
            return;
        }
        // During a turn, `/always` and `/cancel` are texts for the model, as all unknown names.
        let is_for_turn = matches!(found, Some(Found::Unknown)) && self.talk.is_running();
        if self.event.allow_gateway_control && !self.waits_for_approval() && !is_for_turn {
            let command = line.as_ref().map(|line| &*line.name);
            match self
                .talk
                .say(&self.event, command, &self.user, &self.policy)
            {
                Answered::Nothing => {}
                Answered::Refused(refusal) => return self.say(refusal),
                Answered::Run(confirm, said) => return self.run_confirmed(*confirm, said).await,
            }
        }
        let is_running = self.talk.is_running();
        if is_muted {
            debug!(target: "gateway.chat_mute", "Dropping message for muted chat {}", self.event.source.chat_id);
            if is_running {
                self.answer_approval();
            }
            return;
        }
        match (line.zip(found), is_running) {
            (Some((line, found)), true) => {
                Box::pin(self.command_beside_a_turn(line, found)).await;
            }
            (Some((line, found)), false) => Box::pin(self.command(line, found)).await,
            (None, true) => self.message_beside_a_turn(Row::Messages),
            (None, false) => self.start_turn(),
        }
    }

    /// Enqueues `self.event` onto this conversation's FIFO durable-admission pipeline without
    /// blocking `Desk::work` on SQLite.
    fn enqueue_admit(
        &self,
        preclaimed_run: Option<Run>,
        as_turn_reply: bool,
        ack: Option<String>,
        interrupt: bool,
    ) {
        let item = PendingAdmit {
            gateway: Arc::clone(self.gateway),
            bot: Arc::clone(self.bot),
            channel: Arc::clone(self.channel),
            place: self.place.clone(),
            talk: Arc::clone(&self.talk),
            event: self.event.clone(),
            admit_epoch: self.talk.admit_epoch(),
            preclaimed_run,
            as_turn_reply,
            shows_warnings: Display::new(self.now.choices.settings.clone()).shows_warnings(),
            ack,
            interrupt,
        };
        let mut slot = self
            .talk
            .admit_queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let item = if let Some(tx) = slot.as_ref() {
            match tx.send(item) {
                Ok(()) => return,
                Err(mpsc::error::SendError(returned)) => returned,
            }
        } else {
            item
        };
        let (tx, rx) = mpsc::unbounded_channel();
        tx.send(item).ok();
        *slot = Some(tx);
        drop(slot);
        self.bot
            .desk
            .spawn(run_admit_pipeline(Arc::clone(&self.talk), rx));
    }

    /// Starts a turn with the message, or says why none can start.
    fn start_turn(self) {
        let desk = &self.bot.desk;
        if self.area == Area::Lobby {
            let may_remind = desk.cooldowns.may_remind(&self.event.source.chat_id);
            let text = if may_remind { texts::LOBBY } else { "" };
            return self.say_as_turn(text.to_owned());
        }
        if let Some(refusal) = refusal_at_the_end(self.gateway, false) {
            return self.say_as_turn(refusal);
        }
        let preclaimed_run = self.talk.wake_or_begin_drain();
        self.enqueue_admit(preclaimed_run, true, None, false);
    }

    /// The end of a command that has no place among those that wait. As in Hermes, only the log says it.
    fn refuse_when_full(&self) {
        let route = &self.place.route;
        warn!(target: RUN, "Dropping busy-mode follow-up for session {route} — pending queue at cap ({MOST_WAITING}).");
    }

    /// `_kind` in `gateway/session_ingress_burst.py`.
    fn waits_for_more(&self) -> bool {
        match self.event.kind {
            MessageKind::Photo => true,
            MessageKind::Text => {
                BusyMode::only_queues_text(&self.now) && !self.event.text.trim().is_empty()
            }
            _ => false,
        }
    }

    /// Lets a message wait a moment for more of the same person.
    fn hold(self) {
        let (desk, talk) = (&self.bot.desk, self.talk);
        if !talk.hold(self.event) {
            return;
        }
        let (bot, channel) = (Arc::clone(self.bot), Arc::clone(self.channel));
        desk.spawn(async move {
            let pauses = bot.live.pauses();
            let hold = async {
                while let Some(end) = talk.end_of_hold(pauses).filter(|end| *end > Instant::now()) {
                    sleep_until(end).await;
                }
            };
            if bot.desk.is_closed.run_until_cancelled(hold).await.is_some() {
                bot.desk.go_on_with(channel, talk);
            }
        });
    }

    // Commands.

    /// Why the person may not run this command.
    fn denial(&self, name: &str) -> Option<String> {
        if self.policy.can_run(&self.user, name) {
            return None;
        }
        info!(
            target: RUN,
            "Slash command /{name} denied for telegram:{} (not admin, not in user_allowed_commands)",
            self.user
        );
        Some(registry::refusal(name, &self.policy))
    }

    async fn command(mut self, mut line: Line, mut found: Found) {
        if matches!(found, Found::Unknown)
            && let Some(quick) = Quick::of(&self.now.profile.quick_commands, &line.name)
        {
            match quick.does() {
                Ok(Some(Does::StandsFor(Some(target)))) => {
                    line = self.stand_for(&target, &line.args);
                    found = line.find();
                }
                Ok(_) => {}
                Err(problem) => return self.fail(problem.to_string()),
            }
        }
        match found {
            Found::Command(command) => Box::pin(self.known_command(command, &line)).await,
            Found::Renamed(notice) => self.say_as_turn(notice),
            Found::Missing(name) => {
                let refusal = self.denial(name);
                self.say_as_turn(refusal.unwrap_or_else(|| not_available(name)));
            }
            Found::OnlyInTerminal(_) | Found::Unknown => self.own_command(line),
        }
    }

    /// Puts the command line of an alias in the place of the message (`_hm_expand_alias_quick_command`).
    fn stand_for(&mut self, target: &str, args: &str) -> Line {
        let text = format!("{target} {}", super::strip(args));
        super::strip(&text).clone_into(&mut self.event.text);
        let name = target.trim_start_matches('/').split_whitespace().next();
        Line::of_setting(name.unwrap_or_default().to_owned(), &self.event.text)
    }

    /// A command of the settings or a plugin (`_hm_dispatch_quick_and_plugin_commands`).
    fn own_command(mut self, mut line: Line) {
        let mut plugins = self.of_plugins.iter();
        if plugins.any(|command| command.name == line.name)
            && let Some(refusal) = self.denial(&line.name)
        {
            return self.say_as_turn(refusal);
        }
        if let Some(refusal) = refusal_at_the_end(self.gateway, false) {
            return self.say_as_turn(refusal);
        }
        if let Some(quick) = Quick::of(&self.now.profile.quick_commands, &line.name) {
            let name = quick.name.to_owned();
            if quick.entry.is_some()
                && let Some(refusal) = self.denial(&name.to_lowercase())
            {
                return self.say_as_turn(refusal);
            }
            let text = match quick.does() {
                Err(problem) => return self.fail(problem.to_string()),
                Ok(Some(Does::Runs(words))) => return self.run_apart(Slow::Quick(words)),
                Ok(Some(Does::Nothing)) => {
                    Some(format!("Quick command '/{name}' has no command defined."))
                }
                Ok(Some(Does::StandsFor(None))) => {
                    Some(format!("Quick command '/{name}' has no target defined."))
                }
                Ok(Some(Does::Unknown)) => Some(format!(
                    "Quick command '/{name}' has unsupported type (supported: 'exec', 'alias')."
                )),
                Ok(Some(Does::StandsFor(Some(target)))) => {
                    line = self.stand_for(&target, &line.args);
                    None
                }
                Ok(None) => {
                    line.name = name;
                    None
                }
            };
            if let Some(text) = text {
                return self.say_as_turn(text);
            }
        }
        if line.name.is_empty() {
            return self.start_turn();
        }
        if let Some(command) = own_commands::of_plugin(&self.of_plugins, &line.name) {
            let name = command.name.clone();
            return match self.denial(&name) {
                Some(refusal) => self.say_as_turn(refusal),
                None => self.run_apart(Slow::Plugin(name, line)),
            };
        }
        if registry::is_for_chats(&line.name) {
            self.start_turn();
        } else {
            self.say_as_turn(unknown(&line.name));
        }
    }

    /// A command of the settings or a plugin that comes while a turn or another command has the conversation. Some
    /// commands of plugins run at once (`_hm_busy_plugin_command`). Returns the message if it has to wait.
    fn own_command_beside(mut self, line: Line) -> Option<Self> {
        if let Some(refusal) = refusal_at_the_end(self.gateway, true) {
            self.note(refusal);
            return None;
        }
        let quick = Quick::of(&self.now.profile.quick_commands, &line.name);
        let command = own_commands::of_plugin(&self.of_plugins, &line.name)
            .filter(|command| command.runs_beside_turn)
            .filter(|_| quick.is_none_or(|quick| quick.entry.is_none()));
        let Some(command) = command else {
            return Some(self);
        };
        let name = command.name.clone();
        if let Some(refusal) = self.denial(&name) {
            self.note(refusal);
        } else {
            self.is_noted = true;
            self.run_apart(Slow::Plugin(name, line));
        }
        None
    }

    /// The command waits for the one that has the conversation, or for the answer on its way.
    fn wait_behind_another(self) {
        let done = if BusyMode::of(&self.now) == BusyMode::Interrupt {
            Joined::Interrupts
        } else {
            Joined::Queued
        };
        if !self.talk.keep(&self.event) {
            self.refuse_when_full();
        }
        if let Some(notice) = self.ack_if_due(done, None) {
            self.talk.block_later();
            self.note(notice);
        }
    }

    async fn known_command(mut self, command: Command, line: &Line) {
        if let Some(refusal) = self.denial(command.name()) {
            return self.say_as_turn(refusal);
        }
        let reply = match command {
            Command::New if self.area == Area::Lobby => texts::LOBBY_NEW.to_owned().into(),
            Command::New => return self.confirm_first(Destructive::New).await,
            Command::Undo => {
                return self
                    .confirm_first(Destructive::Undo(count_of(&line.args).unwrap_or(1)))
                    .await;
            }
            Command::Stop => {
                let text = self.stop_without_a_turn().await;
                text.unwrap_or_else(|problem| problem.answer(command))
                    .into()
            }
            Command::Queue | Command::Steer => {
                let payload = super::strip(&line.args);
                if payload.is_empty() && self.event.attachments.is_empty() {
                    let usage = if command == Command::Queue {
                        "Usage: /queue <prompt>"
                    } else {
                        "Usage: /steer <prompt>  (no agent is running; sending as a normal message)"
                    };
                    return self.say_as_turn(usage.to_owned());
                }
                payload.clone_into(&mut self.event.text);
                self.event.kind = kind_of(&self.event);
                return self.start_turn();
            }
            Command::Model => return self.run_apart(Slow::Command(command, line.args.clone())),
            command => self.order().answer(command, &line.args).await,
        };
        match reply {
            Reply::Text(text) => self.say_as_turn(text),
            Reply::Card(card) => self.show(Shown::Card(card)),
            Reply::Question(question) => self.show(self.question(question)),
            Reply::Nothing => {}
            Reply::Turn(event) => {
                self.event = *event;
                self.start_turn();
            }
        }
    }

    async fn command_beside_a_turn(mut self, line: Line, found: Found) {
        let command = match found {
            Found::Command(command) => command,
            Found::Renamed(notice) => return self.say(notice),
            Found::Missing(name) => {
                return self.say(self.denial(name).unwrap_or_else(|| not_available(name)));
            }
            Found::OnlyInTerminal(name) => {
                return self.say(self.denial(name).unwrap_or_else(|| cannot_run_now(name)));
            }
            Found::Unknown => {
                if let Some(visit) = self.own_command_beside(line) {
                    visit.message_beside_a_turn(Row::Commands);
                }
                return;
            }
        };
        // Each person sees the state of the chat.
        if ![Command::Status, Command::Context].contains(&command)
            && let Some(refusal) = self.denial(command.name())
        {
            return self.say_to_command(command, &line, refusal);
        }
        let route = &self.place.route;
        let text = match command {
            Command::Start => {
                info!(target: RUN, "Ignoring /start platform ping for active session {route}");
                return;
            }
            Command::Stop => {
                self.talk.revoke_question(&self.user, &self.policy);
                self.stop().await
            }
            Command::New => {
                self.talk.drop_question();
                let _ = self.stop().await;
                self.order().start_new(&line.args).await
            }
            Command::Queue | Command::Steer => {
                let payload = super::strip(&line.args).to_owned();
                let has_files = !self.event.attachments.is_empty();
                if payload.is_empty() && !has_files {
                    let name = command.name();
                    return self.say(format!("Usage: /{name} <prompt>"));
                }
                let is_starting = self.talk.doing().is_some_and(|doing| doing.is_starting);
                if command == Command::Steer && !has_files && !is_starting {
                    let text = self.with_origin(&payload);
                    if self.talk.give(Way::Steer, &text, &self.event) {
                        let (start, rest) = payload
                            .char_indices()
                            .nth(60)
                            .map_or((&*payload, ""), |(end, _)| (&payload[..end], "..."));
                        return self.say(format!(
                            "⏩ Steer queued into current run — arrives after the next tool call: '{start}{rest}'"
                        ));
                    }
                }
                self.event.text = payload;
                self.event.kind = kind_of(&self.event);
                let reply_text = match (command, has_files, is_starting) {
                    (Command::Steer, false, true) => {
                        "Agent still starting — /steer queued for the next turn.".to_owned()
                    }
                    (Command::Steer, false, false) => {
                        "No active agent — /steer queued for the next turn.".to_owned()
                    }
                    _ => "Queued for the next turn.".to_owned(),
                };
                self.enqueue_admit(None, false, Some(reply_text), false);
                return;
            }
            Command::Model => {
                "Agent is running — wait or /stop first, then switch models.".to_owned()
            }
            command if command.works_beside_a_turn() => {
                match self.order().answer(command, &line.args).await {
                    Reply::Text(text) => text,
                    Reply::Card(card) => return self.show(Shown::Card(card)),
                    Reply::Question(question) => return self.show(self.question(question)),
                    Reply::Nothing => return,
                    Reply::Turn(event) => {
                        self.event = *event;
                        self.enqueue_admit(None, false, None, false);
                        return;
                    }
                }
            }
            command => cannot_run_now(command.name()),
        };
        self.say_to_command(command, &line, text);
    }

    /// Hermes logs the answers to the commands that end a turn (`dispatch_active_session_command`).
    fn say_to_command(&self, command: Command, line: &Line, text: String) {
        if [Command::Stop, Command::New].contains(&command) && !text.is_empty() {
            info!(
                target: "gateway.platforms.base",
                "[{NAME}] Sending command '/{}' response ({} chars) to {}",
                line.name,
                text.chars().count(),
                self.event.source.chat_id
            );
        }
        self.say(text);
    }

    /// Ends the turn of this conversation and drops what waits.
    async fn stop(&self) -> String {
        let is_starting = self.talk.doing().is_some_and(|doing| doing.is_starting);
        self.talk.stop();
        let _ = queue::cancel_queued_for_route(self.gateway, &self.place).await;
        self.gateway
            .agent
            .approvals()
            .clear_session(&self.place.route);
        let route = &self.place.route;
        info!(target: RUN, "STOP for session {route} — agent interrupted, session lock released");
        self.hand_over();
        if is_starting {
            "⚡ Force-stopped. The agent was still starting — session unlocked.".to_owned()
        } else {
            "⚡ Stopped. You can continue this session.".to_owned()
        }
    }

    /// The first command that waits runs now, if nothing else has the conversation.
    fn hand_over(&self) {
        if self.talk.hand_over() {
            let (channel, talk) = (Arc::clone(self.channel), Arc::clone(&self.talk));
            self.bot.desk.release(channel, talk);
        }
    }

    /// `/stop` where no turn runs. A turn of another person or topic of the same chat ends too.
    async fn stop_without_a_turn(&self) -> Result<String, CommandError> {
        self.talk.stop_command();
        let had_question = self.talk.revoke_question(&self.user, &self.policy);
        // It starts the chat, and a later `/new` says so.
        self.order().chat().await?;
        let cancelled_own = queue::cancel_queued_for_route(self.gateway, &self.place).await;
        let route = &self.place.route;
        let thread = self.event.source.thread_id.as_deref();
        let running = self.bot.desk.talks.running();
        let others = running
            .into_iter()
            .filter(|(other, _)| is_same_chat(route, other, &self.event.source.chat_id, thread));
        let mut stopped = Vec::new();
        for (other, talk) in others {
            talk.revoke_question(&self.user, &self.policy);
            talk.stop();
            if talk.hand_over() {
                let channel = Arc::clone(self.channel);
                self.bot.desk.release(channel, Arc::clone(&talk));
            }
            let other_place = Place {
                route: other.clone(),
                scope: self.place.scope.clone(),
            };
            let _ = queue::cancel_queued_for_route(self.gateway, &other_place).await;
            self.gateway.agent.approvals().clear_session(&other);
            stopped.push(other);
        }
        if !stopped.is_empty() {
            info!(
                target: "gateway.run",
                "STOP (stop_command_chat_scope) by {route} — interrupted {} run(s): {}",
                stopped.len(), stopped.join(", ")
            );
        }
        let text = if had_question || cancelled_own > 0 || !stopped.is_empty() {
            "⚡ Stopped. You can continue this session."
        } else {
            "No active task to stop."
        };
        Ok(text.to_owned())
    }

    /// Asks before a command that throws messages away, unless the settings say that nobody wants the question.
    async fn confirm_first(self, command: Destructive) {
        let approvals = &self.now.choices.settings["approvals"];
        if approvals["destructive_slash_confirm"] == false {
            if command == Destructive::New {
                self.talk.stop_command();
            }
            let text = self.run_destructive(command, &self.event).await;
            return self.say_as_turn(text);
        }
        let title = format!("/{}", command.name());
        self.show(self.ask(Asks::Throw(command), title, command.question()));
    }

    async fn run_destructive(&self, command: Destructive, event: &MessageEvent) -> String {
        match command {
            Destructive::New => {
                self.talk.stop_turn();
                let _ = queue::cancel_queued_for_route(self.gateway, &self.place).await;
                let line = Line::of(event);
                let title = line.map_or_default(|line| line.args);
                let text = self.order().start_new(&title).await;
                self.hand_over();
                text
            }
            Destructive::Undo(_) => {
                let line = Line::of(event);
                let args = line.map_or_default(|line| line.args);
                match count_of(&args) {
                    Ok(turns) => self.order().undo(turns).await,
                    Err(word) => {
                        format!("Invalid count \"{word}\" — use /undo or /undo N.")
                    }
                }
            }
        }
    }

    /// Runs the command that waited for this answer.
    async fn run_confirmed(self, confirm: Confirm, said: Said) {
        match confirm.asks {
            Asks::Throw(command) => {
                let text = self.throw_after_question(command, &confirm.event, said);
                let text = text.await;
                self.say(text);
            }
            Asks::Switch(switch) if said == Said::Cancel => self.say(switch.refused()),
            Asks::Switch(switch) => self.run_apart(Slow::Switch(switch)),
        }
    }

    async fn throw_after_question(
        &self,
        command: Destructive,
        event: &MessageEvent,
        said: Said,
    ) -> String {
        if said == Said::Cancel {
            return format!("🟡 /{} cancelled. Conversation unchanged.", command.name());
        }
        let mut note = "";
        if said == Said::Always {
            let route = &self.place.route;
            info!(target: RUN, "User opted out of destructive slash confirm (session={route})");
            let path = vec!["approvals", "destructive_slash_confirm"];
            note = if self.order().save(path, false.into()).await.is_ok() {
                "\n\nℹ️ Future /clear, /new, /reset, and /undo will run without confirmation. Re-enable via `approvals.destructive_slash_confirm: true` in config.yaml."
            } else {
                warn!(
                    target: RUN,
                    "approvals.destructive_slash_confirm=false was not saved (config.yaml unwritable or ignored); the prompt stays on"
                );
                "\n\n⚠️ Could not save that preference (config.yaml is not writable), so /clear, /new, /reset, and /undo will ask again next time. To silence it permanently, set `approvals.destructive_slash_confirm: false` in config.yaml."
            };
        }
        let text = self.run_destructive(command, event).await;
        // The answer to `/new` has its own form, and Hermes adds the note only to a plain text.
        if command == Destructive::New {
            text
        } else {
            text + note
        }
    }

    // Messages while a turn runs.

    /// A bare `yes` or `no` answers the question about a dangerous command. Returns whether it did.
    fn answer_approval(&self) -> bool {
        if !self.event.allow_gateway_control || !self.waits_for_approval() {
            return false;
        }
        let word = super::strip(&self.event.text).to_lowercase();
        let known = APPROVAL_WORDS
            .iter()
            .find(|(words, _, _)| words.contains(&&*word));
        let Some((_, command, args)) = known else {
            return false;
        };
        let text = self.order().decide(*command, args);
        info!(
            target: RUN,
            "Approval response via plain text: session={} verb={} args='{args}'",
            self.place.route, command.name()
        );
        self.note(text);
        true
    }

    /// `_hm_busy_preempt` in `gateway/run_inbound.py`.
    fn message_beside_a_turn(self, row: Row) {
        let Some(doing) = self.talk.doing() else {
            return self.begin_again(row);
        };
        if self.answer_approval() {
            return;
        }
        if let Some(refusal) = refusal_at_the_end(self.gateway, true) {
            return self.note(refusal);
        }
        let mode = BusyMode::of(&self.now);
        let is_only_queued = self.event.kind == MessageKind::Text
            && mode != BusyMode::Steer
            && BusyMode::only_queues_text(&self.now);
        // Hermes has a second way for a command (`_handle_active_session_busy_message`), and it always says what happens.
        let is_quiet = is_only_queued
            || row == Row::Messages
                && (doing.is_starting
                    || mode == BusyMode::Interrupt && self.belongs_to_the_last(&doing));
        let done = (!is_quiet).then(|| self.join_the_turn(mode));
        if done.is_none() && doing.is_starting {
            self.tell_of_a_slow_start(&doing);
        }
        let ack = done.and_then(|done| self.ack_if_due(done, Some(&doing)));
        if matches!(done, Some(Joined::Steered | Joined::Redirected)) {
            return self.note(ack.unwrap_or_default());
        }
        let interrupts = done == Some(Joined::Interrupts);
        if row == Row::Messages {
            return self.enqueue_admit(None, false, ack, interrupts);
        }
        self.note(ack.unwrap_or_default());
        let waits = if interrupts {
            self.talk.interrupt_with(&self.event)
        } else {
            self.talk.wait(&self.event)
        };
        match waits {
            Waits::Queued => {}
            Waits::Full => self.refuse_when_full(),
            Waits::NoTurn => self.begin_again(row),
        }
    }

    /// The turn that had the conversation ended in this moment.
    fn begin_again(self, row: Row) {
        match row {
            Row::Messages => self.start_turn(),
            Row::Commands => self.bot.desk.take(Arc::clone(self.channel), self.event),
        }
    }

    /// What the chat hears about a message that came while the conversation was busy. Another bot gets no notice, because
    /// it would answer it.
    fn ack_if_due(&self, done: Joined, doing: Option<&Doing>) -> Option<String> {
        let is_due = Busy::is_told(&self.now)
            && (done != Joined::Steered || self.shows_steer_acks())
            && self.talk.may_notice()
            && !self.event.source.is_bot;
        is_due.then(|| self.ack(done, doing))
    }

    /// `pending_setup_busy_notice` in `gateway/run_turn_setup_guard.py`.
    fn tell_of_a_slow_start(&self, doing: &Doing) {
        const USUAL: f64 = 300.0;
        let limit = self.now.variable("HERMES_SESSION_STALL_TIMEOUT");
        let limit = limit.map_or(USUAL, |text| text.trim().parse().unwrap_or(USUAL));
        let waited = doing.since.elapsed().unwrap_or_default();
        if Busy::is_told(&self.now)
            && !self.event.source.is_bot
            && limit > 0.0
            && waited.as_secs_f64() >= limit
            && self.talk.may_notice()
        {
            self.note(format!(
                "⏳ Still starting this turn ({} min, no agent activity yet). Your message is queued. Use /stop to cancel it and everything queued.",
                (waited.as_secs() / 60).max(1)
            ));
        }
    }

    /// Gives a plain text to the turn that runs, if the settings want it (`_resolve_busy_steer_or_redirect`).
    fn join_the_turn(&self, mode: BusyMode) -> Joined {
        let (way, taken, else_) = match mode {
            BusyMode::Queue => return Joined::Queued,
            BusyMode::Steer => (Way::Steer, Joined::Steered, Joined::Queued),
            BusyMode::Interrupt => (Way::Redirect, Joined::Redirected, Joined::Interrupts),
        };
        let text = super::strip(&self.event.text);
        let is_plain = self.event.kind == MessageKind::Text && self.event.attachments.is_empty();
        if is_plain && !text.is_empty() && self.talk.give(way, &self.with_origin(text), &self.event)
        {
            taken
        } else {
            else_
        }
    }

    fn with_origin(&self, text: &str) -> String {
        let hides_ids = self.now.choices.hides_ids;
        with_origin(text, &self.event, &self.now.profile, hides_ids)
    }

    fn shows_steer_acks(&self) -> bool {
        let set = self.now.variable("HERMES_GATEWAY_BUSY_STEER_ACK_ENABLED");
        set.map_or_else(
            || {
                let display = Display::new(self.now.choices.settings.clone());
                display.is_on(Switch::SaysThatItSteered)
            },
            |set| ["1", "true", "yes", "on"].contains(&&*set.trim().to_lowercase()),
        )
    }

    /// A text or voice message of the first seconds of a turn never stops it (`_hm_in_telegram_grace`).
    fn belongs_to_the_last(&self, doing: &Doing) -> bool {
        const USUAL: f64 = 3.0;
        let set = self.now.variable("HERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS");
        let grace = set.map_or(USUAL, |text| text.trim().parse().unwrap_or(USUAL));
        let is_words = match self.event.kind {
            MessageKind::Text => self.event.attachments.is_empty(),
            MessageKind::Voice => true,
            _ => false,
        };
        // An edited message keeps the time of the first one, and its change has a time of its own.
        let changed = match &self.event.raw {
            RawMessage::Json(update) => update["edit_date"].as_f64(),
            _ => None,
        };
        let written = changed.unwrap_or_else(|| seconds_of(self.event.timestamp));
        // Telegram gives the time in whole seconds, so a message can seem to be older than the turn.
        let after = written - seconds_of(doing.since);
        is_words && grace > 0.0 && (-1.0..=grace).contains(&after)
    }

    fn ack(&self, done: Joined, doing: Option<&Doing>) -> String {
        let display = Display::new(self.now.choices.settings.clone());
        let mut detail = Vec::new();
        if let Some(doing) = doing.filter(|doing| !doing.is_starting)
            && display.is_on(Switch::ShowsBusyDetail)
        {
            let minutes = doing.since.elapsed().unwrap_or_default().as_secs() / 60;
            if minutes > 0 {
                detail.push(format!("{minutes} min elapsed"));
            }
            detail.extend(doing.tool.as_ref().map(|tool| format!("running: {tool}")));
        }
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(" ({})", detail.join(", "))
        };
        match done {
            Joined::Interrupts => format!(
                "⚡ Interrupting current task{detail}. I'll respond to your message shortly."
            ),
            Joined::Queued => format!(
                "⏳ Queued for the next turn{detail}. I'll respond once the current task finishes."
            ),
            Joined::Steered => format!(
                "⏩ Steered into current run{detail}. Your message arrives after the next tool call."
            ),
            Joined::Redirected => {
                format!("↪ Redirected current run{detail}. I'll adjust using your correction.")
            }
        }
    }
}

/// Where a message waits for its turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    /// For a text that is a command, and that nothing runs beside a turn. It is not saved.
    Commands,
    Messages,
}

/// What a message does to the turn that runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joined {
    Steered,
    Redirected,
    /// It stops the turn and runs after it.
    Interrupts,
    Queued,
}

/// Without its command word, a message is again what its files make it.
fn kind_of(event: &MessageEvent) -> MessageKind {
    if event.kind == MessageKind::Command {
        MessageKind::Text
    } else {
        event.kind
    }
}

fn unknown(name: &str) -> String {
    warn!(target: RUN, "Unrecognized slash command /{name} from telegram — replying with unknown-command notice");
    format!(
        "Unknown command `/{name}`. Type /help to see what's available, or resend without the leading slash to send as a regular message."
    )
}

fn cannot_run_now(name: &str) -> String {
    format!(
        "⏳ Agent is running — `/{name}` can't run mid-turn. Wait for the current response or `/stop` first."
    )
}

fn not_available(name: &str) -> String {
    format!("`/{name}` is not available in ferrmes yet.")
}

/// How many turns `/undo` takes back, or the word that is no number.
fn count_of(args: &str) -> Result<usize, &str> {
    let Some(word) = args.split_whitespace().next() else {
        return Ok(1);
    };
    let count = python_int(word).ok_or(word)?;
    Ok(usize::try_from(count.max(1)).unwrap_or(usize::MAX))
}

/// `approvals.approvers`. Without it, each person who may write can answer.
fn approvers_of(list: &Value) -> Vec<String> {
    let text = |value: &Value| match value {
        Value::String(text) => text.trim().to_owned(),
        value => value.to_string(),
    };
    let all: Vec<String> = match list {
        Value::Null => vec!["*".to_owned()],
        Value::Array(all) => all.iter().map(text).collect(),
        Value::String(all) => all.split(',').map(|one| one.trim().to_owned()).collect(),
        other => vec![text(other)],
    };
    all.into_iter().filter(|one| !one.is_empty()).collect()
}

/// Whether `/stop` in the conversation `own` also ends the turn of `other`: both are in the same chat, and a stop
/// inside a topic reaches only the turns of this topic and those without a topic.
fn is_same_chat(own: &str, other: &str, chat: &str, thread: Option<&str>) -> bool {
    let mut parts = own.split(':');
    let name = [parts.next(), parts.next(), parts.next()];
    let mut others = other.split(':');
    if own == other || name != [others.next(), others.next(), others.next()] {
        return false;
    }
    let _kind = others.next();
    if others.next() != Some(chat) {
        return false;
    }
    // The part after the topic can be a person, and the number of a person can be the one of a topic.
    match (thread.filter(|thread| !thread.is_empty()), others.next()) {
        (Some(thread), Some(other)) => other == thread,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `_same_chat_key_slots` in `gateway/run_busy.py` of Hermes.
    #[test]
    fn a_stop_reaches_the_turns_of_its_chat() {
        let own = "agent:main:telegram:group:-1:5";
        for (other, thread, is_reached) in [
            ("agent:main:telegram:group:-1:5", Some("5"), false),
            ("agent:main:telegram:group:-1:5:77", Some("5"), true),
            ("agent:main:telegram:group:-1:6", Some("5"), false),
            ("agent:main:telegram:group:-1", Some("5"), true),
            ("agent:main:telegram:group:-1:6", None, true),
            ("agent:main:telegram:group:-2:5", Some("5"), false),
            ("agent:work:telegram:group:-1:5:77", Some("5"), false),
        ] {
            assert_eq!(
                is_same_chat(own, other, "-1", thread),
                is_reached,
                "{other} {thread:?}"
            );
        }
    }

    /// The patterns for a restart in `gateway/platforms/base.py` of Hermes, with the name of ferrmes.
    #[test]
    fn only_a_whole_direct_message_asks_for_a_restart() {
        for (kind, text, is_asked) in [
            (ChatKind::Direct, " Restart the gateway. ", true),
            (ChatKind::Direct, "restart ferrmes", true),
            (ChatKind::Direct, "please restart hermes gateway!", true),
            (ChatKind::Direct, "How do I restart the gateway?", false),
            (ChatKind::Group, "restart the gateway", false),
        ] {
            let mut source =
                ferrmes_channels::SessionSource::new(ferrmes_channels::Platform::Telegram, "1");
            source.chat_kind = kind;
            let raw = RawMessage::None;
            let mut event = MessageEvent::new(source, text, MessageKind::Text, raw);
            coerce_restart(&mut event);
            assert_eq!(event.text == "/restart", is_asked, "{text}");
        }
    }
}
