"""Google Chat: the libraries of Google that the plugin of Hermes uses."""
import json
import re
import time
import urllib.parse

import false_internet as false
from libraries import case

NOW = int(time.time())
false.folder()  # before the threads, so that all scripts have the same keys
IMPORTS = """
import httplib2
import google.auth as google_auth
import google.auth.transport.requests as gar
import google.oauth2.id_token as id_token
import google.oauth2.service_account as service_account
from google.oauth2.credentials import Credentials
from google_auth_httplib2 import AuthorizedHttp
from google_auth_oauthlib.flow import Flow
from googleapiclient.discovery import build
from googleapiclient.http import MediaFileUpload, MediaIoBaseDownload
import google.cloud.pubsub_v1 as pubsub_v1
from io import BytesIO
from script import Listener
"""
SCOPES = ["https://www.googleapis.com/auth/chat.bot", "https://www.googleapis.com/auth/pubsub"]
PERSON = {"token": "tok", "refresh_token": "ref", "client_id": "cid", "client_secret": "sec", "scopes": ["s1", "s2"],
          "expiry": "2099-01-01T00:00:00.123456Z"}
SECRET = {"installed": {"client_id": "cid", "client_secret": "sec", "auth_uri": "https://accounts.google.com/o/oauth2/auth",
                        "token_uri": "https://oauth2.googleapis.com/token"}}


def error(code, text, **more):
    return code, {"error": {"code": code, "message": text, **more}}


ERRORS = {
    "E400": error(400, " Bad thing ", status="INVALID_ARGUMENT", details=[{"@type": "x", "field": 1, "is": None}]),
    "E403": error(403, "No"), "E404": error(404, "Not found", errors=[{"reason": "notFound"}]), "E500": (500, "plain text"),
    "E502": (502, None), "E409": (409, [{"error": {"message": "list error", "details": "why"}}]), "E405": (405, {"no": "error"}),
    "E401": error(401, "Old key"), "N204": (204, None),
}


class Google(false.GoogleChat):
    """A Google that remembers each request, and refuses the names in `ERRORS`."""

    def __init__(self):
        super().__init__()
        self.asked, self.counts = [], {}
        self.env["NO_GCE_CHECK"] = "true"

    def count(self, key):
        self.counts[key] = self.counts.get(key, 0) + 1
        return self.counts[key]

    def answer(self, method, path, given):
        host, _, path = path.partition("/")
        path = urllib.parse.unquote(path)
        seen = {**given}
        if "assertion" in given:
            head, claims = false.head_of(given["assertion"]), false.claims_of(given["assertion"])
            seen["assertion"] = [head, {**claims, "exp": claims["exp"] - claims["iat"], "iat": abs(claims["iat"] - time.time()) < 5}]
        if "code_verifier" in given:
            seen["code_verifier"] = len(given["code_verifier"])
        heads = {name: self.headers[name] for name in ("authorization", "content-type", "range") if name in self.headers}
        if host == "www.googleapis.com":  # the public keys, which Python reads in another form
            return 200, {"key-1": (false.folder() / "person.pem").read_text()} if "v1" in path else {"keys": [false.public_key()]}
        self.asked.append([method, host, path, seen, {name: text.partition("; boundary")[0] for name, text in heads.items()}])
        if host == "oauth2.googleapis.com":
            return self.login(given)
        for name, answer in ERRORS.items():
            if name in path:
                return answer
        if "OLD" in path and self.headers["authorization"] == "Bearer token-1":
            return ERRORS["E401"]
        if given.get("alt") == "media":
            return 200, "x" * 2000
        return 200, {"name": path, "ok": True}

    def login(self, given):
        good = {"access_token": "token-of-bot", "expires_in": 3599, "token_type": "Bearer"}
        if given["grant_type"] == "refresh_token":
            match given.get("refresh_token"):
                case "revoked": return 400, {"error": "invalid_grant", "error_description": "Token has been expired or revoked."}
                case "text": return 403, "forbidden text"
                case "busy" if self.count("busy") < 3: return 503, {"error": "server_error"}
                case "empty": return 200, {"expires_in": 5}
            return 200, {**good, "access_token": "token-of-ann", "scope": "a b"}
        if given["grant_type"] == "authorization_code":
            match given["code"]:
                case "bad": return 400, {"error": "invalid_grant", "error_description": "Bad Request"}
                case "none": return 200, {"token_type": "Bearer"}
                case "scoped": return 200, {**good, "refresh_token": "ref-ann", "scope": "scope-a other"}
            return 200, {**good, "refresh_token": "ref-ann"}
        match false.claims_of(given["assertion"])["iss"]:
            case "bad@x": return 400, {"error": "invalid_grant", "error_description": "Invalid grant: account not found"}
            case "old@x": return 200, {**good, "access_token": f"token-{self.count('bot')}"}
        return 200, good

    def program(self, **changes):
        """The file of the bot's login, with changes."""
        file = {**json.loads(self.account.read_text()), **changes}
        return {name: value for name, value in file.items() if value is not None}

    def file(self, name, content):
        place = false.folder() / f"{name}-{self.port}"
        place.write_text(content if type(content) is str else json.dumps(content))
        return str(place)


