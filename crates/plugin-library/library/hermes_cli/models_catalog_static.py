# Copied from Hermes Agent v1.0.8, file hermes_cli/models_catalog_static.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Static provider/model catalog tables (data only — no network).

Curated per-provider model lists, the canonical provider registry, display groups and alias
maps. Split out of ``hermes_cli.models``.
"""

from __future__ import annotations

# Fallback OpenRouter snapshot used when the live catalog is unavailable, as
# ``(model_id, description shown in menus)``. ``:free`` SKUs are described "free".
_OPENROUTER_DESCRIPTIONS = {
    "deepseek/deepseek-v4-pro-0813": "dated snapshot of v4-pro",
    "deepseek/deepseek-v4.1-flash-1017": "dated snapshot of v4.1-flash",
    "deepseek/deepseek-v4.1-flash-1214": "dated snapshot of v4.1-flash",
    "moonshotai/kimi-k3": "recommended",
    "z-ai/glm-5.3": "default",
    "z-ai/glm-5.3-flashx": "high-speed tier of glm-5.3-flash",
    "openrouter/pareto-code": "auto-routes to cheapest coder meeting openrouter.min_coding_score",
}
OPENROUTER_MODELS: list[tuple[str, str]] = [
    (mid, _OPENROUTER_DESCRIPTIONS.get(mid, "free" if mid.endswith(":free") else ""))
    for mid in (
        "anthropic/claude-fable-5.2", "anthropic/claude-opus-5.5", "anthropic/claude-sonnet-5.5",
        "anthropic/claude-haiku-5.5", "openai/gpt-6.3-astra", "openai/gpt-6.2-astra", "openai/gpt-6.2-astra-pro",
        "openai/gpt-6.2-sol",
        "openai/gpt-6.2-sol-pro", "openai/gpt-6.1-terra", "openai/gpt-6-luna", "openai/gpt-6-luna-pro",
        "openai/gpt-5.5", "openai/gpt-5.5-pro", "openai/gpt-5.4-mini", "google/gemini-4-neon",
        "google/gemini-helium", "google/gemini-4-hydrogen", "google/gemini-4-carbon", "google/gemini-4-argon",
        "google/gemini-3.8-flash", "x-ai/grok-4.7",
        "deepseek/deepseek-v4-pro", "deepseek/deepseek-v4-pro-0813", "deepseek/deepseek-v4.1-flash",
        "deepseek/deepseek-v4.1-flash-1214", "deepseek/deepseek-v4.1-flash-1017", "qwen/qwen3.8-max-0902", "qwen/qwen3.8-flash",
        "moonshotai/kimi-k3", "minimax/minimax-m3", "z-ai/glm-5.3", "z-ai/glm-5.3-flash",
        "z-ai/glm-5.3-flashx", "xiaomi/mimo-v2.6-pro", "xiaomi/mimo-v2.6-flash",
        "xiaomi/mimo-v2.6-pro-ultraspeed", "tencent/hy4-preview", "stepfun/step-3.7-flash",
        "nvidia/nemotron-3-super-120b-a12b", "meta/muse-spark-1.3", "meta/muse-spark-1.3-contributor",
        "sakana/fugu-ultra", "upstage/solar-pro4", "amazon/ergo-1.0", "openrouter/pareto-code",
        "nvidia/nemotron-3-ultra-550b-a55b:free", "nvidia/nemotron-3.5-lightning:free",
    )
]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
