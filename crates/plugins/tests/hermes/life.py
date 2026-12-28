# The script for the answers of Hermes and the test of ferrmes put this text before the code of each plugin in `lives.json`.
from pathlib import Path

from hermes_constants import get_hermes_home


def say(*words):
    """Writes the home that the code sees, and the words."""
    place = next(folder for folder in Path(__file__).resolve().parents if folder.name == "plugins").parents[1]
    with (place / "ran").open("a") as file:
        print(get_hermes_home(), *words, file=file)


class Listener:
    def __init__(self, event, events, fails):
        self.event, self.events, self.fails = event, events, fails

    def __call__(self, news):
        self.events.append([self.event, news])
        if self.fails:
            raise ValueError("a listener fails")

    def __repr__(self):
        return f"the listener for {self.event}"


