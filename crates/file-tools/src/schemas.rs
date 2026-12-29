//! What a model reads about the file tools. The texts are the ones of Hermes (`tools/builtin/files/tool.py`, MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use serde_json::{Map, Value};

use crate::settings::FileToolSettings;

static SCHEMAS: LazyLock<Value> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "the file is a part of the program, and a test reads it"
    )]
    serde_json::from_str(include_str!("schemas.json")).expect("valid JSON")
});

pub(crate) fn of(tool: &str) -> Value {
    SCHEMAS[tool].clone()
}

/// `_patch_schema_overrides`: the models of `OpenAI` know the format `V4A` from their training, so only they read about it.
pub(crate) fn patch_overrides(settings: &FileToolSettings) -> Map<String, Value> {
    if !is_from_openai(settings) {
        return Map::new();
    }
    SCHEMAS["patch_v4a"]
        .as_object()
        .cloned()
        .unwrap_or_default()
}

/// `_is_openai_family_main`. A provider that has models of many makers says the maker in the name of the model.
fn is_from_openai(settings: &FileToolSettings) -> bool {
    let [provider, model] =
        [&settings.provider, &settings.model].map(|name| name.trim().to_lowercase());
    let name = model
        .split_once('/')
        .map_or(model.as_str(), |(_, name)| name);
    [
        "openai",
        "openai-chat",
        "openai-codex",
        "azure-openai",
        "codex",
    ]
    .contains(&provider.as_str())
        || ["gpt-", "gpt.", "chatgpt", "codex", "o1", "o3", "o4", "o5"]
            .iter()
            .any(|start| name.starts_with(start))
        || model.contains("openai/")
}
