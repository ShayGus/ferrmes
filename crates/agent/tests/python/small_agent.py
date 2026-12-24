"""A small agent for the tests of the line."""
import asyncio
import contextlib
import contextvars
import copy
import dataclasses
import enum
import threading

from gateway.session_context import _SESSION_KEY, _UNSET

OWN = contextvars.ContextVar("own", default="none")
steps = []
KEPT = threading.local()


class Mood(enum.Enum):
    GOOD = "good"


@dataclasses.dataclass(frozen=True)
class Answer:
    text: str
    mood: Mood


class Refused(Exception):
    def __init__(self, reason):
        super().__init__(reason)
        self.reason = reason

    def __str__(self):
        return f"refused: {self.reason}"


class Agent:
    def __init__(self, name, stream=None):
        self.name, self.stream, self.heard = name, stream, []

    def talk(self, text):
        for word in text.split():
            self.stream(word)
        return Answer(text.upper(), Mood.GOOD)

    async def think(self, seconds):
        steps.append("begin")
        try:
            await asyncio.sleep(seconds)
        except asyncio.CancelledError:
            steps.append("cancelled")
            raise
        steps.append("end")
        return self.name

    async def ask(self, question):
        return await question("may I?")

    def refuse(self):
        raise Refused("no")


def is_agent(value):
    return isinstance(value, Agent)


def add_to(items, parts):
    items.append(4)
    parts["new"] = [1]
    return len(items)


def later(moment, wait, zones):
    """The new time shows that the zone came as a whole, because the clocks change in between."""
    return [moment + wait, wait, moment.date(), moment.timetz(), *zones]


def nested(depth, function):
    """Each side calls the other one inside of its own call."""
    return depth if depth == 0 else function(depth - 1, nested) + 1


class Basket:
    """It has the methods of a container."""

    def __init__(self):
        self.content = []

    def __len__(self):
        return len(self.content)

    def __iter__(self):
        return iter(self.content)

    def __str__(self):
        return f"basket of {len(self)}"


@contextlib.contextmanager
def scope(name):
    token = OWN.set(name)
    steps.append(f"enter {name} {threading.get_ident() == threading.main_thread().ident}")
    try:
        yield name
    finally:
        OWN.reset(token)
        steps.append(f"exit {name}")


def own():
    return OWN.get()


def key():
    value = _SESSION_KEY.get()
    return "unset" if value is _UNSET else value


def set_key(value):
    _SESSION_KEY.set(value)


def keep(value=None):
    """Keeps a value for this thread, and returns the one before. The first element is the thread."""
    before, KEPT.value = getattr(KEPT, "value", None), value
    return [threading.get_ident(), before]


def in_a_thread(function):
    answers = []
    thread = threading.Thread(target=lambda: answers.append(function("from a thread")))
    thread.start()
    thread.join()
    return answers


def raise_again(error):
    try:
        raise error
    except Refused as same:
        return same.reason


def call_and_catch(function):
    try:
        function()
    except KeyError as error:
        return f"caught {error}"


def keep_in_a_thread(function):
    def work():
        keep("before")
        thread, before = function("after")
        answers.extend([thread == threading.get_ident(), before])

    answers = []
    thread = threading.Thread(target=work)
    thread.start()
    thread.join()
    return answers


def on_its_own_loop(function):
    """A thread with an event loop, such as the one of the MCP servers."""
    async def who():
        await asyncio.sleep(0.01)
        return threading.get_ident()

    async def work():
        lock = asyncio.Lock()
        threads = await function(lock, who)
        slow = asyncio.create_task(function(lock, lambda: Agent("slow").think(9)))
        await asyncio.sleep(0.2)
        slow.cancel()
        with contextlib.suppress(asyncio.CancelledError):
            await slow
        answers.extend([threads == [threading.get_ident()] * 2, lock.locked(), slow.cancelled(), steps[-1]])

    answers = []
    thread = threading.Thread(target=lambda: asyncio.run(work()))
    thread.start()
    thread.join()
    return answers


def copy_of(thing):
    other = copy.copy(thing)
    other.word = "new"
    return [thing.word, other.word]


def make(cls, *args):
    return [isinstance(cls, type), cls(*args)]
