"""Lets the libraries of Slack and Discord in a gateway talk to `chat_server.py`. Python loads it at its start, because
its folder is in `PYTHONPATH`. The code of Hermes does not change."""
import importlib.util
import os
import sys


def slack(module):
    start, url = module.AsyncBaseClient.__init__, os.environ["FALSE_SLACK"]
    module.AsyncBaseClient.__init__ = lambda self, token=None, base_url=url, **more: start(self, token, base_url, **more)


def discord_requests(module):
    module.Route.BASE = os.environ["FALSE_DISCORD"]


def discord_events(module):
    socket = module.DiscordWebSocket
    start = socket.from_client.__func__
    socket.DEFAULT_GATEWAY = type(socket.DEFAULT_GATEWAY)(os.environ["FALSE_DISCORD"].replace("http", "ws", 1))
    socket.from_client = classmethod(lambda cls, client, **more: start(cls, client, **{**more, "compress": False}))


CHANGES = {}
if "FALSE_SLACK" in os.environ:
    CHANGES["slack_sdk.web.async_base_client"] = slack
if "FALSE_DISCORD" in os.environ:
    CHANGES |= {"discord.http": discord_requests, "discord.gateway": discord_events}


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
