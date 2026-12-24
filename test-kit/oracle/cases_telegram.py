"""What people send in Telegram besides a text in a private chat, and what the bot does when Telegram refuses a message."""
import base64
import re
import struct
import zlib

from cases_apps import ANN, case
from fake_llm import text, tools

BOB, EVE = 8, 9
TEAM = {"id": -1001, "type": "supergroup", "title": "Team"}
FORUM = {**TEAM, "id": -1002, "is_forum": True}
LONG = "\n\n".join(
    f"## Part {number}\n\nIt has **bold**, _italic_ and `code`, a [link](https://example.com/a_b?c=1) and 3 * 4 = 12.\n\n"
    f"- one\n- two with {'many words ' * 30}\n\n```python\nprint('{number}')  # {'x' * 200}\n```" for number in range(12))
TABLE = "| Name | Size |\n| --- | ---: |\n| a_b | 1 |\n| **c** | 22 |\n\nThat is *all* of $x \\leq y$."
WHO = {"TELEGRAM_ALLOWED_USERS": f"{ANN},{BOB}"}


def picture(color):
    """A small PNG file."""
    def part(name, content):
        return struct.pack(">I", len(content)) + name + content + struct.pack(">I", zlib.crc32(name + content))
    rows = zlib.compress((b"\0" + bytes(color) * 8) * 8)
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 2, 0, 0, 0)) + part(b"IDAT", rows) + part(b"IEND", b"")


def questions(apps):
    """What the model got from the person for each answer. A picture becomes its size, and a file has no new name in each run."""
    def view(content):
        if type(content) is list:
            return [{**part, "image_url": len(base64.b64decode(part["image_url"]["url"].partition(",")[2]))}
                    if "image_url" in part else part for part in content]
        return re.sub(r"\b(img|doc)_[0-9a-f]{12}", r"\1_<new>", content)
    return [view([m["content"] for m in body["messages"] if m["role"] == "user"][-1]) for body in apps.world.model.bodies]


@case({"Look here": text("I see a picture."), "Read it": text("I read the file."), "And this": text("I see two."),
       "latitude": text("I know the place."), "Carl": text("I know this person."), "Second part": text("I have both parts."),
       "A program": text("I got a program."), "A big one": text("I did not get it.")})
def a_person_sends_files_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    apps.start()
    red, blue = (ann.file(name, picture(color), width=8, height=8) for name, color in (("red", (255, 0, 0)), ("blue", (0, 0, 255))))
    ann.sends(caption="Look here", photo=[red])
    bot.wait("I see a picture")
    notes = ann.file("notes", b"The first line\nThe second line\n", file_name="notes.txt", mime_type="text/plain")
    ann.sends(caption="Read it", document=notes)
    bot.wait("I read the file")
    ann.sends(caption="And this", photo=[red], media_group_id="1")
    ann.sends(photo=[blue], media_group_id="1")
    bot.wait("I see two")
    ann.sends(location={"latitude": 52.5, "longitude": 13.4})
    bot.wait("I know the place")
    ann.sends(contact={"phone_number": "+100", "first_name": "Carl"})
    bot.wait("I know this person")
    ann.says("First part")
    ann.says("Second part")
    bot.wait("I have both parts")
    program = ann.file("tool", b"MZ", file_name="tool.exe", mime_type="application/x-msdownload")
    ann.sends(caption="A program", document=program)
    bot.wait("I got a program")
    ann.sends(caption="A big one", document={**notes, "file_size": 10**9})
    bot.wait("I did not get it")
    return {"sent": bot.sent, "questions": questions(apps)}


def mention(words):
    return {"text": words, "entities": [{"type": "mention", "offset": words.index("@test_bot"), "length": 9}]}


