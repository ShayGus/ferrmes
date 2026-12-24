"""Microsoft Teams: the SDK that the plugin of Hermes uses."""
import json
import time

import false_internet as false
from libraries import case

NOW = int(time.time())
false.folder()
IMPORTS = """
from microsoft_teams.api import Attachment, MessageActivityInput
from microsoft_teams.api.activities.typing import TypingActivityInput
from microsoft_teams.api.models.adaptive_card import AdaptiveCardActionCardResponse, AdaptiveCardActionMessageResponse
from microsoft_teams.api.models.invoke_response import InvokeResponse
from microsoft_teams.apps import App
from microsoft_teams.apps.activity_send import send_or_update_activity
from microsoft_teams.apps.http.adapter import HttpRequest
from microsoft_teams.cards import AdaptiveCard, ExecuteAction, TextBlock
from microsoft_teams.common.http.client import ClientOptions
from script import Answers, Routes
"""
CARD = ("AdaptiveCard().with_version('1.4').with_body([TextBlock(text='⚠️ Run?', wrap=True, weight='Bolder'), TextBlock(text='why', wrap=True, isSubtle=True)])"
        ".with_actions([ExecuteAction(title='Yes', verb='hermes_approve', data={'session_key': 'k', 'n': 1, 'no': None}, style='positive'), ExecuteAction(title='No', verb='x', data={})])")
ERRORS = {"E400": 400, "E403": 403, "E404": 404, "E429": 429, "E500": 500, "E302": 302}


class Microsoft(false.Teams):
    """It remembers each request, and refuses the names in `ERRORS`."""

    def __init__(self):
        super().__init__()
        self.asked = []

    def answer(self, method, path, given):
        host, _, rest = path.partition("/")
        if rest == "gone/oauth2/v2.0/token":  # only Rust asks here
            return 400, {"error": "invalid_request", "error_description": "AADSTS90002: Tenant 'gone' not found.", "error_codes": [90002]}
        if rest.startswith("gone/"):
            return 400, {"error": "invalid_tenant"}
        heads = {name: self.headers[name] for name in ("content-type", "user-agent") if name in self.headers and host == "smba.trafficmanager.net"}
        if "discovery/instance" in rest:  # Python asks which other names the login has
            return 200, {"tenant_discovery_endpoint": f"https://{host}/{self.TENANT}/v2.0/.well-known/openid-configuration", "metadata": []}
        # `msal` asks first where a tenant gives keys, and adds a field. `azure_identity` of Microsoft knows the place.
        if not (host.startswith("login.microsoftonline.") and rest.endswith("openid-configuration")):
            if rest.endswith("/oauth2/v2.0/token"):
                rest, given = "TENANT/oauth2/v2.0/token", {name: value for name, value in given.items() if name != "client_info"}
            self.asked.append([method, host, rest, given, heads])
        if host == "smba.trafficmanager.net":
            for name, status in ERRORS.items():
                if name in rest:
                    return status, {"error": {"code": name, "message": "No"}}
            if "EMPTY" in rest:
                return 200, None
            if "NUMBER" in rest:
                return 200, {"id": 7}
        return super().answer(method, path, given)


def app(name="app", secret="secret", tenant=false.Teams.TENANT):
    return (f"{name} = App(client_id={false.Teams.BOT!r}, client_secret={secret!r}, tenant_id={tenant!r}, http_server_adapter=Routes(), "
            f"client=ClientOptions(headers={{'User-Agent': 'Hermes'}}))\n")


READY = "ready = await app.initialize()\n"


@case("teams", Microsoft)
def messages(chat):
    calls = [f"send({chat.CHAT!r}, 'Hé \"x\"')", f"reply({chat.CHAT!r}, '1700', 'below')", f"send({chat.CHAT!r}, TypingActivityInput())",
             f"reply('19:a/b?c=1', '1 2', 'x')", "reply('..', '1', 'x')", "reply(' ', '1', 'x')", "reply('a', ' ', 'x')", "send('EMPTY', 'x')",
             *(f"send('{name}', 'x')" for name in ERRORS), "reply('E400', '1', 'x')"]
    lines = "".join(f"r{place} = await app.{call}\nr{place}.id\n" for place, call in enumerate(calls))
    return IMPORTS + app() + "app.id\nearly = await app.send('a', 'b')\n" + READY + lines


