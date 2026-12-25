# Copied from Hermes Agent v1.0.8, file agent/context_references.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""@-reference expansion (``@file:``, ``@folder:``, ``@diff``, ``@git:``, ``@url:`` + plugin prefixes)."""

from __future__ import annotations

import re
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Awaitable, Callable, Sequence
from agent.file_safety import HOME_CREDENTIAL_DIRS, deny_key, deny_path_under
from agent.model_metadata import CHARS_PER_TOKEN, estimate_tokens_rough
from utils.path_containment import is_within
from hermes_cli._subprocess_compat import FILTER_DISCOVERY_FAILED, IS_WINDOWS, harden_git_argv, windows_hide_flags
from hermes_cli.sqlite_safe_read import LiveConnectionError
from hermes_cli.sizefmt import format_bytes
from hermes_platform.resolver.git import inspect_git

# --------------------------------------------------------------------------- Plugin context-reference
# provider API (Issue #26193) ---------------------------------------------------------------------------
BUILTIN_PREFIXES = frozenset({"diff", "staged", "file", "folder", "git", "url"})


@dataclass(slots=True)
class ContextCompletionItem:
    """A single autocomplete result from a context reference provider (a dataclass, so it crosses
    the plugin-host wire as data)."""

    text: str
    display: str = ""
    meta: str = ""

    def __post_init__(self) -> None:
        self.display = self.display or self.text


class ContextReferenceProvider(ABC):
    """Base class for plugin @-prefix providers, registered via ``PluginContext.register_context_reference()``."""

    prefix: str = ""  # e.g. "issue", "channel", "doc"
    description: str = ""  # shown in autocomplete meta column

    @abstractmethod
    async def autocomplete(self, query: str, *, limit: int = 10) -> list[ContextCompletionItem]:
        """Return autocomplete items for the given query string."""

    @abstractmethod
    async def expand(self, target: str) -> str | None:
        """Expand *target* to prompt content.  Return ``None`` to skip."""


_QUOTED_REFERENCE_VALUE = r'(?:`[^`\n]+`|"[^"\n]+"|\'[^\'\n]+\')'
REFERENCE_PATTERN = re.compile(
    rf"(?<![\w/])@(?:(?P<simple>diff|staged)\b|(?P<kind>file|folder|git|url):(?P<value>{_QUOTED_REFERENCE_VALUE}(?::\d+(?:-\d+)?)?|\S+))"
)
# Where any of the above could start, whichever plugins are loaded: the ``@`` of ``@diff``/``@staged`` or of an
# ``@kind:`` with a value to come (non-space, or the end of a fragment: ``@file:`` ending a name). It matches
# only up to the ``:``, so a reference inside another's value (``@file:@diff``) is found as well and every
# character is scanned once; ``inert_references`` finds where each reference ends.
_REFERENCE_START = re.compile(r"(?<![\w/])@(?:(?:diff|staged)(?![\w-])|[A-Za-z][\w-]*:(?=\S|$)|(?:diff|staged)\b)")
_REFERENCE_QUOTED_VALUE = re.compile(rf"{_QUOTED_REFERENCE_VALUE}(?::\d+(?:-\d+)?)?")
_WHITESPACE = re.compile(r"\s")
TRAILING_PUNCTUATION = ",.;!?"
_NEEDS_QUOTING = re.compile(r"""[\s()\[\]{}<>"'`]""")


@dataclass(frozen=True)
class ContextReference:
    raw: str
    kind: str
    target: str
    start: int
    end: int
    line_start: int | None = None
    line_end: int | None = None


@dataclass
class ContextReferenceResult:
    message: str
    original_message: str
    references: list[ContextReference] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    injected_tokens: int = 0
    expanded: bool = False
    blocked: bool = False


UrlFetcher = Callable[[str], str | Awaitable[str]] | None
Expansion = tuple[str | None, str | None]  # (warning, block) — exactly one side is set


def format_reference_value(value: str) -> str:
    """Quote a value so ``REFERENCE_PATTERN`` (bare alternative ``\\S+``) reads it back whole.
    Mirrors ``formatRefValue`` in the desktop's directive-text.tsx."""
    if not _NEEDS_QUOTING.search(value):
        return value
    for quote in ("`", '"', "'"):
        if quote not in value:
            return f"{quote}{value}{quote}"
    return value


def inert_references(text: str, within: Sequence[tuple[int, int]] | None = None) -> str:
    """``text`` with the ``@`` of every context reference made fullwidth (U+FF20): the agent still reads
    the words, nothing expands. For text an adapter adds to the sender's message that the sender did
    not write (a link preview, a contact card, a member's display name). ``within`` limits it to the
    references touching those ``(start, end)`` spans: text spliced into the sender's own words, where
    a reference can start before the splice or end after it.

    Linear in ``len(text)`` plus the spans: adapters run it on the event loop over text that can hold
    an inlined 100 KB file, where a run like ``@a:@a:…`` nests a reference start every few characters."""
    starts = _REFERENCE_START.finditer(text)
    if within is None:
        hits = [match.start() for match in starts]
    else:
        hits = list(_starts_touching(text, starts, within))
    if not hits:
        return text
    chars = list(text)
    for start in hits:
        chars[start] = "\uff20"
    return "".join(chars)


def _starts_touching(text: str, starts, within: Sequence[tuple[int, int]]):
    """The positions of the references in ``starts`` (in text order) that overlap a ``within`` span.
    Spans are merged and walked once; a bare value's end (its run of non-space) is found once per run."""
    spans: list[list[int]] = []
    for span_start, span_end in sorted(span for span in within if span[0] < span[1]):
        if spans and span_start < spans[-1][1]:
            spans[-1][1] = max(spans[-1][1], span_end)
        else:
            spans.append([span_start, span_end])
    index, run_end = 0, -1
    for match in starts:
        start = match.start()
        while index < len(spans) and spans[index][1] <= start:
            index += 1
        if index == len(spans):
            return
        if spans[index][0] <= start:  # starts inside a span
            yield start
            continue
        value = match.end()
        if text[value - 1] != ":" or value == len(text) or text[value].isspace():
            end = value  # @diff/@staged, or a value still to come
        elif quoted := _REFERENCE_QUOTED_VALUE.match(text, value):
            end = quoted.end()
        else:
            if value >= run_end:
                gap = _WHITESPACE.search(text, value)
                run_end = gap.start() if gap else len(text)
            end = run_end
        if spans[index][0] < end:
            yield start


# Desktop persists a large plain-text paste as a `.txt` under this Hermes-managed
# directory (apps/desktop/electron/composer-paste.ts) and attaches it as `@file:`.
# The chat's cwd is rarely an ancestor of it, so it is the one anchored root the
# workspace guard admits besides `allowed_root` itself.
COMPOSER_PASTES_DIRNAME = "composer-pastes"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
