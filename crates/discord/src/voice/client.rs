//! The bot in a voice channel of a server.

use super::{
    lock,
    play::{self, Source},
    receiver::Receiver,
};
use crate::{
    bridge::Door,
    client::{Core, VoiceNews},
    error::{Error, Kind, Result},
    gateway::{Backoff, random},
    model::{Channel, Id, id_in, text_in},
};
use async_trait::async_trait;
use serde_json::{Value, json};
use songbird::{
    Call, Config, CoreEvent, Event, EventContext, EventHandler, TrackEvent,
    error::{JoinError, JoinResult},
    events::context_data::{DisconnectData, DisconnectReason, RtpData},
    id::{ChannelId, GuildId, UserId},
    model::CloseCode,
    shards::{Shard, VoiceUpdate},
    tracks::{PlayMode, TrackHandle},
};
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU64,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    task::AbortHandle,
    time::timeout,
};

/// The time for a join, a move or a goodbye.
const WAIT: Duration = Duration::from_secs(30);
/// The last bytes of sound that is encrypted for the people in the channel. The byte before them is the length of the
/// end part, which is at least 11 bytes long. See <https://daveprotocol.com/#protocol-frame-check>.
const SEALED: &[u8] = &[0xfa, 0xfa];

/// What to do when a sound ends, with the error that ended it.
pub type After = Box<dyn FnOnce(Option<String>) + Send>;

struct Player {
    source: Arc<dyn Source>,
    handle: Option<TrackHandle>,
    after: Option<After>,
}

pub struct VoiceClient {
    core: Weak<Core>,
    guild: Id,
    channel: Mutex<Arc<Channel>>,
    call: tokio::sync::Mutex<Call>,
    is_connected: watch::Sender<bool>,
    /// Whether Discord says that the bot is in no voice channel.
    is_out: watch::Sender<bool>,
    /// Whether the bot said goodbye.
    has_left: watch::Sender<bool>,
    /// The ways to the voice server. An old one stays until songbird has the new one.
    doors: Mutex<Vec<Door>>,
    player: Arc<Mutex<Option<Player>>>,
    receiver: Mutex<Option<Arc<Receiver>>>,
    /// Who speaks in which stream, as Discord said it.
    speakers: Mutex<HashMap<u32, Id>>,
    /// The same as a guess of the bot, on its way to songbird.
    guesses: Mutex<HashSet<(u32, Id)>>,
    listening: Mutex<Option<AbortHandle>>,
    me: Weak<Self>,
}

/// The way of songbird to the live connection.
struct Asker(Weak<Core>);

#[async_trait]
impl VoiceUpdate for Asker {
    async fn update_voice_state(
        &self,
        guild: GuildId,
        channel: Option<ChannelId>,
        is_deaf: bool,
        is_mute: bool,
    ) -> JoinResult<()> {
        let link = self.0.upgrade().and_then(|core| core.link());
        let link = link.ok_or(JoinError::NoSender)?;
        let channel = channel.map(|channel| channel.0.get());
        link.voice_state(guild.0.get(), channel, is_mute, is_deaf)
            .map_err(|_| JoinError::NoSender)
    }
}

/// What songbird tells the client.
#[derive(Clone)]
struct Ear(Weak<VoiceClient>);

#[async_trait]
impl EventHandler for Ear {
    async fn act(&self, happened: &EventContext<'_>) -> Option<Event> {
        let client = self.0.upgrade()?;
        match happened {
            EventContext::RtpPacket(packet) => client.take_sound(packet),
            EventContext::SpeakingStateUpdate(speaks) => {
                let speaker = speaks.user_id?.0;
                client.take_speaker(speaks.ssrc, speaker);
            }
            EventContext::DriverConnect(_) | EventContext::DriverReconnect(_) => {
                let mut doors = lock(&client.doors);
                let old = doors.len().saturating_sub(1);
                doors.drain(..old);
                client.is_connected.send_replace(true);
            }
            EventContext::DriverDisconnect(end) => client.take_end(end),
            _ => {}
        }
        None
    }
}

fn number(id: Id) -> Result<NonZeroU64> {
    NonZeroU64::new(id).ok_or_else(|| Error::new(Kind::Value, "0 is no id"))
}

fn not_joined(error: &JoinError) -> Error {
    let cause = std::error::Error::source(error).map(|cause| format!(": {cause}"));
    Error::new(
        Kind::Connection,
        format!("{error}{}", cause.unwrap_or_default()),
    )
}

