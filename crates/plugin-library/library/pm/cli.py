# Copied from Hermes Agent v1.0.8, file pm/cli.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""hermes pm: lock / install / repair / env / doctor / gc / bundle."""

from __future__ import annotations

from pm.store import ALL_TARGETS, hash_url
from pm.update import reuse_index_responses


@reuse_index_responses()
def _pin_artifacts(package, decision, current: dict) -> dict:
    """Retain unresolved targets and reuse hashes for unchanged artifact URLs."""
    per_target = decision.per_target or {t: decision.version for t in ALL_TARGETS}
    artifacts = dict(current)
    hashes: dict[str, str] = {}
    for target, version in per_target.items():
        if package.missing_reason(target) is not None:
            continue
        old = current.get(target, current.get("any", []))
        old = old if isinstance(old, list) else [old]
        known = {row["url"]: row["sha256"] for row in old}
        urls = decision.artifact_updates.get(target)
        if urls is None:
            urls = package.fetch_urls(version, target)
        if urls == [row["url"] for row in old]:
            continue
        pinned = []
        for url in urls:
            digest = known.get(url) or hashes.get(url)
            if not digest:
                digest = package.known_sha256(version, url) or hash_url(url)
                hashes[url] = digest
            pinned.append({"url": url, "sha256": digest})
        artifacts[target] = pinned[0] if len(pinned) == 1 else pinned
    return artifacts


if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program pm.cli")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