@case("teams", Microsoft)
def cards_and_files(chat):
    lines = [f"card = {CARD}", f"one = await app.send({chat.CHAT!r}, card)", "one.id",
             "message = MessageActivityInput().add_attachments(Attachment(content_type='image/png', content_url='data:image/png;base64,AAAA', name='a.png')).add_text('see ').add_text('this')",
             f"two = await app.send({chat.CHAT!r}, message)", "two.id", f"three = await app.send({chat.CHAT!r}, MessageActivityInput(text='t', textFormat='plain').add_card(card))"]
    return IMPORTS + app() + READY + "\n".join(lines)


@case("teams", Microsoft)
def logins(chat):
    code = IMPORTS
    for place, more in enumerate([{"secret": "wrong"}, {"tenant": "gone"}, {"tenant": None}]):
        code += app(f"app{place}", **more) + f"app{place}.id\nready = await app{place}.initialize()\n" + f"r = await app{place}.send('a', 'x')\n" * 2
    return code


def request(chat, body, token=None):
    heads = {"Authorization": f"Bearer {token or chat.token()}"}
    return f"await app.server.handle_request(HttpRequest(body={body!r}, headers={heads!r}))\n"


FIELDS = ["type", "id", "text", "service_url", "channel_id", "locale", "reply_to_id", "from_.id", "from_.name", "from_.aad_object_id", "recipient.id",
          "conversation.id", "conversation.name", "conversation.tenant_id", "conversation.conversation_type", "conversation.is_group"]


@case("teams", Microsoft)
def a_person_writes(chat):
    mention = {"type": "mention", "mentioned": {"id": f"28:{chat.BOT}", "name": "Bot"}, "text": "<at>Bot</at>"}
    file = {"contentType": "application/vnd.microsoft.teams.file.download.info", "name": "a.pdf", "contentUrl": "https://x/a.pdf",
            "content": {"downloadUrl": "https://x/d", "uniqueId": "u", "fileType": "pdf"}}
    body = chat.activity(text="<at>Bot</at> hi", locale="en-US", replyToId="1", entities=[mention, {"type": "clientInfo", "locale": "en-US", "platform": "Web"}, {"type": "new", "x": 1}],
                         attachments=[file, {"contentType": "text/html", "content": "<p>hi</p>"}])
    code = IMPORTS + app() + "seen = Answers('')\nadded = app.on_message(seen)\n" + READY + request(chat, body) + "got = seen.calls()\nevent = got[0][0]\n"
    code += "".join(f"event.activity.{name}\n" for name in FIELDS)
    code += "event.activity.entities[0].type\nevent.activity.entities[0].mentioned.id\nevent.activity.entities[1].type\nevent.activity.entities[2].type\n"
    code += "".join(f"event.activity.attachments[{place}].{name}\n" for place in (0, 1) for name in ("name", "content_type", "content_url", "content"))
    code += "ref = event.conversation_ref\nref.service_url\nref.bot.id\nref.user.id\nref.activity_id\nref.channel_id\n"
    return code + f"answer = await send_or_update_activity(app.api, MessageActivityInput(text='back').add_card({CARD}), ref)\nanswer.id\n"


@case("teams", Microsoft)
def a_person_clicks(chat):
    code, event = clicks(chat, f"InvokeResponse(status=200, body=AdaptiveCardActionCardResponse(value={CARD}))",
                         "InvokeResponse(status=200, body=AdaptiveCardActionMessageResponse(value='Gone'))", "InvokeResponse(status=404)"), "event.activity."
    return code + "event = seen0.calls()[0][0]\n" + "".join(f"{event}{name}\n" for name in ("name", "value.action.data", "value.action.verb", "from_.aad_object_id"))


