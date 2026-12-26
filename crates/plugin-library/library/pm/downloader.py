# Copied from Hermes Agent v1.0.8, file pm/downloader.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Resumable, hash-verified, multi-connection downloads.

Every large fetch in Hermes goes through this one downloader: pm
packages (pinned sha256 from lock.json) and local models (deliberately
unverified — catalog sizes may lag an upstream re-upload, so sha256 is
optional per source).

Transport is https, plus plain http on loopback (test servers) and on the
user's own npm registry when it is http (``Source.http_mirror``, #150032).
Bytes from that registry are pinned by sha256 and bounded in size before the
hash check; anything it refuses or cannot serve falls back to the next source.
``security.require_https_downloads`` in config.yaml opts out of that registry exception.

Partial state is the downloader's own. Files land in a managed
partials area keyed by sha256(url). One process owns each key while it
transfers or publishes. Complete bytes are copied to destination-local
staging before atomic replacement; a failed copy leaves the old destination
intact. An interrupted download keeps its durable ranges bound to the remote
length, strong ETag and optional pinned hash. Unidentified data restarts
instead of mixing bytes from different upstream versions.

The progress callback reports the whole job AND the per-dest bitmap:
``progress(overall_done, overall_total, ranges)`` where ``ranges`` maps
the destination path to half-open [start, end) runs. ``done_bytes`` is the sum;
``ranges`` is the shape — one datum, two resolutions.
"""

from __future__ import annotations

import http.client
import socket
import ssl
import urllib.error
import urllib.parse
import urllib.request
from typing import Callable
from pm.network import edge_block, is_transient

# GitHub's release-asset CDN (release-assets.githubusercontent.com, which
# TUR's pool 302s to) 403s unknown tool UAs from CI runner IP ranges --
# their docs require a real User-Agent. A browser-shaped one is the
# least-privileged string every asset CDN accepts.
_UA = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) hermes-pm/1.0", "Accept-Encoding": "identity"}
_LOOPBACK_HOSTS = frozenset({"127.0.0.1", "localhost", "::1"})


def _host(url: str) -> str | None:
    return urllib.parse.urlsplit(url).hostname


def _loopback(url: str) -> bool:
    """Plain http to a local test server. Parsed, not prefix-matched:
    ``http://127.0.0.1:@evil.com/`` names evil.com as its host."""
    try:
        parts = urllib.parse.urlsplit(url)
        host = parts.hostname
    except ValueError:  # malformed bracketed host
        return False
    return parts.scheme == "http" and "@" not in parts.netloc and host in _LOOPBACK_HOSTS


class _HttpsRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Redirects keep the transport rule: an https hop never lands on http.

    Only a request already on plain http (loopback, or the user's http npm
    registry) may be redirected to http, and only to the same host: registries
    such as Nexus or Artifactory 30x tarballs for path normalisation or to a blob
    port. Another http host is refused, so an injected 302 cannot aim a request
    at arbitrary LAN or loopback services; the pinned hash still decides the bytes.
    """

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # An https origin bouncing to a local listener would hand an unpinned
        # model file to whatever is bound there.
        loopback = _loopback(req.full_url) and _loopback(newurl)
        same_host_http = (req.full_url.startswith("http://") and newurl.startswith("http://")
                          and _host(req.full_url) == _host(newurl))
        if not (newurl.startswith("https://") or loopback or same_host_http):
            raise MirrorRefused(req.full_url, f"refusing redirect to non-https url: {newurl}")
        # urllib preserves our User-Agent and range headers. Do not re-add
        # arbitrary headers after its redirect policy has processed them.
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _https_context() -> ssl.SSLContext:
    # Trust a CA the store holds even when its own issuer is absent: Windows can
    # cache Let's Encrypt "Root YR" without ISRG Root X1. Python 3.13+ does this
    # by default; the older interpreter that starts a cold update does not.
    context = ssl.create_default_context()
    context.verify_flags |= ssl.VERIFY_X509_PARTIAL_CHAIN
    return context


# A host that drops SYNs must fail in seconds, so the bounded retries and then the pinned mirror
# get their turn: under the read timeout one dead connect cost a minute or more per attempt
# (macOS's own connect limit is 75 s), about 5 min per artifact before the mirror was tried.
_CONNECT_TIMEOUT = 20.0


def _connect_bounded(connection: http.client.HTTPConnection, connect: Callable[[], None]) -> None:
    """TCP, proxy tunnel and TLS setup get the short bound; body reads keep the request's timeout."""
    read_timeout = connection.timeout
    connection.timeout = _CONNECT_TIMEOUT if read_timeout is None else min(read_timeout, _CONNECT_TIMEOUT)
    try:
        connect()
    finally:
        connection.timeout = read_timeout
    connection.sock.settimeout(read_timeout)


class _HTTPConnection(http.client.HTTPConnection):
    def connect(self) -> None:
        _connect_bounded(self, super().connect)


class _HTTPSConnection(http.client.HTTPSConnection):
    def connect(self) -> None:
        _connect_bounded(self, super().connect)


class _HTTPHandler(urllib.request.HTTPHandler):
    def http_open(self, req):
        return self.do_open(_HTTPConnection, req)


class _HTTPSHandler(urllib.request.HTTPSHandler):
    def __init__(self, context: ssl.SSLContext):
        super().__init__(context=context)
        self._tls = context

    def https_open(self, req):
        return self.do_open(_HTTPSConnection, req, context=self._tls)


_OPENER = urllib.request.build_opener(
    _HttpsRedirectHandler(), _HTTPHandler(), _HTTPSHandler(context=_https_context())
)


class DownloadError(RuntimeError):
    """Base class for downloader failures."""


class DownloadTransportError(DownloadError):
    """An exhausted network request, with its original status and URL."""

    def __init__(self, url: str, cause: Exception):
        self.url = url
        self.status = cause.code if isinstance(cause, urllib.error.HTTPError) else None
        # A host that does not resolve is not worth a retry, but the pinned
        # mirror is a different host and the hash still guards the bytes.
        unresolved = isinstance(getattr(cause, "reason", cause), socket.gaierror)
        # Any 5xx is the upstream host failing, not its bytes changing: a CDN's
        # origin-down codes (520-527) are what a dead third-party host returns.
        self.fallback_allowed = (
            self.status in (401, 403, 404, 410) or (self.status or 0) >= 500
            or unresolved or is_transient(cause)
        )
        refused = edge_block(cause) or ("the host refused access" if self.status in (401, 403) else None)
        reason = f"{cause}; {refused}" if refused else str(cause)
        super().__init__(f"download failed from {url}: {reason}")


class MirrorRefused(DownloadTransportError):
    """A source the transport policy will not use (a refused redirect, an oversized
    plain-http body); the pinned fallback is tried, as for an unreachable host."""

    def __init__(self, url: str, reason: str):
        self.url, self.status, self.fallback_allowed = url, None, True
        DownloadError.__init__(self, f"download failed from {url}: {reason}")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
