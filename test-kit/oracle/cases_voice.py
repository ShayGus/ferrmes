"""Discord with a voice channel: the bot comes, hears a person, answers with its voice, and leaves."""
from cases_chat_apps import case, seen
from false_voice import VoiceDiscord
from world import text


class Classic(VoiceDiscord):
    REPLIES = {"I am a tone of 300 ": text("I hear you."), "I am a tone of 700 ": text("I hear you again, and more.")}


class Mixed(Classic):
    def __init__(self):
        super().__init__()
        self.more_settings |= {"discord": {"voice_fx": {"enabled": True, "ack_phrases": ["One moment"]}}}


def speak(app, chat):
    chat.uses("voice", mode="join")
    chat.wait("identify")
    chat.wait("protocol")
    chat.rest()
    chat.speaks(300, 1.5)
    chat.wait("I hear you")
    chat.hears(1)
    chat.rest()
    chat.speaks(700, 0.8)
    chat.wait("I hear you again")
    tones = chat.hears(2)
    chat.rest()
    chat.uses("voice", mode="status")
    chat.rest()
    chat.uses("voice", mode="leave")
    chat.wait("closed")
    chat.rest()
    return {**seen(app, chat, None), "tones": tones}


@case("discord", Classic)
def a_person_speaks_in_discord(app, chat):
    return speak(app, chat)


@case("discord", Mixed)
def a_person_speaks_in_discord_with_the_mixer(app, chat):
    return speak(app, chat)
