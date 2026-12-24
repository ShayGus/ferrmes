"""False chat apps with a room for more than one person: threads, files, and the reactions of the bot."""
import base64
import json
import time

from false_discord import ANN, BOT, CHAT
from false_slack import Slack
from false_voice import SERVER, VoiceDiscord

PICTURE = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
FILES = {"dot.png": ("image/png", PICTURE), "notes.txt": ("text/plain", "Milk\nBread – 2\n".encode())}


def file_of(path):
    """The answer for the address of a file."""
    kind, content = FILES[path.rpartition("/")[2]]
    return kind, content


class DiscordServer(VoiceDiscord):
    """Ann writes in a channel and in its threads. Nobody speaks."""

    def __init__(self):
        super().__init__()
        self.more_settings, self.threads, self.place = {}, {}, CHAT
        self.more_hosts("cdn.discordapp.com")

    def happens(self, kind, what):
        if kind == "READY":
            self.names |= {ANN["id"]: "ann", BOT["id"]: "bot", CHAT: "channel"}
        super().happens(kind, what)

    def answer(self, method, path, given):
        match [method, *path.split("/")]:
            case ["GET", "attachments", *_]:
                return 200, file_of(path)
            case ["GET", "channels", number] if number in self.threads:
                return 200, self.threads[number]
            case ["GET", "channels", number]:
                return 200, {"id": number, "type": 0, "guild_id": SERVER, "name": "talk", "position": 0, "topic": None,
                             "permission_overwrites": [], "nsfw": False, "parent_id": None, "flags": 0, "last_message_id": None}
            case ["GET", "channels", place, "messages"]:
                self.note("history", place=place, **{name: given[name] for name in sorted(given)})
                found = [message for message in reversed(self.messages.values()) if message["channel_id"] == place]
                if "before" in given:
                    found = [message for message in found if int(message["id"]) < int(given["before"])]
                return 200, found[:int(given.get("limit", 50))]
            case ["POST", "channels", place, "messages", number, "threads"]:
                self.note("thread", place=place, message=number, **given)
                self.threads[number] = thread = {
                    "id": number, "type": 11, "guild_id": SERVER, "parent_id": place, "owner_id": BOT["id"], "name": given["name"],
                    "last_message_id": None, "message_count": 0, "member_count": 1, "rate_limit_per_user": 0, "flags": 0,
                    "thread_metadata": {"archived": False, "auto_archive_duration": 1440, "locked": False,
                                        "archive_timestamp": "2026-01-01T00:00:00+00:00"}}
                super().happens("THREAD_CREATE", {**thread, "newly_created": True})
                return 201, thread
            case ["PATCH", "channels", _, "messages", number] if self.messages[number] == {**self.messages[number], **self.kept(given)}:
                return 200, self.messages[number]  # nobody sees it, and it depends on the time if it comes
            case ["POST", "channels", place, "messages"]:
                if "payload_json" in given:
                    given = {**json.loads(given.pop("payload_json")), **given}
                files = [{"id": self.id(), "filename": name, "size": 8, "url": "https://cdn.discordapp.com/a", "proxy_url": ""}
                         for key, name in given.items() if key.startswith("files[")]
                number = self.id()
                found = self.messages[number] = {
                    **self.message(BOT, number, **self.kept(given), attachments=files), "channel_id": place}
                self.note("send", place=place, **given)
                return 200, found
        return super().answer(method, path, given)

    def writes(self, text, files=(), **more):
        with self.change:
            number = self.id()
            attachments = [{
                "id": self.id(), "filename": name, "size": len(FILES[name][1]), "content_type": FILES[name][0],
                "url": f"https://cdn.discordapp.com/attachments/1/2/{name}",
                "proxy_url": f"https://cdn.discordapp.com/attachments/1/2/{name}"} for name in files]
            message = {**self.message(ANN, number, content=text, attachments=attachments, **more), "channel_id": self.place}
            self.messages[number] = message
        self.happens("MESSAGE_CREATE", message)

    def calls(self, text):
        """Ann calls the bot in the channel. After this, she goes on in the thread that the bot makes for it."""
        self.writes(f"<@{BOT['id']}> {text}", mentions=[BOT])
        with self.change:
            assert self.change.wait_for(lambda: self.threads, 60), f"the bot made no thread: {self.sent}"
        self.place = next(reversed(self.threads))

    def answers(self, text):
        """Ann answers the last message of the bot."""
        last = next(message for message in reversed(self.messages.values()) if message["author"] is BOT)
        self.writes(text, type=19, referenced_message=last, message_reference={
            "type": 0, "message_id": last["id"], "channel_id": last["channel_id"], "guild_id": SERVER})


