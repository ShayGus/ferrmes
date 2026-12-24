"""The apps of the phone, and mail: a person writes, permits a command, uses a command of Hermes, and goes on after a
restart."""
from cases_chat_apps import case
from cases_small_apps import talk
from false_phone_apps import Email, Signal, WhatsApp, WhatsAppCloud


@case("whatsapp", WhatsApp)
def a_person_writes_in_whatsapp(app, chat):
    return talk(app, chat)


@case("whatsapp_cloud", WhatsAppCloud)
def a_person_writes_in_whatsapp_cloud(app, chat):
    return talk(app, chat)


@case("signal", Signal)
def a_person_writes_in_signal(app, chat):
    return talk(app, chat)


@case("email", Email)
def a_person_writes_by_email(app, chat):
    return {**talk(app, chat), "flags": chat.flags()}
