"""Lets a gateway with Slack, Discord, LINE or SMS talk to `chat_server.py`. Python loads it at its start, because
its folder is in `PYTHONPATH`. The code of Hermes does not change."""
import importlib.util
import json
import os
import socket
import sys


def slack(module):
    start, url = module.AsyncBaseClient.__init__, os.environ["FALSE_SLACK"]
    module.AsyncBaseClient.__init__ = lambda self, token=None, base_url=url, **more: start(self, token, base_url, **more)


def discord_requests(module):
    module.Route.BASE = os.environ["FALSE_DISCORD"]
    connect = module.HTTPClient.ws_connect
    voice = "wss://" + os.environ.get("FALSE_DISCORD_VOICE", "nothing")
    here = os.environ["FALSE_DISCORD"].replace("http", "ws", 1)

    async def connect_here(self, url, **more):
        if url.startswith(voice):
            url = here + url[len(voice):].removeprefix(":443")
        return await connect(self, url, **more)

    module.HTTPClient.ws_connect = connect_here
    get = module.HTTPClient.get_from_cdn
    module.HTTPClient.get_from_cdn = lambda self, url: get(self, url.replace(FILES_OF_DISCORD, os.environ["FALSE_DISCORD"]))


def discord_events(module):
    socket = module.DiscordWebSocket
    start = socket.from_client.__func__
    socket.DEFAULT_GATEWAY = type(socket.DEFAULT_GATEWAY)(os.environ["FALSE_DISCORD"].replace("http", "ws", 1))
    socket.from_client = classmethod(lambda cls, client, **more: start(cls, client, **{**more, "compress": False}))


def files(module):
    """What Hermes gets with `httpx` from the hosts of the files."""
    hosts, find = json.loads(os.environ["FERRMES_FALSE_HOSTS"]), module.AsyncClient._transport_for_url

    class Here(module.AsyncHTTPTransport):
        async def handle_async_request(self, request):
            here = module.URL(hosts[request.url.host])
            request.url = request.url.copy_with(scheme=here.scheme, host=here.host, port=here.port)
            return await super().handle_async_request(request)

    module.AsyncClient._transport_for_url = lambda self, url: Here() if url.host in hosts else find(self, url)


def names():
    """The network of a run is closed, and Hermes gets no file from a host without a public address."""
    hosts, find = json.loads(os.environ["FERRMES_FALSE_HOSTS"]), socket.getaddrinfo
    socket.getaddrinfo = lambda host, *more, **named: find("8.8.8.8" if host in hosts else host, *more, **named)


def line(module):
    for name in ("LINE_REPLY_URL", "LINE_PUSH_URL", "LINE_LOADING_URL", "LINE_BOT_INFO_URL"):
        setattr(module, name, getattr(module, name).replace("https://api.line.me", os.environ["FALSE_LINE"]))


def twilio(module):
    module.TWILIO_API_BASE = module.TWILIO_API_BASE.replace("https://api.twilio.com", os.environ["FALSE_TWILIO"])


FILES_OF_DISCORD = "https://cdn.discordapp.com"
CHANGES = {"httpx": files} if "FERRMES_FALSE_HOSTS" in os.environ else {}
if CHANGES:
    names()
if "FALSE_SLACK" in os.environ:
    CHANGES["slack_sdk.web.async_base_client"] = slack
if "FALSE_DISCORD" in os.environ:
    CHANGES |= {"discord.http": discord_requests, "discord.gateway": discord_events}
if "FALSE_LINE" in os.environ:
    CHANGES |= dict.fromkeys(("hermes_plugins.platforms__line.adapter", "plugins.platforms.line.adapter"), line)
if "FALSE_TWILIO" in os.environ:
    CHANGES |= dict.fromkeys(("hermes_plugins.platforms__sms.adapter", "plugins.platforms.sms.adapter"), twilio)


class Finder:
    def find_spec(self, name, path=None, target=None):
        if name not in CHANGES:
            return None
        change = CHANGES.pop(name)
        spec = importlib.util.find_spec(name)
        run = spec.loader.exec_module

        def run_and_change(module):
            run(module)
            change(module)

        spec.loader.exec_module = run_and_change
        return spec


sys.meta_path.insert(0, Finder())