class SlackChannel(Slack):
    """Ann writes in a channel and in a thread of it."""

    def __init__(self):
        super().__init__()
        self.files, self.place, self.said = {}, None, []
        self.more_hosts("files.slack.com")

    def answer(self, method, path, given):
        name = path.rpartition("/")[2]
        if path.startswith("files-pri/"):
            return 200, file_of(path)
        if path.startswith("upload/"):
            self.note("upload", file=name, size=self.headers["content-length"] and "some")
            return 200, {"ok": True}
        if name == "files.getUploadURLExternal":
            number = f"F{len(self.files) + 10}"
            self.files[number] = given
            self.note(name, filename=given["filename"], length=given["length"])
            return 200, {"ok": True, "file_id": number, "upload_url": f"http://127.0.0.1:{self.port}/upload/{number}"}
        if name == "files.completeUploadExternal":
            files = json.loads(given["files"]) if type(given["files"]) is str else given["files"]
            self.note(name, **{key: value for key, value in given.items() if key not in ("token", "files")}, files=files)
            return 200, {"ok": True, "files": files}
        if name == "conversations.info":
            return 200, {"ok": True, "channel": {"id": given["channel"], "name": "talk", "is_channel": True, "is_im": False}}
        if name in ("conversations.replies", "conversations.history"):
            self.note(name, **{key: value for key, value in given.items() if key != "token"})
            thread = given.get("ts")
            found = [one for one in self.said if not thread or thread in (one["ts"], one.get("thread_ts"))]
            return 200, {"ok": True, "messages": found if thread else found[::-1], "has_more": False}
        status, result = super().answer(method, path, given)
        if name == "chat.postMessage":
            self.said.append({"type": "message", "user": "UBOT", "bot_id": "B1", "text": given.get("text", ""), "ts": result["ts"],
                              **({"thread_ts": given["thread_ts"]} if "thread_ts" in given else {})})
        return status, result

    def writes(self, text, files=(), kinds=("message",)):
        with self.change:
            now = self.time()
            event = {"channel": "C1", "channel_type": "channel", "user": "U7", "team": "T1", "text": text, "ts": now, "event_ts": now}
            if self.place:
                event |= {"thread_ts": self.place, "parent_user_id": "U7"}
            if files:
                event |= {"subtype": "file_share", "files": [
                    {"id": f"F{place}", "name": name, "title": name, "mimetype": FILES[name][0], "filetype": name.rpartition(".")[2],
                     "size": len(FILES[name][1]), "mode": "hosted", "url_private": f"https://files.slack.com/files-pri/T1-F{place}/{name}",
                     "url_private_download": f"https://files.slack.com/files-pri/T1-F{place}/download/{name}"}
                    for place, name in enumerate(files, 1)]}
            self.said.append({"type": "message", **event})
        for kind in kinds:  # Slack sends a message that calls the bot two times
            self.envelope("events_api", {
                "type": "event_callback", "event_id": f"Ev{now}{kind}", "event_time": int(time.time()),
                "authorizations": [{"team_id": "T1", "user_id": "UBOT", "is_bot": True}], "event": {"type": kind, **event}})
        return now

    def calls(self, text):
        self.place = self.writes(f"<@UBOT> {text}", kinds=("app_mention", "message"))

    def answers(self, text):
        self.writes(text)
