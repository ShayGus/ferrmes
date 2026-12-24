"""Slack and Discord with a channel: a person calls the bot, goes on in a thread, sends files, and gets files and long texts."""
import json
import re

from cases_chat_apps import case, seen
from false_servers import DiscordServer, SlackChannel
from fake_llm import tools
from world import text

STORY = "\n\n".join([
    "# The story", "It has **two** parts, and a [link](https://example.com/a?b=1&c=2).",
    "```python\n" + "\n".join(f"print('line {number}')" for number in range(120)) + "\n```",
    "| Name | Number |\n| --- | --- |\n| one | 1 |\n| two | 2 |",
    " ".join(f"Word{number} and _that_ was `not` all <yet> & more." for number in range(120)),
    "- one\n- two\n  - three\n\n> The end"])
REPLIES = {
    "What did you say": text("The end."),  # first, because Hermes sends the older questions with it
    "What is in the files": text("I read them."),
    "Send me a file": [tools(("terminal", {"command": "sleep 1 && printf 'a,b\\n1,2\\n' > ~/table.csv && echo ~/table.csv"})),
                       text("Here it is.\nMEDIA:~/table.csv")],
    "Tell me a story": text(STORY),
}
DiscordServer.REPLIES = SlackChannel.REPLIES = REPLIES


def together(app, chat):
    chat.writes("Is anybody here?")
    chat.rest()
    chat.calls("Hello bot")
    chat.wait("Hi there")
    chat.rest()
    chat.writes("What is in the files?", files=("dot.png", "notes.txt"))
    chat.wait("I read them")
    chat.rest()
    chat.writes("Send me a file")
    chat.wait("table.csv")
    chat.rest()
    chat.writes("Tell me a story")
    chat.wait("> The end")
    chat.rest()
    chat.answers("What did you say?")
    chat.wait("The end.")
    chat.rest()
    result = json.dumps(seen(app, chat, None))
    return json.loads(re.sub(r"(doc|img)_[0-9a-f]{12}", r"\1_<hex>", result))


@case("discord", DiscordServer)
def people_talk_in_a_discord_server(app, chat):
    return together(app, chat)


@case("slack", SlackChannel)
def people_talk_in_a_slack_channel(app, chat):
    return together(app, chat)
