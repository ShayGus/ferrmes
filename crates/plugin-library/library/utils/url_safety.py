# Copied from Hermes Agent v1.0.8, file utils/url_safety.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""URL safety checks — blocks requests to private/internal network addresses (SSRF).

``security.allow_private_urls: true`` disables private-IP blocking (DNS that resolves public
names to private ranges); cloud metadata hostnames/IPs are **always** blocked. A local TUN proxy
that answers DNS with a fake-ip block (Mihomo/Clash fake-ip, Surge enhanced) declares that block
in ``security.fake_ip_ranges`` so its sentinel answers are dialable instead of looking private;
the list is empty by default, so the sentinel stays blocked for everyone else. DNS rebinding
(TOCTOU) is closed for Hermes-owned httpx paths by ``create_ssrf_safe_[async_]client()``, which
re-apply the policy at TCP connect and dial the validated IP while preserving Host/SNI. Redirect
bypass is mitigated by response hooks re-validating each target (``redirect_target_from_response``).
"""

import ipaddress
import logging
import socket
import re
from typing import Any, Optional
from urllib.parse import quote, unquote, urljoin, urlsplit, urlunsplit

logger = logging.getLogger(__name__)
_HTTP_SCHEMES = frozenset({"http", "https"})
_IPAddress = ipaddress.IPv4Address | ipaddress.IPv6Address


def normalize_url_for_request(url: str) -> str:
    """ASCII-safe HTTP URL for Hermes-owned URL tools (IRI -> URI, e.g. ``https://wttr.in/Köln``).
    Preserves URL syntax and existing percent escapes while IDNA-encoding the host and
    percent-encoding non-ASCII path/query/fragment text. URL tool inputs only — never shell commands."""
    if not isinstance(url, str):
        return url
    raw = url.strip()
    if not raw:
        return raw

    # Repair model-emitted whitespace between scheme separator and authority
    # (``https:// docs.example``); that position is never meaningful in HTTP URLs.
    raw = re.sub(r"^([A-Za-z][A-Za-z0-9+.-]*://)\s+", r"\1", raw)
    try:
        parsed = urlsplit(raw)
    except ValueError:
        return raw
    if parsed.scheme.lower() not in _HTTP_SCHEMES:
        return raw
    netloc, hostname = parsed.netloc, parsed.hostname
    if hostname:
        try:
            ascii_host = hostname.encode("idna").decode("ascii")
        except UnicodeError:
            ascii_host = hostname
        if ascii_host != hostname:
            netloc = netloc.replace(hostname, ascii_host, 1)
    safe = "/%:@!$&'()*+,;="
    return urlunsplit((parsed.scheme, netloc, quote(parsed.path, safe=safe),
                       quote(parsed.query, safe=safe + "?"), quote(parsed.fragment, safe=safe + "?")))


# Cloud metadata hostnames — always blocked regardless of DNS or config toggle.
_BLOCKED_HOSTNAMES = frozenset({"metadata.google.internal", "metadata.goog"})
# Cloud metadata / credential endpoints (the #1 SSRF target) — always blocked, also in
# IPv4-mapped IPv6 form (resolvers may return ``::ffff:x.x.x.x``; ipaddress treats those as distinct).
_METADATA_V4 = (
    "169.254.169.254",  # AWS/GCP/Azure/DO/Oracle metadata
    "169.254.170.2",    # AWS ECS task metadata (task IAM creds)
    "169.254.169.253",  # Azure IMDS wire server
    "100.100.100.200",  # Alibaba Cloud metadata
)
_ALWAYS_BLOCKED_IPS = frozenset(
    {ipaddress.ip_address(ip) for ip in _METADATA_V4}
    | {ipaddress.ip_address("::ffff:" + ip) for ip in _METADATA_V4}
    | {ipaddress.ip_address("fd00:ec2::254")}  # AWS metadata (IPv6)
)
# Entire link-local range (no legit agent target), plus its IPv4-mapped form.
_ALWAYS_BLOCKED_NETWORKS = tuple(ipaddress.ip_network(n) for n in ("169.254.0.0/16", "::ffff:169.254.0.0/112"))
# RFC 2765 IPv4-translated wrapper ``::ffff:0:a.b.c.d`` — the second form resolvers may use to
# answer an IPv4 name (on the reporting macOS host, fake-IP TUN DNS returns it alongside the
# plain address). ``ip.ipv4_mapped`` does not read it; ``_embedded_ipv4`` handles it explicitly.
_IPV4_TRANSLATED_NETWORK = ipaddress.ip_network("::ffff:0:0:0/96")
# RFC 6052 NAT64 well-known prefix ``64:ff9b::a.b.c.d`` — on DNS64 networks resolvers answer
# AAAA-less names with the IPv4 embedded there, and ``ipaddress`` flags the whole block
# ``is_reserved``, which would block every public target behind the prefix. ``_embedded_ipv4``
# unwraps it so the embedded address's verdict decides (private/CGNAT/metadata keep blocking).
_NAT64_WELL_KNOWN_NETWORK = ipaddress.ip_network("64:ff9b::/96")
# More IPv6 forms that deliver to an embedded IPv4: the RFC 8215 local-use NAT64 block, 6to4
# (RFC 3056), IPv4-compatible (RFC 4291) and Teredo (RFC 4380). Only the metadata floor reads
# them (``_floor_ipv4_readings``): ``ipaddress`` reports each block private or reserved on current
# Python releases, so with ``allow_private_urls`` off they stay blocked whatever they carry.
_NAT64_LOCAL_USE_NETWORK = ipaddress.ip_network("64:ff9b:1::/48")
_IPV4_COMPATIBLE_NETWORK = ipaddress.ip_network("::/96")
# RFC 6052 prefix lengths a network can carve from 64:ff9b:1::/48. The IPv4 follows the prefix and
# skips bits 64-71 (the "u" octet): a /48 puts it in bits 48-63 and 72-87, a /96 in the last 32.
# Which length a network uses is not visible in the address, so the floor checks every reading.
_NAT64_LOCAL_USE_PREFIX_LENGTHS = (48, 56, 64, 96)


def _normalize_hostname(host: Optional[str]) -> str:
    return (host or "").strip().lower().rstrip(".")


# urllib.parse and WHATWG parsers (browsers, Node-based fetch backends, also urllib3) can take a
# different host from one string: WHATWG ends the authority at ``\``, percent-decodes the host and
# accepts ``http:\\host`` or ``http:///host``; urlsplit does none of these. So
# ``http://127.0.0.1:8080\@1.1.1.1`` is 1.1.1.1 here and 127.0.0.1:8080 in a browser. Such
# URLs are refused rather than guessed at. WHATWG strips every C0 control from the ends, but urlsplit
# keeps a trailing one in the host, so only ordinary whitespace is stripped before looking for controls.
_URL_EDGE_WHITESPACE = " \t\n\r\x0b\x0c"
# Dots IDNA maps to "." (ideographic, fullwidth, halfwidth ideographic); used when IDNA encoding fails.
_IDNA_DOTS = str.maketrans(dict.fromkeys("。．｡", "."))


def _url_hostname(url: str, *, percent_decode: bool = False) -> str:
    """The host of *url* in the form a WHATWG client dials it: IDNA-encoded (so ``169.254.169.254。``
    is ``169.254.169.254``), lowercased, trailing dot dropped, optionally percent-decoded first."""
    host = urlsplit(url.strip(_URL_EDGE_WHITESPACE)).hostname or ""
    if percent_decode:
        host = unquote(host)
    try:
        host = host.encode("idna").decode("ascii")
    except UnicodeError:
        host = host.translate(_IDNA_DOTS)
    return _normalize_hostname(host)


def _authority_ambiguity(url: str, *, floor: bool = False) -> Optional[str]:
    """Why another client could read a different host or port from an http(s) *url* than urlsplit
    does, else None. ``\\`` and ``@`` after the authority (path, query, fragment) are accepted: every
    parser has fixed the host by then, and WHATWG's ``\\`` -> ``/`` rewrite only changes the path.
    ``floor`` keeps only what can move the host itself (controls, no ``//``, ``\\`` in the authority):
    userinfo and an unparseable port (templated ``{port}``/``%d`` literals) leave the host as is, and
    the floor checks a percent-encoded host after decoding it."""
    url = url.strip(_URL_EDGE_WHITESPACE)
    parts = urlsplit(url)
    if parts.scheme.lower() not in _HTTP_SCHEMES:
        return None
    if any(ord(c) < 0x20 or ord(c) == 0x7F for c in url):
        return "control character in URL"  # urlsplit silently drops tab/CR/LF anywhere
    if not parts.netloc:
        return "authority not introduced by //"
    if "\\" in parts.netloc:
        return "backslash in authority"
    if floor:
        return None
    _, at, host = parts.netloc.rpartition("@")
    if at:
        return "userinfo in authority"
    if "%" in host:
        return "percent-encoding in host"
    if any(c.isspace() for c in host):
        return "whitespace in host"
    try:
        _ = parts.port
    except ValueError:
        return "invalid port"
    return None


def _parse_ip(hostname: str) -> Optional[_IPAddress]:
    """IP object for a literal-IP hostname, else None."""
    try:
        return ipaddress.ip_address(hostname)
    except ValueError:
        return None


def _iter_resolved_ips(addr_info: Any):
    """Yield ``(raw, ip_str, ip)`` per getaddrinfo answer. ``ip_str`` has any IPv6 scope ID
    (``%eth0``) stripped; ``ip`` is None when still unparseable — each caller decides skip/fail/raise."""
    for _family, _, _, _, sockaddr in addr_info:
        raw = sockaddr[0]
        ip_str = raw.split("%")[0]
        yield raw, ip_str, _parse_ip(ip_str)


def _getaddrinfo(hostname: str, port: Optional[int] = None):
    return socket.getaddrinfo(hostname, port, socket.AF_UNSPEC, socket.SOCK_STREAM)


def _embedded_ipv4(ip: _IPAddress) -> _IPAddress:
    """The IPv4 address an IPv6 wrapper stands for — IPv4-mapped (``::ffff:x.x.x.x``),
    IPv4-translated (``::ffff:0:x.x.x.x``) or NAT64 well-known-prefix (``64:ff9b::x.x.x.x``);
    *ip* unchanged otherwise. ``ipaddress`` reads these wrappers as distinct IPv6 addresses (it
    even flags the NAT64 block ``is_reserved``), so every classification must see through them,
    or a resolver's sentinel / a cloud-metadata answer arrives as unrelated IPv6 space."""
    if isinstance(ip, ipaddress.IPv6Address):
        if ip.ipv4_mapped is not None:
            return ip.ipv4_mapped
        if ip in _IPV4_TRANSLATED_NETWORK or ip in _NAT64_WELL_KNOWN_NETWORK:
            return ipaddress.IPv4Address(int(ip) & 0xFFFFFFFF)
    return ip


def _rfc6052_ipv4(ip: ipaddress.IPv6Address, prefix_len: int) -> ipaddress.IPv4Address:
    """The IPv4 address RFC 6052 embeds after a *prefix_len*-bit NAT64 prefix (32-64 or 96)."""
    value = int(ip)
    if prefix_len == 96:
        return ipaddress.IPv4Address(value & 0xFFFFFFFF)
    without_u_octet = (value >> 64) << 56 | (value & ((1 << 56) - 1))  # bits 64-71 dropped: 120 bits
    return ipaddress.IPv4Address((without_u_octet >> (88 - prefix_len)) & 0xFFFFFFFF)


def _floor_ipv4_readings(ip: _IPAddress) -> list[_IPAddress]:
    """*ip* (unwrapped by ``_embedded_ipv4``) plus every IPv4 address it carries as a 6to4,
    Teredo (server and client), IPv4-compatible or local-use NAT64 address, for the metadata floor."""
    ip = _embedded_ipv4(ip)
    readings = [ip]
    if isinstance(ip, ipaddress.IPv6Address):
        if ip.sixtofour is not None:
            readings.append(ip.sixtofour)
        if ip.teredo is not None:
            readings.extend(ip.teredo)
        if ip in _IPV4_COMPATIBLE_NETWORK:
            readings.append(_rfc6052_ipv4(ip, 96))
        if ip in _NAT64_LOCAL_USE_NETWORK:
            readings.extend(_rfc6052_ipv4(ip, n) for n in _NAT64_LOCAL_USE_PREFIX_LENGTHS)
    return readings


def _is_always_blocked_ip(ip: _IPAddress) -> bool:
    return any(
        addr in _ALWAYS_BLOCKED_IPS or any(addr in net for net in _ALWAYS_BLOCKED_NETWORKS)
        for addr in _floor_ipv4_readings(ip)
    )


def is_always_blocked_url(url: str) -> bool:
    """True when the URL targets the always-blocked floor (cloud metadata) — only the sentinel
    hostnames/IPs, regardless of backend, routing, or ``allow_private_urls``. For callers that
    deliberately bypass the full check (e.g. hybrid cloud browser routing private URLs to a local
    sidecar) but must still enforce the floor. False for ordinary private/loopback URLs, DNS
    failures and parse errors (the caller's ordinary fail-closed path handles those); True for an
    http(s) URL whose host another client could read differently, which may hide a metadata target.
    A percent-encoded host is judged decoded, as WHATWG clients read it."""
    try:
        reason = _authority_ambiguity(url, floor=True)
        if reason is not None:
            logger.warning("Blocked request — ambiguous URL authority (always-blocked floor): %s", reason)
            return True
        hostname = _url_hostname(url, percent_decode=True)
        if not hostname:
            return False
        if hostname in _BLOCKED_HOSTNAMES:
            logger.warning("Blocked request to internal hostname (always-blocked floor): %s", hostname)
            return True
        ip = _parse_ip(hostname)
        if ip is not None:
            if _is_always_blocked_ip(ip):
                logger.warning("Blocked request to cloud metadata address (always-blocked floor): %s", hostname)
                return True
            return False
        try:
            addr_info = _getaddrinfo(hostname)
        except socket.gaierror:
            return False  # DNS failure is not part of the floor; caller's path handles it
        for raw, ip_str, resolved in _iter_resolved_ips(addr_info):
            if resolved is None:
                logger.warning("Unparseable IP address %r for hostname %s — skipping address", raw, hostname)
                continue
            if _is_always_blocked_ip(resolved):
                logger.warning(
                    "Blocked request to cloud metadata address (always-blocked floor): %s -> %s", hostname, ip_str
                )
                return True
        return False
    except Exception as exc:
        # Parse/unexpected errors are not "always blocked"; caller decides fail-open/closed.
        logger.debug("is_always_blocked_url error for %s: %s", url, exc)
        return False


class SSRFConnectionBlocked(ValueError):
    """Raised when connect-time DNS resolution violates the URL safety policy."""


def redirect_target_from_response(response: Any) -> Optional[str]:
    """Redirect target visible from inside an httpx response hook. ``response.next_request`` is
    frequently ``None`` inside hooks (populated later by the follower), which would make an SSRF
    redirect guard silently never fire — so resolve from ``Location`` first, then ``next_request``."""
    if not getattr(response, "is_redirect", False):
        return None
    location = (getattr(response, "headers", {}) or {}).get("location")
    if location:
        return urljoin(str(getattr(response, "url", "")), str(location))
    next_request = getattr(response, "next_request", None)
    return str(next_request.url) if next_request else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