def bot(chat, name="creds", **changes):
    return f"{name} = service_account.Credentials.from_service_account_info({chat.program(**changes)!r}, scopes={SCOPES!r})\n"


def service(login="creds"):
    return f"chat = build('chat', 'v1', credentials={login}, cache_discovery=False)\nhttp = AuthorizedHttp({login}, http=httplib2.Http(timeout=30))\n"


@case("google_chat", Google)
def messages(chat):
    message = "'spaces/A/messages/m.1'"
    calls = [
        "messages().create(parent='spaces/A', body={'text': 'Hé \"x\"', 'thread': {'name': 'spaces/A/threads/t'}}, messageReplyOption='REPLY_MESSAGE_FALLBACK_TO_NEW_THREAD')",
        f"messages().patch(name={message}, updateMask='text', body={{'text': 'new'}})", f"messages().delete(name={message})",
        "get(name='spaces/A')", "members().list(parent='spaces/A', pageSize=50)", "get(name='spaces/A B%ü')",
        "messages().delete(name='spaces/A/messages/a:b+c')", *(f"get(name='spaces/{name}')" for name in ERRORS)]
    return IMPORTS + bot(chat) + service() + "".join(f"chat.spaces().{call}.execute(http=http)\n" for call in calls)


@case("google_chat", Google)
def names_that_lead_to_another_place(chat):
    calls = ["get(name='spaces/A/../B')", "get(name='')", "messages().patch(name='spaces/A', updateMask='text', body={})", "messages().create(parent='x', body={})"]
    return IMPORTS + bot(chat) + service() + "".join(f"r{place} = chat.spaces().{call}\nr{place}.execute(http=http)\n" for place, call in enumerate(calls))


@case("google_chat", Google)
def files(chat):
    lines = []
    for place, name in enumerate(["abc/d==", "E404"]):
        lines += [f"to{place} = BytesIO()", f"load{place} = MediaIoBaseDownload(to{place}, chat.media().download_media(resourceName={name!r}))",
                  f"load{place}.next_chunk()[1]", f"to{place}.getvalue()"]
    for place, path in enumerate(["file?a=b", "E403", "E500/x"]):
        lines += [f"got{place} = gar.AuthorizedSession(creds).get('https://chat.googleapis.com/{path}', timeout=30)",
                  f"got{place}.status_code", f"got{place}.raise_for_status()", f"got{place}.content"]
    sent = chat.file("sent", "content of fïle")
    for parent in ("spaces/A", "spaces/E403"):
        lines.append(f"chat.media().upload(parent={parent!r}, body={{'filename': 'näme \"1\".txt'}}, media_body=MediaFileUpload({sent!r}, mimetype='text/plain', resumable=False)).execute()")
    return IMPORTS + bot(chat) + service() + "\n".join(lines)


@case("google_chat", Google)
def an_old_key(chat):
    return IMPORTS + bot(chat, client_email="old@x") + service() + "chat.spaces().get(name='spaces/OLD').execute(http=http)\n" * 2


@case("google_chat", Google)
def logins_of_the_bot(chat):
    return IMPORTS + "".join(bot(chat, f"bot{place}", **changes) for place, changes in enumerate(
        [{"client_email": None}, {"token_uri": None}, {"private_key": None}, {"private_key_id": None}])) + "".join([
            bot(chat, "bad", client_email="bad@x"), service("bad"), "chat.spaces().get(name='spaces/A').execute(http=http)\n",
            service("bot3"), "bot3.valid\nbot3.token\nchat.spaces().get(name='spaces/A').execute(http=http)\nbot3.valid\nbot3.token\n",
            "google_auth.default(scopes=['a'])\n"])


def ages(result):
    """The end of a new key is another one in each run."""
    text = json.dumps(result)
    near = "|".join(time.strftime("%Y-%m-%d", time.gmtime(NOW + day * 86400)) for day in (0, 1))
    return json.loads(re.sub(rf"({near})T[0-9:.]+Z", "<soon>", text))


@case("google_chat", Google, clean=ages)
def logins_of_a_person(chat):
    people = [PERSON, {**PERSON, "expiry": None}, {**PERSON, "expiry": "2020-01-01T00:00:00Z", "scopes": "s1 s2", "account": "ann", "extra": 1},
              {"token": "x", "refresh_token": "r", "client_id": "c"}, *({**PERSON, "refresh_token": name} for name in ("revoked", "text", "empty", "busy", "")),
              {name: value for name, value in PERSON.items() if name not in ("scopes", "token")}]
    code = IMPORTS
    for place, person in enumerate(people):
        ann = f"ann{place}"
        code += f"{ann} = Credentials.from_authorized_user_file({chat.file(ann, person)!r})\n{ann}.valid\n{ann}.expired\n{ann}.refresh_token\n"
        code += f"{ann}.refresh(gar.Request())\n{ann}.valid\n{ann}.to_json()\n"
    return code + service("ann0") + "chat.spaces().get(name='spaces/A').execute()\n"