impl VoiceClient {
    /// Goes into this channel. One server has one voice client.
    pub async fn connect(channel: &Arc<Channel>) -> Result<Arc<Self>> {
        let gone = || Error::new(Kind::Client, "This channel has no server");
        let core = channel.core().ok_or_else(gone)?;
        let guild = channel.guild_id.ok_or_else(gone)?;
        let user = core.own_id().ok_or_else(gone)?;
        let news = core
            .watch_voice(guild)
            .ok_or_else(|| Error::new(Kind::Client, "Already connected to a voice channel."))?;
        let client = Self::new(&core, channel, (number(guild)?, number(user)?), news).await;
        tracing::info!("Connecting to voice...");
        let joined = timeout(WAIT, client.join(channel.id)).await;
        let error = match joined {
            Ok(Ok(())) => {
                tracing::info!("Voice connection complete.");
                return Ok(client);
            }
            Ok(Err(error)) => error,
            Err(_) => {
                tracing::info!("Timed out connecting to voice");
                Error::new(Kind::Timeout, "")
            }
        };
        client.disconnect().await;
        Err(error)
    }

    async fn new(
        core: &Arc<Core>,
        channel: &Arc<Channel>,
        (guild, user): (NonZeroU64, NonZeroU64),
        news: mpsc::UnboundedReceiver<VoiceNews>,
    ) -> Arc<Self> {
        let shard = Shard::Generic(Arc::new(Asker(Arc::downgrade(core))));
        // `connect` has the limit for the whole join.
        let config = Config::default().gateway_timeout(None);
        let client = Arc::new_cyclic(|me| Self {
            core: Arc::downgrade(core),
            guild: guild.get(),
            channel: Mutex::new(Arc::clone(channel)),
            call: Call::from_config(GuildId(guild), shard, UserId(user), config).into(),
            is_connected: watch::Sender::new(false),
            is_out: watch::Sender::new(false),
            has_left: watch::Sender::new(false),
            doors: Mutex::default(),
            player: Arc::default(),
            receiver: Mutex::default(),
            speakers: Mutex::default(),
            guesses: Mutex::default(),
            listening: Mutex::default(),
            me: Weak::clone(me),
        });
        let ear = Ear(Weak::clone(&client.me));
        let mut call = client.call.lock().await;
        for event in [
            CoreEvent::RtpPacket,
            CoreEvent::SpeakingStateUpdate,
            CoreEvent::DriverConnect,
            CoreEvent::DriverReconnect,
            CoreEvent::DriverDisconnect,
        ] {
            call.add_global_event(event.into(), ear.clone());
        }
        drop(call);
        let listening = tokio::spawn(Self::listen_to_news(Weak::clone(&client.me), news));
        *lock(&client.listening) = Some(listening.abort_handle());
        client
    }

    async fn listen_to_news(me: Weak<Self>, mut news: mpsc::UnboundedReceiver<VoiceNews>) {
        while let Some(news) = news.recv().await {
            let Some(client) = me.upgrade() else {
                return;
            };
            match news {
                VoiceNews::State(data) => client.take_state(&data).await,
                VoiceNews::Server(data) => client.take_server(&data).await,
            }
        }
    }

    /// Discord said where the bot is.
    async fn take_state(self: &Arc<Self>, data: &Value) {
        let Some(channel) = id_in(data, "channel_id") else {
            self.is_out.send_replace(true);
            if !*self.has_left.borrow() {
                tracing::debug!("We were externally disconnected from voice.");
                let client = Arc::clone(self);
                tokio::spawn(async move { client.disconnect().await });
            }
            return;
        };
        self.is_out.send_replace(false);
        if let Some(channel) = self.core.upgrade().and_then(|core| core.channel(channel)) {
            *lock(&self.channel) = channel;
        }
        let (Some(session), Ok(channel)) = (text_in(data, "session_id"), number(channel)) else {
            return;
        };
        let mut call = self.call.lock().await;
        call.update_state(session, Some(ChannelId(channel)));
    }

    /// Discord gave the bot a voice server.
    async fn take_server(&self, data: &Value) {
        let (token, server) = (text_in(data, "token"), text_in(data, "endpoint"));
        let (Some(token), Some(server), Some(core)) = (token, server, self.core.upgrade()) else {
            tracing::warn!("Awaiting endpoint... Discord has no voice server for us now.");
            return;
        };
        let server = server.strip_prefix("wss://").unwrap_or(&server);
        let url = format!("wss://{server}/?v=8");
        let door = match Door::open(core.http.net().clone(), url).await {
            Ok(door) => door,
            Err(error) => {
                tracing::warn!("Cannot open a way to the voice server: {error}");
                return;
            }
        };
        let address = door.address.clone();
        lock(&self.doors).push(door);
        let mut call = self.call.lock().await;
        call.update_server(address, token);
    }

