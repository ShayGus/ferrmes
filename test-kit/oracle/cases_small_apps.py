"""The smaller chat apps: a person writes, permits a command, uses a command of Hermes, and goes on after a restart."""
from cases_chat_apps import case, seen
from false_internet import GoogleChat, Teams
from false_small_apps import BlueBubbles, Irc, Line, Matrix, Ntfy, Photon, Raft, SimpleX, Sms


def talk(app, chat):
    chat.says("Hello bot")
    chat.wait("Hi there")
    chat.rest()
    chat.says("Delete it")
    chat.wait("rm -rf")
    chat.rest()
    chat.permits()
    chat.wait("It is gone")
    chat.rest()
    chat.says("/status")
    chat.wait("Gateway Status")
    chat.rest()
    code = app.restart()
    chat.says("Again")
    chat.wait("I remember")
    chat.rest()
    return seen(app, chat, code)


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


@case("google_chat", GoogleChat)
def a_person_writes_in_google_chat(app, chat):
    return talk(app, chat)


@case("teams", Teams)
def a_person_writes_in_teams(app, chat):
    return talk(app, chat)


@case("photon", Photon)
def a_person_writes_in_photon(app, chat):
    return talk(app, chat)


@case("raft", Raft)
def raft_wakes_the_bot(app, chat):
    chat.bridge()
    chat.wakes()
    chat.looks("Stop")
    code = app.restart()
    chat.bridge()
    chat.wakes()
    chat.looks("Stop")
    return seen(app, chat, code)
