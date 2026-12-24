"""A false Discord with a server and a voice channel. A person speaks there as a tone, and the bot answers with a tone.
The programs `false_ears` and `false_mouth` make text from a sound and a sound from text."""
import array
import contextlib
import itertools
import json
import math
import os
import socket
import stat
import struct
import sys
import tempfile
import threading
import time
import wave
from pathlib import Path

from chat_server import PATIENCE
from false_discord import ANN, BOT, CHAT, Discord

SERVER, VOICE, TALK = "700000000000000010", "700000000000000011", CHAT
HOST = "voice.discord.media"
RATE, FRAME = 48000, 960
KEY, MODE = bytes(range(32)), "aead_xchacha20_poly1305_rtpsize"
BOT_STREAM, ANN_STREAM = 1001, 2002


def tone(height, seconds, rate=RATE, ears=2):
    sound = array.array("h")
    for place in range(round(rate * seconds)):
        sound.extend([round(12000 * math.sin(math.tau * height * place / rate))] * ears)
    return sound


def height_and_seconds(sound, rate):
    """What a sound with one ear is: the height of its tone, and its length without the silent parts."""
    window = rate // 50
    parts = [sound[place:place + window] for place in range(0, len(sound), window)]
    loud = [part for part in parts if max(map(abs, part), default=0) > 3000]
    middle = list(itertools.chain(*loud[1:-1]))  # the first and the last part can begin or end in the middle
    turns = sum((one < 0) != (two < 0) for one, two in itertools.pairwise(middle))
    height = turns / 2 / len(middle) * rate if middle else 0
    return round(height, -1), round(len(loud) / 50, 1)


def ears(source, target):
    with wave.open(source) as file:
        rate, count = file.getframerate(), file.getnchannels()
        sound = array.array("h", file.readframes(file.getnframes()))[::count]
    height, seconds = height_and_seconds(sound, rate)
    Path(target).write_text(f"I am a tone of {height:.0f} for {seconds} seconds, with {count} ears at {rate}")


