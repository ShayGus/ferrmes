"""The smaller chat apps: a person writes, permits a command, uses a command of Hermes, and goes on after a restart."""
from cases_chat_apps import case
from false_small_apps import BlueBubbles, Irc, Line, Matrix, Ntfy, SimpleX, Sms


def talk(app, chat):
    chat.says("Hello bot")
    chat.wait("Hi there")
    chat.says("Delete it")
    chat.wait("rm -rf")
    chat.permits()
    chat.wait("It is gone")
    chat.rest()  # a command in the middle of a turn has no signs of a turn (Matrix)
    chat.says("/status")
    chat.wait("Gateway Status")
    chat.rest()
    code = app.restart()
    chat.says("Again")
    chat.wait("I remember")
    chat.rest()
    questions = [[m["content"] for m in body["messages"] if m["role"] == "user"] for body in app.world.model.bodies]
    return {"messages": chat.sent, "exit code": code, "questions": questions}


@case("irc", Irc)
def a_person_writes_in_irc(app, chat):
    return talk(app, chat)


@case("ntfy", Ntfy)
def a_person_writes_in_ntfy(app, chat):
    return talk(app, chat)


@case("line", Line)
def a_person_writes_in_line(app, chat):
    return talk(app, chat)


@case("sms", Sms)
def a_person_writes_by_sms(app, chat):
    return talk(app, chat)


@case("bluebubbles", BlueBubbles)
def a_person_writes_in_imessage(app, chat):
    return talk(app, chat)


@case("simplex", SimpleX)
def a_person_writes_in_simplex(app, chat):
    return talk(app, chat)


@case("matrix", Matrix)
def a_person_writes_in_matrix(app, chat):
    return talk(app, chat)