def texts_of_chance(result):
    for step in result["steps"]:
        if "authorization_url" in step[0]:
            url, state = step[1]["tuple"]
            step[1] = [re.sub(r"(state|code_challenge)=[^&]+", r"\1=?", url), len(state)]
        elif "code_verifier" in step[0] and type(step[1]) is str:
            step[1] = len(step[1])
    return ages(result)


@case("google_chat", Google, clean=texts_of_chance)
def consent_of_a_person(chat):
    code = IMPORTS
    for place, file in enumerate([{}, {"web": {"client_id": "x"}}]):
        code += f"wrong{place} = Flow.from_client_secrets_file({chat.file(f'wrong{place}', file)!r}, scopes=['a'], redirect_uri='http://localhost:1', autogenerate_code_verifier=True)\n"
    start = f"Flow.from_client_secrets_file({chat.file('secret', SECRET)!r}, scopes=['scope-a', 'scope-b'], redirect_uri='http://localhost:1'"
    for place, answer in enumerate(["good/1", "bad", "none"]):
        flow = f"flow{place}"
        code += f"{flow} = {start}, autogenerate_code_verifier=True)\n{flow}.authorization_url(access_type='offline', prompt='consent')\n"
        code += f"{flow}.code_verifier\nkey = {flow}.fetch_token(code={answer!r})\n"
    return code + f"flow0.credentials.to_json()\nlast = {start}, state='st', code_verifier='ver')\nkey = last.fetch_token(code='good')\nlast.credentials.token\n"


def without_texts(result):
    """The gateway writes the reason only into its log, and both sides have their own words for it."""
    for step in result["steps"]:
        if "error" in step[1]:
            step[1] = "refused"
    return result


@case("google_chat", Google, clean=without_texts)
def who_calls(chat):
    claims = {"iss": "https://accounts.google.com", "aud": "me", "iat": NOW - 10, "exp": NOW + 600, "email": "x@y", "email_verified": True}
    good = false.signed(claims)
    changes = [{"exp": NOW - 5}, {"iat": NOW + 300}, {"iss": "https://evil"}, {"iss": "accounts.google.com"}, {"iat": None}, {"exp": None}, {"aud": None}, {"aud": "you"}]
    tokens = [good, good[:-6] + "AAAAAA", "x.y.z", "x", *(false.signed({name: value for name, value in {**claims, **new}.items() if value is not None}) for new in changes),
              false.signed(claims, "other"), false.signed(claims, alg="none"), false.signed(claims, alg="HS256")]
    return IMPORTS + "".join(f"id_token.verify_oauth2_token({token!r}, gar.Request(), 'me')\n" for token in tokens)


class GoogleBehindAProxy(Google):
    """Pub/Sub too is behind the proxy, under its real name."""

    def __init__(self):
        super().__init__()
        del self.env["PUBSUB_EMULATOR_HOST"]
        self.env["GRPC_DEFAULT_SSL_ROOTS_FILE_PATH"] = self.env["SSL_CERT_FILE"]


LISTS = "projects/project-1/subscriptions/"


@case("google_chat", Google)
def lists_of_events(chat):
    code = IMPORTS + bot(chat) + "sub = pubsub_v1.SubscriberClient(credentials=creds)\n"
    for name in ("missing", "closed"):
        code += f"sub.get_subscription(request={{'subscription': '{LISTS}{name}'}})\n"
    return code + f"listener = Listener('ack')\nreading = sub.subscribe('{LISTS}closed', callback=listener)\nreading.result(10)\nsub.close()\n"


@case("google_chat", Google)
def events(chat):
    for text in ("one", "two", "drei ü"):
        chat.pubsub.stdin.write(json.dumps({"raw": text, "attributes": {"ce-type": "t"}}) + "\n")
    chat.pubsub.stdin.flush()
    return IMPORTS + bot(chat) + f"""
sub = pubsub_v1.SubscriberClient(credentials=creds)
listener = Listener('nack', 'ack')
reading = sub.subscribe('{LISTS}chat', callback=listener, flow_control=pubsub_v1.types.FlowControl(max_messages=1, max_bytes=16777216))
calls = listener.calls(4)
""" + "".join(f"calls[{place}][0].data\ncalls[{place}][0].attributes['ce-type']\n" for place in range(4)) + "reading.done()\nreading.cancel()\nsub.close()\n"


@case("google_chat", GoogleBehindAProxy)
def lists_of_events_through_a_proxy(chat):
    return lists_of_events(chat)


@case("google_chat", GoogleBehindAProxy)
def events_through_a_proxy(chat):
    return events(chat)