def mouth(source, target):
    """The height of the tone says how long the text is."""
    size = len(Path(source).read_text().strip())
    with wave.open(target, "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(tone(400 + 10 * size, 0.6, ears=1).tobytes())


class VoiceDiscord(Discord):
    """Ann is in the voice channel from the start."""

    REPLIES = {}

    def __init__(self):
        super().__init__()
        here = f"http://127.0.0.1:{self.port}"
        hosts = json.loads(self.env["FERRMES_FALSE_HOSTS"]) | {HOST: here}
        self.env |= {"FERRMES_FALSE_HOSTS": json.dumps(hosts), "FALSE_DISCORD_VOICE": HOST,
                     "DISCORD_COMMAND_SYNC_POLICY": "bulk"}
        self.heard, self.far, self.voice, self.streams = [], None, None, 0
        self.udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.udp.bind(("127.0.0.1", 0))
        threading.Thread(target=self.hear, daemon=True).start()
        self.folder = tempfile.TemporaryDirectory(prefix="false_voice.")
        programs = {}
        for name in ("ears", "mouth"):
            program = Path(self.folder.name) / name
            program.write_text(f"#!/bin/sh\nexec {sys.executable} {__file__} {name} \"$@\"\n")
            program.chmod(program.stat().st_mode | stat.S_IXUSR)
            programs[name] = {"type": "command", "command": f"{program} {{input_path}} {{output_path}}", "output_format": "wav"}
        programs["ears"]["output_format"] = "txt"
        self.more_settings = {
            "stt": {"enabled": True, "provider": "ears", "providers": {"ears": programs["ears"]}},
            "tts": {"provider": "mouth", "providers": {"mouth": programs["mouth"]}}}

    # The connection for the events

    def talk(self, line):
        if "v=8" in line.path:
            return self.talk_in_voice(line)
        return super().talk(line)

    def member(self, person):
        return {"user": person, "nick": None, "avatar": None, "roles": [], "joined_at": "2026-01-01T00:00:00+00:00",
                "premium_since": None, "deaf": False, "mute": False, "flags": 0, "pending": False}

    def state(self, person, channel):
        return {"guild_id": SERVER, "channel_id": channel, "user_id": person["id"], "session_id": f"of-{person['username']}",
                "member": self.member(person), "deaf": False, "mute": False, "self_deaf": False, "self_mute": False,
                "self_video": False, "suppress": False, "request_to_speak_timestamp": None}

    def happens(self, kind, what):
        if kind == "READY":
            what = {**what, "guilds": [{"id": SERVER, "unavailable": True}]}
        super().happens(kind, what)
        if kind == "READY":
            state = self.state(ANN, VOICE)
            del state["guild_id"]
            channel = {"guild_id": SERVER, "permission_overwrites": [], "nsfw": False, "parent_id": None, "flags": 0}
            super().happens("GUILD_CREATE", {
                "id": SERVER, "name": "Team", "icon": None, "owner_id": ANN["id"], "region": None, "afk_channel_id": None,
                "afk_timeout": 300, "verification_level": 0, "default_message_notifications": 0,
                "explicit_content_filter": 0, "emojis": [], "stickers": [], "features": [], "mfa_level": 0,
                "system_channel_id": None, "system_channel_flags": 0, "rules_channel_id": None, "vanity_url_code": None,
                "description": None, "banner": None, "premium_tier": 0, "preferred_locale": "en-US", "nsfw_level": 0,
                "public_updates_channel_id": None, "safety_alerts_channel_id": None, "premium_progress_bar_enabled": False,
                "roles": [{"id": SERVER, "name": "@everyone", "color": 0, "hoist": False, "icon": None, "position": 0,
                           "permissions": str((1 << 50) - 1), "managed": False, "mentionable": False, "flags": 0}],
                "channels": [
                    {**channel, "id": TALK, "type": 0, "name": "talk", "position": 0, "topic": None, "last_message_id": None},
                    {**channel, "id": VOICE, "type": 2, "name": "Voice", "position": 1, "bitrate": 64000, "user_limit": 0,
                     "rtc_region": None}],
                "members": [self.member(ANN), self.member(BOT)], "member_count": 2, "threads": [], "presences": [],
                "voice_states": [state], "stage_instances": [], "guild_scheduled_events": [], "joined_at":
                "2026-01-01T00:00:00+00:00", "large": False, "unavailable": False})

    def asks(self, message):
        """The bot goes to a voice channel, or leaves it."""
        if message["op"] != 4:
            return
        # Discord reads a number and a text with the number as the same id.
        what = {name: int(value) if name.endswith("_id") and value else value for name, value in message["d"].items()}
        with self.change:
            self.note("voice", **what)
            self.change.notify_all()
        super().happens("VOICE_STATE_UPDATE", self.state(BOT, what["channel_id"] and str(what["channel_id"])))
        if what["channel_id"]:
            super().happens("VOICE_SERVER_UPDATE", {"token": "voice-1", "guild_id": SERVER, "endpoint": f"{HOST}:443"})

    def message(self, author, number, **more):
        more = {"channel_type": 0, **more}
        if author is ANN:
            member = self.member(ANN)
            del member["user"]
            more |= {"guild_id": SERVER, "member": member}
        return super().message(author, number, **more)

    def _acts(self, kind, data, **more):
        channel = {"id": TALK, "type": 0, "guild_id": SERVER, "name": "talk", "position": 0, "permission_overwrites": [],
                   "nsfw": False, "parent_id": None, "permissions": str((1 << 50) - 1), "flags": 0}
        super()._acts(kind, data, guild_id=SERVER, channel=channel, context=0,
                      member={**self.member(ANN), "permissions": str((1 << 50) - 1)}, **more)

    # The connection for the voice

    def talk_in_voice(self, line):
        line.send({"op": 8, "d": {"heartbeat_interval": 13750, "v": 8}})
        for message in line:
            what = message["d"]
            match message["op"]:
                case 0:
                    self.voice = line
                    self.far = None
                    self.note_voice("identify", {name: what[name] for name in ("server_id", "user_id", "session_id", "token")})
                    line.send({"op": 2, "d": {"ssrc": BOT_STREAM, "ip": "127.0.0.1", "port": self.udp.getsockname()[1],
                                              "modes": [MODE]}})
                case 1:
                    self.note_voice("protocol", {"mode": what["data"]["mode"], "protocol": what["protocol"]})
                    line.send({"op": 11, "d": {"user_ids": [ANN["id"]]}, "seq": 1})
                    line.send({"op": 4, "d": {"mode": MODE, "secret_key": [*KEY], "dave_protocol_version": 0}, "seq": 2})
                case 3:
                    line.send({"op": 6, "d": {"t": what["t"]}})
                case 5:
                    self.note_voice("speaking", what)
        with self.change:
            self.note("voice", closed=True)
            self.voice = None
            self.change.notify_all()

    def note_voice(self, kind, what):
        with self.change:
            self.note("voice", kind=kind, **what)
            self.change.notify_all()

    # These two need packages of Hermes, and only the cases with a voice use them.

    def hear(self):
        from discord.opus import Decoder
        from nacl.bindings import crypto_aead_xchacha20poly1305_ietf_decrypt as unlock
        decoder = Decoder()
        while True:
            try:
                data, far = self.udp.recvfrom(4096)
            except OSError:
                return
            if len(data) == 74 and data[:4] == b"\0\1\0\x46":
                self.far = far
                self.udp.sendto(struct.pack(">HHI64sH", 2, 70, BOT_STREAM, b"127.0.0.1", far[1]), far)
            elif len(data) > 12 and data[1] == 0x78:
                size = 12 + 4 * (data[0] & 15) + (4 if data[0] & 16 else 0)
                sound = unlock(data[size:-4], data[:size], data[-4:] + bytes(20), KEY)
                if data[0] & 16:
                    sound = sound[4 * int.from_bytes(data[size - 2:size]):]
                if sound != b"\xf8\xff\xfe":
                    with self.change:
                        self.heard.append((time.monotonic(), decoder.decode(sound, fec=False)))
                        self.change.notify_all()

    def speaks(self, height, seconds):
        """Ann speaks."""
        from discord.opus import Encoder
        from nacl.bindings import crypto_aead_xchacha20poly1305_ietf_encrypt as lock
        with self.change:
            assert self.change.wait_for(lambda: self.far and self.voice, PATIENCE), "the bot is not in the voice channel"
        self.voice.send({"op": 5, "d": {"user_id": ANN["id"], "ssrc": ANN_STREAM, "speaking": 1}, "seq": 3})
        encoder, sound = Encoder(), tone(height, seconds).tobytes()
        frames = [encoder.encode(sound[place:place + FRAME * 4], FRAME) for place in range(0, len(sound), FRAME * 4)]
        start = time.monotonic()
        for count, frame in enumerate(frames + [b"\xf8\xff\xfe"] * 5):
            time.sleep(max(0, start + count / 50 - time.monotonic()))
            self.streams += 1
            head = struct.pack(">BBHII", 0x90, 0x78, self.streams & 65535, self.streams * FRAME, ANN_STREAM) + b"\xbe\xde\0\1"
            nonce = struct.pack(">I", self.streams)
            self.udp.sendto(head + lock(b"\x10\xff\0\0" + frame, head, nonce + bytes(20), KEY) + nonce, self.far)

    def tones(self):
        """What the bot said, as the height and the length of each tone. A silence of half a second ends a tone."""
        parts, last = [], None
        for moment, sound in self.heard:
            sound = array.array("h", sound)[::2]
            if max(map(abs, sound)) < 3000:
                continue
            if last is None or moment - last > 0.5:
                parts.append(array.array("h"))
            parts[-1].extend(sound)
            last = moment
        return [list(height_and_seconds(part, RATE)) for part in parts]

    def hears(self, count):
        """Waits until the bot said this many things, and is silent."""
        with self.change:
            assert self.change.wait_for(lambda: len(self.tones()) >= count, PATIENCE), f"the bot said {self.tones()}"
        while True:
            with self.change:
                last = next(moment for moment, sound in reversed(self.heard) if max(array.array("h", sound)) > 3000)
            if time.monotonic() - last > 1:
                return self.tones()
            time.sleep(0.1)

    def close(self):
        super().close()
        self.udp.close()
        with contextlib.suppress(OSError):
            self.folder.cleanup()


if __name__ == "__main__":
    {"ears": ears, "mouth": mouth}[sys.argv[1]](*sys.argv[2:])