@case("teams", Microsoft)
def other_answers_to_a_click(chat):
    return clicks(chat, "{'status': 201, 'body': {'a': 1}}", "")


def clicks(chat, *answers):
    click = {"type": "invoke", "name": "adaptiveCard/action", "value": {"action": {"type": "Action.Execute", "title": "Yes", "verb": "hermes_approve", "data": {"session_key": "k", "hermes_action": "approve_once"}}, "trigger": "manual"}}
    code = IMPORTS
    for place, answer in enumerate(answers):
        name = f"app{place}"
        code += app(name) + f"seen{place} = Answers({answer})\nadded = {name}.on_card_action(seen{place})\nready = await {name}.initialize()\n" + request(chat, chat.activity(**click)).replace("app.", f"{name}.")
    return code


@case("teams", Microsoft)
def other_events(chat):
    more = [{"type": "conversationUpdate", "membersAdded": [{"id": "x"}], "channelData": {"eventType": "teamMemberAdded"}}, {"type": "typing"}, {"type": "messageReaction", "reactionsAdded": [{"type": "like"}]}, {"type": "installationUpdate", "action": "add"},
            {"type": "unknown"}, {"type": None}, {"from": None}, {"from": {"name": "x"}}, {"conversation": {"id": 5}}, {"recipient": None}, {"id": None}, {"text": None}, {"text": 5},
            {"attachments": {}}, {"attachments": None}, {"entities": [{"type": "mention"}]}, {"type": "invoke"}, {"type": "invoke", "name": "adaptiveCard/action"}, {"type": "invoke", "name": "adaptiveCard/action", "value": {"action": {"type": "x"}}}]
    code = IMPORTS + app() + "seen = Answers('')\nadded = app.on_message(seen)\n" + READY
    for body in more:
        code += request(chat, {name: value for name, value in chat.activity(**{"text": "hi", **body}).items() if value is not None or name in ("text", "attachments")})
    code += request(chat, []) + f"await app.server.handle_request(HttpRequest(body={{}}, headers={{}}))\n"
    return code + "got = seen.calls()\n" + "".join(f"got[{place}][0].activity.text\n" for place in range(2))


@case("teams", Microsoft)
def who_sends(chat):
    agents = {"iss": f"https://sts.windows.net/{chat.TENANT}/", "tid": chat.TENANT, "azp": "5a807f24-c9de-44ee-a3a7-329e88a00ffc", "serviceurl": None}
    changes = [{}, {"aud": f"api://{chat.BOT}"}, {"aud": f"api://botid-{chat.BOT}"}, {"aud": [chat.BOT, "x"]}, {"aud": "other"}, {"aud": None}, {"iss": "https://evil"}, {"iss": None},
               {"exp": NOW - 200}, {"exp": NOW - 400}, {"iat": NOW + 200}, {"iat": NOW + 500}, {"nbf": NOW + 500}, {"serviceurl": None}, {"serviceurl": "https://evil"},
               {"serviceurl": chat.SERVICE.rstrip("/")}, agents, {**agents, "iss": f"https://login.microsoftonline.com/{chat.TENANT}/v2.0"}, {**agents, "azp": "other"},
               {**agents, "azp": None}, {**agents, "azp": None, "appid": agents["azp"].upper()}, {**agents, "tid": "../x"}, {**agents, "tid": None}, {**agents, "tid": "bbbbbbbb-bbbb-cccc-dddd-eeeeeeeeeeee"}]
    good = chat.token()
    claims = false.claims_of(good)
    tokens = [*(chat.token(**change) for change in changes), good[:-6] + "AAAAAA", "x.y.z", "x", false.signed(claims, "other"), false.signed(claims, alg="none"), false.signed(claims, alg="HS256"), ""]
    code = IMPORTS + app() + "seen = Answers('')\nadded = app.on_message(seen)\n" + READY
    return code + "".join(request(chat, chat.activity(text=str(place)), token or " ") for place, token in enumerate(tokens))
