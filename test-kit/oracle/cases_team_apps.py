"""Mattermost, Buzz and A2A: a person writes, permits a command, uses a command of Hermes, and goes on after a restart."""
from cases_chat_apps import case
from cases_small_apps import talk
from false_team_apps import A2A, Buzz, Mattermost


@case("mattermost", Mattermost)
def a_person_writes_in_mattermost(app, chat):
    return talk(app, chat)


@case("buzz", Buzz)
def a_person_writes_in_buzz(app, chat):
    return talk(app, chat)


@case("a2a", A2A)
def a_person_writes_over_a2a(app, chat):
    return talk(app, chat)
