"""Lets a gateway with Slack, Discord, LINE or SMS talk to `chat_server.py`. Python loads it at its start, because
its folder is in `PYTHONPATH`. The code of Hermes does not change."""
import importlib.util
import os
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


def discord_events(module):
    socket = module.DiscordWebSocket
    start = socket.from_client.__func__
    socket.DEFAULT_GATEWAY = type(socket.DEFAULT_GATEWAY)(os.environ["FALSE_DISCORD"].replace("http", "ws", 1))
    socket.from_client = classmethod(lambda cls, client, **more: start(cls, client, **{**more, "compress": False}))


def line(module):
    for name in ("LINE_REPLY_URL", "LINE_PUSH_URL", "LINE_LOADING_URL", "LINE_BOT_INFO_URL"):
        setattr(module, name, getattr(module, name).replace("https://api.line.me", os.environ["FALSE_LINE"]))


def twilio(module):
    module.TWILIO_API_BASE = module.TWILIO_API_BASE.replace("https://api.twilio.com", os.environ["FALSE_TWILIO"])


CHANGES = {}
if "FALSE_SLACK" in os.environ:
    CHANGES["slack_sdk.web.async_base_client"] = slack
if "FALSE_DISCORD" in os.environ:
    CHANGES |= {"discord.http": discord_requests, "discord.gateway": discord_events}
if "FALSE_LINE" in os.environ:
    CHANGES["hermes_plugins.platforms__line.adapter"] = line
if "FALSE_TWILIO" in os.environ:
    CHANGES["hermes_plugins.platforms__sms.adapter"] = twilio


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