@case({"Hello group": text("Hi group."), "What now": text("I answer you."), "One more": text("In this topic.")}, env=WHO)
def people_write_in_a_group_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    bob, eve = bot.person(BOB, "Bob"), bot.person(EVE, "Eve")
    apps.platforms["telegram"]["extra"] |= {"require_mention": True, "observe_unmentioned_group_messages": True}
    apps.start()
    bob.sends(TEAM, text="Nobody asks the bot")
    eve.sends(TEAM, **mention("Hello group, @test_bot from Eve"))
    ann.sends(TEAM, **mention("@test_bot Hello group"))
    answer = bot.wait("Hi group")
    of_the_bot = {"message_id": answer["number"], "date": 1, "chat": TEAM, "text": answer["text"],
                  "from": {"id": 1, "is_bot": True, "first_name": "Bot", "username": "test_bot"}}
    bob.sends(TEAM, text="What now", reply_to_message=of_the_bot)
    bot.wait("I answer you")
    ann.sends(TEAM, text="/status@other_bot", entities=[{"type": "bot_command", "offset": 0, "length": 17}])
    ann.sends(TEAM, text="/status@test_bot", entities=[{"type": "bot_command", "offset": 0, "length": 16}])
    bot.wait("Gateway Status")
    topic = {"message_thread_id": 5, "is_topic_message": True}
    ann.sends(FORUM, **topic, **mention("@test_bot One more"))
    bot.wait("In this topic")
    chats = apps.rows("select source, user_id, chat_type, message_count from sessions")
    return {"sent": bot.sent, "questions": questions(apps), "chats": chats}


@case({"Write much": text(LONG), "Write a table": text(TABLE), "Write < and &": text("1 < 2 & 3 > 2, *a*b* and _c. #!"),
       "Send it": text("Here it is.")})
def long_answers_and_files_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    apps.start()
    for number, (question, end) in enumerate({"Write much": "Part 11", "Write a table": "22", "Write < and &": "1 <"}.items()):
        ann.says(question)
        bot.wait(end)
    folder = apps.world.home / "cache/images"
    folder.mkdir(parents=True, exist_ok=True)
    paths = [folder / name for name in ("a.png", "b.png", "c.png")]
    for path, color in zip(paths, ((1, 2, 3), (4, 5, 6), (7, 8, 9))):
        path.write_bytes(picture(color))
    answers = apps.world.model.answers
    answers["Send it"] = text(f"Here it is.\nMEDIA:{paths[0]}")
    ann.says("Send it")
    bot.wait("a.png")
    answers["Send more"] = text(f"Here are two.\nMEDIA:{paths[1]}\nMEDIA:{paths[2]}")
    ann.says("Send more")
    bot.wait("c.png")
    return {"sent": bot.sent}


@case({"One": text("The *first* answer."), "Two": text("The second answer."), "Three": text("The third answer."),
       "Four": text("The fourth answer."), "Five": text("The fifth answer.")})
def telegram_refuses_a_message(apps):
    bot, ann = apps.bot, apps.ann
    apps.start()
    bot.troubles += [
        ("first", 400, "Bad Request: can't parse entities: Can't find end of Italic entity at byte offset 4"),
        ("second", 429, "Too Many Requests: retry after 1", {"parameters": {"retry_after": 1}}),
        ("third", 400, "Bad Request: message to be replied not found"), ("fourth", 502, "Bad Gateway"),
        ("fifth", 403, "Forbidden: bot was blocked by the user")]
    for question, end in (("One", "first"), ("Two", "second"), ("Three", "third"), ("Four", "fourth")):
        ann.says(question)
        bot.wait(end, 2)
    ann.says("Five")
    bot.wait("fifth")
    return {"sent": bot.sent}


RISKY = [tools(("terminal", {"command": "rm -rf /tmp/hko-nothing && echo it-works-$((40+2))"})), text("I looked at it.")]


@case({"Delete it": RISKY, "Hello": text("Hi there.")}, env=WHO)
def people_press_buttons_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    eve = bot.person(EVE, "Eve")
    bot.also = ("answercallbackquery", "setmessagereaction", "deletemessage")
    apps.platforms["telegram"]["extra"] |= {"require_mention": True, "reactions": True}
    apps.start()
    ann.sends(TEAM, **mention("@test_bot Delete it"))
    asked = bot.wait("callback_data")
    eve.presses(asked, "Once", TEAM)
    bot.wait("answercallbackquery")
    ann.presses(asked, "Once", TEAM)
    bot.wait("I looked at it")
    ann.presses(asked, "Once", TEAM)
    bot.wait("answercallbackquery", 3)
    ann.says("Hello")
    answer = bot.wait("Hi there")
    ann.reacts(answer, "👍")
    ann.sends(kind="edited_message", text="Hello again", message_id=3, edit_date=2)
    bot.wait("Hi there", 2)
    ann.says("/reset")
    ann.presses(bot.wait("callback_data", 2), "Cancel")
    bot.wait("editmessagetext", 2)
    return {"sent": bot.sent}