    async fn join(&self, channel: Id) -> Result<()> {
        let channel = ChannelId(number(channel)?);
        let joining = self.call.lock().await.join(channel).await;
        let joined = match joining {
            Ok(joining) => joining.await,
            Err(error) => Err(error),
        };
        joined.map_err(|error| not_joined(&error))?;
        self.is_connected.send_replace(true);
        Ok(())
    }

    /// Goes into another channel of the same server.
    pub async fn move_to(&self, channel: &Channel) {
        if self.channel().id == channel.id {
            return;
        }
        self.is_connected.send_replace(false);
        match timeout(WAIT, self.join(channel.id)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("Could not move to channel {}: {error}", channel.id),
            Err(_) => tracing::warn!(
                "Timed out trying to move to channel {} in guild {}",
                channel.id,
                self.guild
            ),
        }
    }

    /// Goes out of the voice channel and waits until Discord says so.
    pub async fn disconnect(&self) {
        let is_first = !self.has_left.send_replace(true);
        self.stop();
        self.is_connected.send_replace(false);
        let left = self.call.lock().await.leave().await;
        if left.is_ok() && is_first {
            let mut is_out = self.is_out.subscribe();
            if timeout(WAIT, is_out.wait_for(|is_out| *is_out))
                .await
                .is_err()
            {
                tracing::debug!("Timed out waiting for voice disconnection confirmation");
            }
        }
        if is_first {
            lock(&self.doors).clear();
            if let Some(core) = self.core.upgrade() {
                core.forget_voice(self.guild);
            }
            if let Some(listening) = lock(&self.listening).take() {
                listening.abort();
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        *self.is_connected.borrow()
    }

    pub fn channel(&self) -> Arc<Channel> {
        Arc::clone(&lock(&self.channel))
    }

    pub fn core(&self) -> Option<Arc<Core>> {
        self.core.upgrade()
    }

    /// The connection is gone, and songbird does not open it again.
    fn take_end(&self, end: &DisconnectData<'_>) {
        let has_left = *self.has_left.borrow();
        // `connect` has the error of a first connection.
        let was_connected = self.is_connected.send_replace(false);
        if has_left || !was_connected || end.reason == Some(DisconnectReason::Requested) {
            return;
        }
        let Some(client) = self.me.upgrade() else {
            return;
        };
        let code = match end.reason {
            Some(DisconnectReason::WsClosed(code)) => code,
            _ => None,
        };
        tokio::spawn(async move { client.go_on(code).await });
    }

    /// Finds the way back into the channel, or gives up.
    async fn go_on(&self, code: Option<CloseCode>) {
        let mut is_connected = self.is_connected.subscribe();
        match code {
            Some(CloseCode::Disconnected | CloseCode::CallTerminated) => {
                tracing::info!("Disconnected from voice by force... potentially reconnecting.");
                // After a move, Discord sends the next voice server, and songbird connects to it.
                let back = is_connected.wait_for(|is_connected| *is_connected);
                if timeout(WAIT, back).await.is_err() {
                    tracing::info!("Reconnect was unsuccessful, disconnecting from voice.");
                    self.disconnect().await;
                }
            }
            Some(CloseCode::RateLimited) => {
                tracing::warn!("We are being ratelimited while trying to connect to voice.");
                self.disconnect().await;
            }
            _ => self.come_back().await,
        }
    }

    async fn come_back(&self) {
        let mut pause = Backoff::default();
        let mut has_left = self.has_left.subscribe();
        loop {
            let wait = pause.pause(random());
            tracing::error!(
                "Disconnected from voice... Reconnecting in {:.2}s.",
                wait.as_secs_f64()
            );
            if timeout(wait, has_left.wait_for(|has_left| *has_left))
                .await
                .is_ok()
            {
                return;
            }
            if let Err(error) = self.call.lock().await.leave().await {
                tracing::debug!("Cannot leave the voice channel: {error}");
            }
            match timeout(WAIT, self.join(self.channel().id)).await {
                Ok(Ok(())) => return,
                Ok(Err(error)) => tracing::warn!("Could not connect to voice: {error}"),
                Err(_) => tracing::warn!("Could not connect to voice... Retrying..."),
            }
        }
    }

    /// Plays a sound. `after` runs at its end.
    pub async fn play(&self, source: Arc<dyn Source>, after: After) -> Result<()> {
        if !self.is_connected() {
            return Err(Error::new(Kind::Client, "Not connected to voice."));
        }
        {
            let mut player = lock(&self.player);
            if player.is_some() {
                return Err(Error::new(Kind::Client, "Already playing audio."));
            }
            *player = Some(Player {
                source: Arc::clone(&source),
                handle: None,
                after: Some(after),
            });
        }
        let handle = self.call.lock().await.play_input(play::input(source));
        let over = Over(Arc::downgrade(&self.player), handle.uuid());
        for event in [TrackEvent::Error, TrackEvent::End] {
            if let Err(error) = handle.add_event(event.into(), over.clone()) {
                tracing::debug!("The sound is over already: {error}");
            }
        }
        if let Some(player) = &mut *lock(&self.player) {
            player.handle = Some(handle);
        }
        Ok(())
    }

    pub fn is_playing(&self) -> bool {
        lock(&self.player).is_some()
    }

    /// Ends the sound of now.
    pub fn stop(&self) {
        let player = lock(&self.player).take();
        if let Some(player) = player {
            player.end(None);
        }
    }

    /// Gives all sound of the channel to this receiver, or to nobody.
    pub fn give_sound_to(&self, receiver: Option<Arc<Receiver>>) {
        if let Some(receiver) = &receiver {
            receiver.start(lock(&self.speakers).clone());
        }
        *lock(&self.receiver) = receiver;
    }

    fn take_speaker(&self, stream: u32, speaker: Id) {
        if lock(&self.guesses).remove(&(stream, speaker)) {
            return;
        }
        tracing::info!("SPEAKING event: ssrc={stream} -> user={speaker}");
        lock(&self.speakers).insert(stream, speaker);
        if let Some(receiver) = &*lock(&self.receiver) {
            receiver.name_speaker(stream, speaker);
        }
    }

    fn take_sound(&self, packet: &RtpData) {
        let Some(receiver) = lock(&self.receiver).clone() else {
            return;
        };
        let packet_of = packet.rtp();
        let (stream, whole) = (
            packet_of.get_ssrc(),
            songbird::packet::Packet::payload(&packet_of),
        );
        let end = whole.len().saturating_sub(packet.payload_end_pad);
        let Some(sound) = whole.get(packet.payload_offset..end) else {
            return;
        };
        // songbird opened the sound of each speaker that it knows.
        let is_sealed = sound
            .strip_suffix(SEALED)
            .and_then(|sound| sound.last())
            .is_some_and(|length| (11..=sound.len()).contains(&usize::from(*length)));
        let sound = (!is_sealed).then_some(sound);
        let only = || self.only_speaker(&receiver);
        if let Some(speaker) = receiver.hear(stream, sound, only, Instant::now())
            && is_sealed
            && lock(&self.guesses).insert((stream, speaker))
            && let Some(door) = lock(&self.doors).last()
        {
            // songbird can open the sound of this stream as soon as it knows the speaker.
            let speaks = json!({"speaking": 1, "ssrc": stream, "user_id": speaker.to_string()});
            door.say(json!({"op": 5, "d": speaks}).to_string());
        }
    }

    /// The only other person in the channel, if the bot may hear that person. Only that person can speak then.
    fn only_speaker(&self, receiver: &Receiver) -> Option<Id> {
        let own = self.core.upgrade()?.own_id();
        let channel = self.channel();
        let mut present = channel.voice_states();
        present.retain(|(id, _)| Some(*id) != own);
        let mut members = channel.voice_members();
        members.retain(|member| Some(member.user.id) != own);
        let ([(only, _)], [member]) = (present.as_slice(), members.as_slice()) else {
            return None;
        };
        (member.user.id == *only
            && !member.user.data.read(|user| user.bot)
            && (receiver.allowed)(*only))
        .then_some(*only)
    }
}

impl Drop for VoiceClient {
    fn drop(&mut self) {
        if let Some(listening) = lock(&self.listening).take() {
            listening.abort();
        }
    }
}

impl Player {
    fn end(self, error: Option<String>) {
        if let Some(handle) = &self.handle
            && let Err(error) = handle.stop()
        {
            tracing::debug!("The sound is over already: {error}");
        }
        self.source.cleanup();
        if let Some(after) = self.after {
            after(error);
        }
    }
}

/// songbird calls this at the end of a sound.
#[derive(Clone)]
struct Over(Weak<Mutex<Option<Player>>>, uuid::Uuid);

#[async_trait]
impl EventHandler for Over {
    async fn act(&self, happened: &EventContext<'_>) -> Option<Event> {
        let EventContext::Track([(state, _), ..]) = happened else {
            return None;
        };
        let error = match &state.playing {
            PlayMode::Errored(error) => Some(error.to_string()),
            _ => None,
        };
        let player = self.0.upgrade()?;
        let ended = lock(&player).take_if(|player| {
            let handle = player.handle.as_ref();
            handle.is_none_or(|handle| handle.uuid() == self.1)
        });
        if let Some(ended) = ended {
            ended.end(error);
        }
        None
    }
}
