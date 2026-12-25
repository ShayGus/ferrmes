# Copied from Hermes Agent v1.0.8, file agent/markdown_tables.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""CJK/wide-character-aware re-alignment of model-emitted markdown tables.

Models pad tables assuming one cell per character; CJK glyphs and most emoji
take two, so body rows drift right on real terminals. This rebuilds padding
with ``wcwidth.wcswidth`` while preserving pipes/dashes (Rich already aligns CJK).
Deliberately conservative: only contiguous ``| ... |`` blocks with a divider are
rewritten; single-line/mid-stream fragments pass through (callers buffer rows and
flush complete blocks). ``wcswidth`` returns ``-1`` for some emoji+variation-selector
sequences (``⚠️``); those clamp to 0 — a 1-cell drift beats widening every table.
"""

from __future__ import annotations

from bisect import bisect_left
import re

_SPACED_PIPE_RE = re.compile(r"(?<=\s)\|(?=\s)")


def _fills_cell(row: str, start: int, end: int) -> bool:
    """The backtick run ``row[start:end]`` is a whole cell: whitespace, then a pipe or the row edge, on
    both sides. A run touching a pipe (`` `| grep` ``, `` `cat |` ``) opens or closes code holding it."""
    left = start
    while left > 0 and row[left - 1].isspace():
        left -= 1
    right = end
    while right < len(row) and row[right].isspace():
        right += 1
    return ((left == 0 or (row[left - 1] == "|" and left < start))
            and (right == len(row) or (row[right] == "|" and right > end)))


# The letters an English contraction leaves after its apostrophe (don`t, it`s, we`ll, you`re).
_CONTRACTION_TAIL_RE = re.compile(r"(?:[stdm]|ll|re|ve)(?![A-Za-z])", re.IGNORECASE)


def _is_apostrophe(row: str, start: int, end: int) -> bool:
    """``row[start:end]`` is one backtick typed for an apostrophe inside an ASCII word (``don`t``)."""
    return (end - start == 1 and start > 0 and row[start - 1].isascii() and row[start - 1].isalpha()
            and _CONTRACTION_TAIL_RE.match(row, end) is not None)


def _is_space(row: str, pos: int) -> bool:
    return pos < 0 or pos >= len(row) or row[pos].isspace()


def _crossing_span(row: str, opener: int, opener_end: int, closing_end: int) -> bool:
    """A pair of non-apostrophe ticks across a spaced pipe is code unless a tick faces the wrong way:
    an opener ending the word before it (``foo` | ``), a closer starting the word after it
    (`` | `x``), or both runs alone in their cells (`` `` | x | `` ``). Symmetric padding
    (``执行` ls | grep py `即可``) is legal inside a span whatever surrounds it."""
    closer = closing_end - (opener_end - opener)
    if _fills_cell(row, opener, opener_end) and _fills_cell(row, closer, closing_end):
        return False
    left, right = opener_end, closer - 1
    while left < closer and row[left].isspace():
        left += 1
    while right >= opener_end and row[right].isspace():
        right -= 1
    if (left > opener_end and right < closer - 1 and left < right
            and row[left] != "|" and row[right] != "|"):
        return True
    return not ((_is_space(row, opener_end) and not _is_space(row, opener - 1) and row[opener - 1] != "|")
                or (_is_space(row, closer - 1) and not _is_space(row, closing_end)))


def _split_plain_row(row: str) -> list[str]:
    """Every pipe separates cells. Remove only the optional outer borders."""
    cells = [cell.strip() for cell in row.split("|")]
    if len(cells) > 1 and not cells[-1]:
        cells.pop()
    if len(cells) > 1 and not cells[0]:
        del cells[0]
    return cells


def split_table_row(row: str) -> list[str]:
    """Split a GFM row on unescaped pipes outside matched inline-code spans."""
    if "`" not in row and "\\" not in row:
        return _split_plain_row(row)

    # Pre-index runs by delimiter width: unmatched backticks must not rescan
    # the rest of a long, model-generated table row.
    next_run: dict[int, int] = {}
    matching_ends: dict[int, int] = {}
    scan = len(row) - 1
    while scan >= 0:
        if row[scan] != "`":
            scan -= 1
            continue
        end = scan + 1
        while scan >= 0 and row[scan] == "`":
            scan -= 1
        start = scan + 1
        width = end - start
        if width > 1 and width - 1 in next_run:
            matching_ends[start + 1] = next_run[width - 1]  # the opener left after an escaped first tick
        if width in next_run:
            matching_ends[start] = next_run[width]
        next_run[width] = end

    # A span may hold a spaced pipe (`` `ls | grep x` ``), but backticks used
    # as apostrophes in two cells (``don`t | it`s``) never pair across one. Any whitespace
    # counts (tab, NBSP, ideographic space), and adjacent delimiters (`` | | ``) each count.
    cell_edges = [m.start() for m in _SPACED_PIPE_RE.finditer(row)]

    def pairs_as_code(opener: int, opener_end: int, closing_end: int) -> bool:
        closer = closing_end - (opener_end - opener)
        edge = bisect_left(cell_edges, opener_end)
        if edge == len(cell_edges) or cell_edges[edge] >= closer:
            return True  # no spaced pipe between them
        if _is_apostrophe(row, closer, closing_end):
            return not _is_apostrophe(row, opener, opener_end) and _crossing_span(row, opener, opener_end, closing_end)
        if not _is_apostrophe(row, opener, opener_end):
            return _crossing_span(row, opener, opener_end, closing_end)
        # A closing tick must touch the code on its left. Its right side may
        # be a suffix or the end of the cell. Prefer a valid following span.
        if _is_space(row, closer - 1):
            return False
        following = matching_ends.get(closer)
        return (following is None or _is_apostrophe(row, following - (opener_end - opener), following)
                or not pairs_as_code(closer, closing_end, following))

    separators: list[int] = []
    i = 0
    while i < len(row):
        if row[i] == "\\":
            slash_start = i
            while i < len(row) and row[i] == "\\":
                i += 1
            if (i - slash_start) % 2 and i < len(row):
                i += 1  # the next character is escaped, including a pipe or backtick
            continue
        if row[i] == "`":
            end = i + 1
            while end < len(row) and row[end] == "`":
                end += 1
            closing_end = matching_ends.get(i)
            if closing_end is not None and pairs_as_code(i, end, closing_end):
                i = closing_end
                continue
            i = end  # unmatched or cross-cell backticks are literal
            continue
        if row[i] == "|":
            separators.append(i)
        i += 1

    start, end = 0, len(row)
    if separators and not row[: separators[0]].strip():
        start = separators[0] + 1
    if separators and not row[separators[-1] + 1 :].strip():
        end = separators[-1]
    if start > end:
        return [""]

    cells: list[str] = []
    cell_start = start
    for separator in separators:
        if start <= separator < end:
            cells.append(row[cell_start:separator].strip())
            cell_start = separator + 1
    cells.append(row[cell_start:end].strip())
    return cells

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
