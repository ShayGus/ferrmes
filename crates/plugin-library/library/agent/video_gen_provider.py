# Copied from Hermes Agent v1.0.8, file agent/video_gen_provider.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Video Generation Provider ABC.

Providers register via ``PluginContext.register_video_gen_provider()`` and live
in ``<repo>/plugins/video_gen/<name>/`` (built-in) or
``~/.hermes/plugins/video_gen/<name>/``; mirrors ``agent/image_gen_provider.py``.
One tool covers text-to-video and image-to-video: ``image_url`` present routes to
the provider's image-to-video endpoint. Source media (``video_url`` edit,
``audio_url`` avatar) are opt-in per model via ``capabilities()["video_input"]`` /
``["audio_input"]`` specs; the tool refuses them (and params outside the spec) otherwise.

Response shape (:func:`success_response` / :func:`error_response`): ``success``,
``video`` (URL or absolute path), ``model``, ``prompt``, ``modality``
("text" | "image"), ``aspect_ratio``, ``duration`` (seconds, 0 if n/a),
``provider``; plus ``error`` / ``error_type`` only when ``success`` is False.
"""

from __future__ import annotations

import abc
import logging
from pathlib import Path
from typing import Any, Optional
from agent import provider_media
from agent.provider_base import CatalogProviderBase

logger = logging.getLogger(__name__)
# Advertised as an enum hint in the tool schema; providers may accept a narrower
# or wider set and are responsible for clamping.
COMMON_ASPECT_RATIOS: tuple[str, ...] = (
    "16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9"
)
DEFAULT_ASPECT_RATIO = "16:9"
COMMON_RESOLUTIONS: tuple[str, ...] = ("480p", "540p", "720p", "768p", "1080p")
DEFAULT_RESOLUTION = "720p"


class VideoGenProvider(CatalogProviderBase):
    """Abstract base class for a video generation backend: implement :attr:`name`
    and :meth:`generate`. ``list_models`` entries are **model families** and may
    add ``speed`` / ``strengths`` / ``price`` / advisory ``modalities``."""

    def capabilities(self) -> dict[str, Any]:
        """Supported features (keys below, all optional) used for soft validation,
        capability-gated params in the dynamic ``video_generate`` schema, and the
        picker. Default fails closed: text-only, no optional features. Optional
        ``description_notes`` (list of str) are appended to the ``video_generate``
        description as ``- <note>`` lines, for backend-specific usage the model needs.
        Optional ``supports_end_image`` (bool) and ``camera_motions`` (list of str, the
        accepted values) advertise the ``end_image_url`` / ``camera_motion`` kwargs; a
        provider may repeat them per model in ``list_models`` entries. Optional
        ``accepts_local_image_paths`` (bool): ``generate`` takes local file paths for its
        image inputs itself, so ``video_generate`` hands them over un-inlined. Reference
        counts ``max_reference_images`` / ``max_reference_videos`` / ``max_reference_audios``
        (0 = not taken) advertise the ``reference_*_urls`` lists for the selected model and
        route, and ``min_reference_images`` a required minimum; ``video_generate`` refuses
        lists the provider does not advertise instead of dropping them. Reference videos and
        audio reach ``generate`` as given (URL, ``data:`` URL or local path): a provider
        advertising them resolves local files itself."""
        return {
            "modalities": ["text"], "aspect_ratios": list(COMMON_ASPECT_RATIOS),
            "resolutions": list(COMMON_RESOLUTIONS), "max_duration": 10, "min_duration": 1,
            "supports_audio": False, "supports_negative_prompt": False, "supports_seed": False,
            "supports_upscale": False, "max_reference_images": 0,
        }

    @abc.abstractmethod
    def generate(
        self, prompt: str, *, model: Optional[str] = None, image_url: Optional[str] = None,
        reference_image_urls: Optional[list[str]] = None, duration: Optional[int] = None,
        aspect_ratio: str = DEFAULT_ASPECT_RATIO, resolution: str = DEFAULT_RESOLUTION,
        negative_prompt: Optional[str] = None, audio: Optional[bool] = None,
        seed: Optional[int] = None, **kwargs: Any,
    ) -> dict[str, Any]:
        """Generate a video from a prompt, or animate ``image_url`` when given; return
        :func:`success_response` / :func:`error_response`. Unknown ``kwargs`` MUST be
        ignored. Known optional kwargs: ``upscale`` (bool), a post-generation high-res
        pass (providers that honor it report ``upscaled: True`` in ``extra``);
        ``end_image_url`` (str), the last frame of an image-to-video job; ``camera_motion``
        (str), one of the model's ``camera_motions``; ``reference_video_urls`` /
        ``reference_audio_urls`` (list of str), reference-to-video inputs beside
        ``reference_image_urls``. A provider that cannot honour an
        end frame or camera move it was given returns an error rather than dropping it."""


# ─── Source media (clip edit / talking avatar): one validator for the tool and every provider ───
MEDIA_INPUTS = (("video_url", "video_input", "video"), ("audio_url", "audio_input", "audio"))
# Optional args checked against a spec's ``params``; nothing outside them may ride with a media input.
MEDIA_TUNABLES = ("duration", "aspect_ratio", "resolution", "negative_prompt", "audio", "seed", "upscale")
# Inputs of the text/image path that a clip edit or avatar never takes (every reference kind included).
MEDIA_EXCLUSIVE = ("reference_image_urls", "reference_video_urls", "reference_audio_urls", "end_image_url", "camera_motion")
SEED_RANGE = (0, 2**32 - 1)


def _given(value: Any) -> bool:
    """Passed at all: None is absent, so a blank string or empty list still counts and gets judged."""
    return value is not None


def _nonblank(value: Any) -> bool:
    if isinstance(value, str):
        return bool(value.strip())
    return isinstance(value, (list, tuple)) and any(isinstance(v, str) and v.strip() for v in value)


def _bounded_int(name: str, value: Any, lo: Optional[int], hi: Optional[int]) -> tuple[Optional[int], Optional[str]]:
    if isinstance(value, bool) or not isinstance(value, (int, str)) or not str(value).strip().lstrip("-").isdigit():
        return None, f"{name} must be a whole number"
    number = int(str(value).strip())
    if (lo is not None and number < lo) or (hi is not None and number > hi):
        return None, f"{name} must be between {lo} and {hi}, not {number}"
    return number, None


def check_media_request(caps: dict[str, Any], args: dict[str, Any]) -> tuple[dict[str, Any], Optional[str]]:
    """Validate a call's ``video_url`` / ``audio_url`` / ``source_request_id`` and every other input against the
    model's ``video_input`` / ``audio_input`` spec (the ``capabilities()`` view), before anything is read or uploaded.

    ``args`` holds the raw values as passed (None = not passed). Returns ``(normalized, error)``: ``normalized``
    is empty for a call with no source media, else the media URL, ``source_request_id`` and the checked
    ``resolution`` / ``duration`` / ``seed``. Shared by ``video_generate`` and providers so both refuse alike.
    """
    present = [(arg, cap, kind) for arg, cap, kind in MEDIA_INPUTS if _given(args.get(arg))]
    for arg, _cap, kind in present:
        if not (isinstance(args[arg], str) and args[arg].strip()):
            return {}, f"{arg} must be a non-empty string: an HTTPS URL or a local {kind} file path"
    source_request_id = args.get("source_request_id")
    if _given(source_request_id) and not (isinstance(source_request_id, str) and source_request_id.strip()):
        return {}, "source_request_id must be the non-empty `request_id` of an earlier result"
    if not present:
        return {}, ("source_request_id only applies together with video_url" if _given(source_request_id) else None)
    if len(present) > 1:
        return {}, "pass either video_url (edit a clip) or audio_url (talking avatar), not both"
    arg, cap, kind = present[0]
    spec = caps.get(cap)
    if not isinstance(spec, dict):
        return {}, f"the configured video model cannot take {arg}; the user can pick one that does via `hermes tools` → Video Generation"
    if _given(source_request_id) and kind != "video":
        return {}, "source_request_id only applies together with video_url"
    mixed = [key for key in MEDIA_EXCLUSIVE if _nonblank(args.get(key))] + (
        ["image_url"] if kind == "video" and _nonblank(args.get("image_url")) else [])
    if mixed:
        return {}, f"{', '.join(mixed)} cannot be combined with {arg}"
    if spec.get("requires_image") and not _nonblank(args.get("image_url")):
        return {}, f"image_url (the face to animate) is required with {arg}"
    allowed = set(spec.get("params") or ())
    refused = [k for k in MEDIA_TUNABLES if k not in allowed and _given(args.get(k)) and args.get(k) != ""
               and not (k in ("audio", "upscale") and args.get(k) is False)]  # an explicit "off" asks for nothing
    if refused:
        return {}, f"{', '.join(refused)} not supported with {arg} on this model (supported: {', '.join(sorted(allowed)) or 'prompt only'})"
    out: dict[str, Any] = {arg: args[arg].strip(), **({"source_request_id": source_request_id.strip()} if source_request_id else {})}
    resolution = args.get("resolution")
    if _given(resolution):
        choices = list(spec.get("resolutions") or ())
        if not (isinstance(resolution, str) and resolution.strip() in choices):
            return {}, f"resolution must be one of {', '.join(choices)} with {arg}, not {resolution!r}"
        out["resolution"] = resolution.strip()
    for name, lo, hi in (("duration", spec.get("min_duration"), spec.get("max_duration")), ("seed", *SEED_RANGE)):
        if _given(args.get(name)) and name in allowed:
            out[name], error = _bounded_int(name, args[name], lo, hi)
            if error:
                return {}, f"{error} with {arg}"
    return out, None


_GENERATED_VIDEO_KIND = f"{provider_media.GENERATED_SUBDIR}/videos"


def save_b64_video(b64_data: str,*, prefix: str="video", extension: str="mp4") -> Path:
    """Decode base64 video data into ``$HERMES_HOME/cache/generated/videos/``; return the path."""
    return provider_media.save_b64(_GENERATED_VIDEO_KIND, b64_data, prefix=prefix, extension=extension)


def save_bytes_video(raw: bytes,*, prefix: str="video", extension: str="mp4") -> Path:
    """Write raw video bytes (e.g. an HTTP download body) to the cache."""
    return provider_media.save_bytes(_GENERATED_VIDEO_KIND, raw, prefix=prefix, extension=extension)


class MediaArgumentError(ValueError):
    """A caller-supplied media argument is malformed; refused rather than coerced away (message is model-safe)."""


def checked_media_list(name: str, value: Any) -> Optional[list[str]]:
    """A ``reference_*_urls`` argument, validated BEFORE any normalization: ``None`` / ``[]`` mean omitted; a string is
    one item; otherwise every item must be a non-blank string. Anything else raises :class:`MediaArgumentError`, so a
    blank or malformed entry never silently turns a reference job into a billed text-to-video job."""
    if value is None:
        return None
    items = [value] if isinstance(value, str) else value if isinstance(value, (list, tuple)) else None
    if items is None:
        raise MediaArgumentError(f"{name} must be a list of URL or file-path strings, not {type(value).__name__}.")
    bad = [i for i, item in enumerate(items) if not (isinstance(item, str) and item.strip())]
    if bad:
        raise MediaArgumentError(f"{name}[{bad[0]}] is empty or not a string; pass a URL or file path for every entry, or omit {name}.")
    return [item.strip() for item in items] or None


def checked_media_str(name: str, value: Any) -> Optional[str]:
    """An ``end_image_url`` / ``camera_motion`` argument: ``None`` means omitted; otherwise a non-blank string, else
    :class:`MediaArgumentError` (a blank value is refused, not read as \"not given\")."""
    if value is None:
        return None
    if not isinstance(value, str) or not value.strip():
        raise MediaArgumentError(f"{name} must be a non-empty string; omit it instead of passing an empty value.")
    return value.strip()


def success_response(
    *, video: str, model: str, prompt: str, modality: str = "text", aspect_ratio: str = "",
    duration: int = 0, provider: str, extra: Optional[dict[str, Any]] = None,
) -> dict[str, Any]:
    """Uniform success dict; ``extra`` keys are added without overriding standard ones."""
    payload: dict[str, Any] = {
        "success": True, "video": video, "model": model, "prompt": prompt, "modality": modality,
        "aspect_ratio": aspect_ratio, "duration": int(duration) if duration else 0, "provider": provider,
    }
    for k, v in (extra or {}).items():
        payload.setdefault(k, v)
    return payload


def error_response(
    *, error: str, error_type: str = "provider_error", provider: str = "", model: str = "",
    prompt: str = "", aspect_ratio: str = "",
) -> dict[str, Any]:
    """Build a uniform error response dict."""
    return {
        "success": False, "video": None, "error": error, "error_type": error_type, "model": model,
        "prompt": prompt, "aspect_ratio": aspect_ratio, "provider": provider,
    }

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
