//! The registry, the toolsets, the tool schemas and the argument checks against Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The first half asks for what the files in `tests/hermes` expect. `test-kit/tools_schema_oracle.py` wrote those
//! answers with the real functions of Hermes. The second half has what a file cannot hold: time, threads and changes.

mod hermes;
mod logged;

use std::{
    collections::{BTreeSet, HashSet},
    error::Error,
    sync::{
        Arc, Barrier, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use ferrmes_tools::{
    CheckFn, CliSource, SchemaContext, SyncToolHandler, ToolDefinitionsCache, ToolOutput,
    ToolRegistration, ToolRegistry, ToolsetDef, ToolsetFacts, ToolsetRequest, ToolsetResolver,
    apply_dynamic_schemas, bundle_non_core_tools, check_tool_args, coerce_tool_args,
    collapse_const_unions, flag_unknown_args, get_all_toolsets, get_tool_definitions, get_toolset,
    get_toolset_info, get_toolset_names, is_known_platform_bundle, parse_cli_toolsets_flag,
    parse_config_string_list, parse_platform_toolsets_value, platform_default_toolset,
    registry::{CHECK_FN_FAILURE_GRACE, CHECK_FN_GRACE_REUSE, CHECK_FN_TTL},
    resolve_local_schema_ref, resolve_toolset, sanitize_property_key, sanitize_tool_schemas,
    saved_toolset_resolver,
    schemas::TOOL_DEFS_CACHE_MAX,
    select_tool_names, session_disabled_toolsets, session_platform_tool_drops, static_toolsets,
    strip_nullable_unions, strip_pattern_and_format, strip_slash_enum,
    toolset_validation::PLATFORMS,
    toolsets::{
        CONFIGURABLE_TOOLSET_KEYS, DEFAULT_OFF_TOOLSETS, HERMES_CORE_TOOLS, LEGACY_TOOLSET_MAP,
        ONESHOT_DISABLED_TOOLSETS, PLATFORM_GATED_TOOLSETS, RETIRED_CORE_BUNDLE_NAMES,
    },
    unrename_tool_args, validate_platform_toolsets, validate_toolset,
};
use hermes::{Outcome, list, matches_hermes, text};
use logged::logged;
use serde_json::{Map, Value, json};
use tracing::Level;

const ARG_COERCION: &str = include_str!("hermes/arg_coercion.json");
const ARG_VALIDATION: &str = include_str!("hermes/arg_validation.json");
const SCHEMA_SANITIZER: &str = include_str!("hermes/schema_sanitizer.json");
const TOOL_SCHEMAS: &str = include_str!("hermes/tool_schemas.json");
const TOOLSETS: &str = include_str!("hermes/toolsets_and_validation.json");

/// Longer than any correct run needs. A test that waits for it has failed.
const NEVER: Duration = Duration::from_secs(20);

// ---------------------------------------------------------------------------
// The cases that Hermes answered
// ---------------------------------------------------------------------------

/// The names of a list, or `None` when the case has none.
fn names(value: &Value) -> Option<Vec<String>> {
    let names = value.as_array()?.iter();
    Some(names.filter_map(Value::as_str).map(str::to_owned).collect())
}

fn name_set<S: FromIterator<String>>(value: &Value) -> S {
    names(value).unwrap_or_default().into_iter().collect()
}

fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    names
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn registration(name: &str, toolset: &str, schema: Value) -> ToolRegistration {
    let handler = SyncToolHandler::new(|_, _| Ok(ToolOutput::Text("{}".to_owned())));
    ToolRegistration::new(name, toolset, schema, Arc::new(handler))
}

/// A tool of a case. One without "plugin" comes from Hermes itself.
fn registration_of(tool: &Value) -> Result<ToolRegistration, Box<dyn Error>> {
    let name = text(tool, "name")?;
    let no_parameters = json!({"type": "object", "properties": {}});
    let schema = json!({
        "name": name,
        "description": tool.get("description").unwrap_or(&tool["name"]),
        "parameters": tool.get("parameters").unwrap_or(&no_parameters),
    });
    let mut registration = registration(name, text(tool, "toolset")?, schema);
    registration.is_builtin = tool["plugin"] != true;
    registration.default_platforms = name_set(&tool["default_platforms"]);
    registration.compat_args = name_set(&tool["compat_args"]);
    registration.self_checked_args = name_set(&tool["self_checked_args"]);
    if let Some(overrides) = tool["overrides"].as_object().cloned() {
        registration.dynamic_schema_overrides = Some(Arc::new(move || Ok(overrides.clone())));
    }
    Ok(registration)
}

/// The things on the computer that a case names. The Python file explains each of them.
fn world(case: &Value) -> Result<(ToolRegistry, ToolsetFacts), Box<dyn Error>> {
    let registry = ToolRegistry::new();
    for tool in list(case, "tools") {
        assert!(registry.register(registration_of(tool)?, false)?);
    }
    for (alias, toolset) in case["aliases"].as_object().into_iter().flatten() {
        registry.register_toolset_alias(alias, toolset.as_str().ok_or("no toolset")?);
    }
    for platform in names(&case["platforms"]).unwrap_or_default() {
        registry.register_platform(platform);
    }
    let facts = ToolsetFacts {
        has_xai_credentials: case["xai"] == true,
        plugin_mcp_servers: name_set(&case["plugin_mcp_servers"]),
        platform_plugins: name_set(&case["platform_plugins"]),
        is_kanban_worker: case["kanban_worker"] == true,
    };
    Ok((registry, facts))
}

fn probe_schema(parameters: &Value) -> Value {
    json!({"name": "probe", "description": "probe", "parameters": parameters})
}

fn coerced(case: &Value) -> Value {
    let schema = probe_schema(&case["parameters"]);
    let (args, log) = logged(Level::INFO, || {
        coerce_tool_args("probe", case["args"].clone(), Some(&schema))
    });
    json!({"args": args, "log": log})
}

/// `tests/agent/test_tool_arg_coercion.py` and `tools/arg_coercion.py::coerce_tool_args`.
#[test]
fn arguments_become_what_the_schema_asks_for() -> Outcome {
    matches_hermes(ARG_COERCION, "coerce_tool_args", |case| Ok(coerced(case)))
}

/// `_schema_accepts_kind` stops at a schema that it has seen. Without that, two branches that lead back to their union
/// double the work at each step, and the turn never ends.
#[test]
fn a_union_that_leads_back_to_itself_does_not_hang_the_turn() -> Outcome {
    let file: Value = serde_json::from_str(ARG_COERCION)?;
    let is_cycle = |case: &&Value| case["about"] == "a cycle with two branches";
    let cycles = list(&file, "coerce_tool_args").iter().filter(is_cycle);
    let cycles: Vec<Value> = cycles.cloned().collect();
    assert_eq!(cycles.len(), 3);
    let (done, answers) = mpsc::channel();
    let expected: Vec<Value> = cycles.iter().map(|case| case["expected"].clone()).collect();
    thread::spawn(move || done.send(cycles.iter().map(coerced).collect::<Vec<_>>()));
    assert_eq!(answers.recv_timeout(NEVER)?, expected);
    Ok(())
}

/// `tests/tools/test_model_tools.py` and `tools/arg_validation.py::check_tool_args`.
#[test]
fn a_call_without_a_required_argument_is_refused_and_unknown_ones_are_named() -> Outcome {
    matches_hermes(ARG_VALIDATION, "check_tool_args", |case| {
        let registry = ToolRegistry::new();
        assert!(registry.register(registration_of(&case["tool"])?, false)?);
        let entry = registry.get_entry(text(&case["tool"], "name")?);
        let check = check_tool_args(entry.as_ref(), &case["args"]);
        let entry = entry.ok_or("the tool is not registered")?;
        Ok(json!({
            "builtin": entry.is_builtin_tool(),
            "refusal": check.refusal,
            "unknown": check.unknown,
            "valid": check.valid,
        }))
    })
}

/// `tools/arg_validation.py::flag_unknown_args`.
#[test]
fn a_result_warns_about_unknown_arguments() -> Outcome {
    matches_hermes(ARG_VALIDATION, "flag_unknown_args", |case| {
        let unknown = names(&case["unknown"]).unwrap_or_default();
        let result = ToolOutput::Text(text(case, "result")?.to_owned());
        let flagged = flag_unknown_args(result, "probe", &unknown, "path, limit");
        Ok(json!(flagged.as_text()))
    })
}

/// `tests/tools/test_schema_sanitizer.py` and `tools/schema_sanitizer.py::sanitize_tool_schemas`.
#[test]
fn schemas_become_ones_that_every_provider_takes() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "sanitize_tool_schemas", |case| {
        let tools = list(case, "tools");
        let (tools, log) = logged(Level::DEBUG, || sanitize_tool_schemas(tools));
        Ok(json!({"tools": tools, "log": log}))
    })
}

/// `tools/schema_sanitizer.py::sanitize_property_key`.
#[test]
fn a_key_gets_only_characters_that_providers_take() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "sanitize_property_key", |case| {
        Ok(json!(sanitize_property_key(text(case, "key")?)))
    })
}

/// `tools/schema_sanitizer.py::resolve_local_schema_ref`.
#[test]
fn a_reference_leads_to_its_definition() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "resolve_local_schema_ref", |case| {
        Ok(resolve_local_schema_ref(&case["schema"], &case["root"]))
    })
}

/// `tools/schema_sanitizer.py::unrename_tool_args`: the tool gets the names of its own schema, not the renamed ones.
#[test]
fn a_tool_gets_its_own_argument_names_back() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "unrename_tool_args", |case| {
        Ok(unrename_tool_args(&case["parameters"], &case["args"]))
    })
}

/// `tools/schema_sanitizer.py::strip_nullable_unions`.
#[test]
fn a_union_with_null_becomes_its_other_branch() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "strip_nullable_unions", |case| {
        let keep_hint = case["keep_hint"] == true;
        Ok(strip_nullable_unions(&case["schema"], keep_hint))
    })
}

/// `tools/schema_sanitizer.py::collapse_const_unions`.
#[test]
fn a_union_of_constants_becomes_an_enum() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "collapse_const_unions", |case| {
        Ok(collapse_const_unions(&case["schema"]))
    })
}

fn stripped(case: &Value, strip: fn(&mut [Value]) -> usize) -> Value {
    let mut tools = list(case, "tools").to_vec();
    let (count, log) = logged(Level::INFO, || strip(&mut tools));
    json!({"tools": tools, "count": count, "log": log})
}

/// `tools/schema_sanitizer.py::strip_pattern_and_format`, after a provider refused the grammar.
#[test]
fn patterns_and_formats_leave_the_schemas() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "strip_pattern_and_format", |case| {
        Ok(stripped(case, strip_pattern_and_format))
    })
}

/// `tools/schema_sanitizer.py::strip_slash_enum`, after xAI refused an enum.
#[test]
fn enums_with_a_slash_leave_the_schemas() -> Outcome {
    matches_hermes(SCHEMA_SANITIZER, "strip_slash_enum", |case| {
        Ok(stripped(case, strip_slash_enum))
    })
}

/// `tools/schemas.py::_apply_dynamic_schemas`: a description names only tools that the session has.
#[test]
fn descriptions_fit_the_tools_of_the_session() -> Outcome {
    matches_hermes(TOOL_SCHEMAS, "apply_dynamic_schemas", |case| {
        let definitions = list(case, "functions").iter();
        let definitions = definitions.map(|tool| json!({"type": "function", "function": tool}));
        let context = SchemaContext {
            code_execution: case["code_execution"].clone(),
            config_version: None,
        };
        let definitions = definitions.collect();
        let (definitions, log) =
            logged(Level::INFO, || apply_dynamic_schemas(definitions, &context));
        let functions: Vec<&Value> = definitions.iter().map(|tool| &tool["function"]).collect();
        Ok(json!({"functions": functions, "log": log}))
    })
}

/// `tools/schemas.py::get_tool_definitions`, with the lines that it prints.
#[test]
fn a_session_gets_the_definitions_of_its_toolsets() -> Outcome {
    matches_hermes(TOOL_SCHEMAS, "get_tool_definitions", |case| {
        let (registry, facts) = world(case)?;
        let (enabled, disabled) = (names(&case["enabled"]), names(&case["disabled"]));
        let request = ToolsetRequest {
            enabled: enabled.as_deref(),
            disabled: disabled.as_deref(),
            is_kanban_worker: facts.is_kanban_worker,
        };
        let mut notes = Vec::new();
        let context = SchemaContext::default();
        let tools = get_tool_definitions(&registry, request, &context, Some(&mut notes));
        Ok(json!({"tools": tools, "notes": notes}))
    })
}

fn definition_json(definition: &ToolsetDef) -> Value {
    let mut fields = json!({
        "description": definition.description,
        "tools": definition.tools,
        "includes": definition.includes,
    });
    if definition.posture {
        fields["posture"] = json!(true);
    }
    if let Some(platforms) = &definition.platforms {
        fields["platforms"] = json!(sorted(platforms.iter().cloned()));
    }
    fields
}

/// The tables of `tools/toolsets.py`, `hermes_cli/platforms.py` and `agent/oneshot_footprint.py`.
#[test]
fn the_tables_are_the_ones_of_hermes() -> Outcome {
    let file: Value = serde_json::from_str(TOOLSETS)?;
    let tables = &file["tables"];
    let toolsets = static_toolsets().iter();
    let toolsets: Map<String, Value> = toolsets
        .map(|(name, definition)| (name.clone(), definition_json(definition)))
        .collect();
    let expected_val = hermes::brand_oracle::apply_json(tables["toolsets"].clone());
    let expected = expected_val.as_object().ok_or("no toolsets")?;
    assert_eq!(&toolsets, expected);
    assert!(toolsets.keys().eq(expected.keys()), "another order");

    assert_eq!(json!(HERMES_CORE_TOOLS.as_slice()), tables["core_tools"]);
    let legacy: Map<String, Value> = LEGACY_TOOLSET_MAP
        .iter()
        .map(|(name, tools)| ((*name).to_owned(), json!(tools)))
        .collect();
    assert_eq!(Value::Object(legacy), tables["legacy_toolsets"]);
    let as_sorted = |names: &[&str]| json!(sorted(names.iter().map(ToString::to_string)));
    assert_eq!(
        as_sorted(&RETIRED_CORE_BUNDLE_NAMES),
        tables["retired_bundles"]
    );
    assert_eq!(
        json!(CONFIGURABLE_TOOLSET_KEYS),
        tables["configurable_toolsets"]
    );
    assert_eq!(as_sorted(&DEFAULT_OFF_TOOLSETS), tables["off_by_default"]);
    let gated: Map<String, Value> = PLATFORM_GATED_TOOLSETS
        .iter()
        .map(|(name, platforms)| ((*name).to_owned(), as_sorted(platforms)))
        .collect();
    assert_eq!(Value::Object(gated), tables["only_on_platforms"]);
    assert_eq!(
        json!(ONESHOT_DISABLED_TOOLSETS),
        tables["disabled_in_one_shots"]
    );
    assert_eq!(json!(PLATFORMS), tables["platforms"]);
    Ok(())
}

/// `TestToolsetAvailability` has no case for the desktop: there, `session_platform_tool_drops` takes nothing away.
#[test]
fn only_the_desktop_keeps_its_own_tools() -> Outcome {
    let file: Value = serde_json::from_str(TOOLSETS)?;
    let dropped = sorted(session_platform_tool_drops("cli", None));
    assert_eq!(json!(dropped), file["tables"]["desktop_tools"]);
    assert!(session_platform_tool_drops("desktop", None).is_empty());
    Ok(())
}

/// `tests/tools/test_toolsets.py` and `tools/toolsets.py`: `get_toolset`, `validate_toolset`, `resolve_toolset`.
#[test]
fn a_toolset_name_leads_to_its_tools() -> Outcome {
    matches_hermes(TOOLSETS, "toolset", |case| {
        let (registry, _) = world(case)?;
        let registry = (case["static"] != true).then_some(&registry);
        let name = text(case, "name")?;
        let definition = get_toolset(name, registry).map(|definition| {
            json!({
                "description": definition.description,
                "tools": definition.tools,
                "includes": definition.includes,
            })
        });
        Ok(json!({
            "definition": definition,
            "is_valid": registry.is_some() && validate_toolset(name, registry),
            "tools": resolve_toolset(name, registry),
        }))
    })
}

/// `tests/tools/test_toolsets.py::TestPluginToolsets` and `get_all_toolsets`, `get_toolset_names`.
#[test]
fn the_toolsets_of_plugins_and_servers_are_listed_too() -> Outcome {
    matches_hermes(TOOLSETS, "all_toolsets", |case| {
        let (registry, _) = world(case)?;
        let others: Map<String, Value> = get_all_toolsets(Some(&registry))
            .into_iter()
            .filter(|(name, definition)| static_toolsets().get(name) != Some(definition))
            .map(|(name, definition)| (name, json!(definition.tools)))
            .collect();
        Ok(json!({"names": get_toolset_names(Some(&registry)), "others": others}))
    })
}

/// `tests/tools/test_toolsets.py::TestGetToolsetInfo::test_composite`.
#[test]
fn a_toolset_that_includes_others_is_composite() -> Outcome {
    let composite = get_toolset_info("debugging", None).ok_or("no toolset debugging")?;
    assert!(composite.is_composite);
    assert!(composite.tool_count > composite.direct_tools.len());
    let plain = get_toolset_info("web", None).ok_or("no toolset web")?;
    assert!(!plain.is_composite);
    assert_eq!(plain.resolved_tools, ["web_extract", "web_search"]);
    Ok(())
}

/// `tools/toolsets.py::bundle_non_core_tools`.
#[test]
fn a_bundle_that_is_off_loses_only_its_own_tools() -> Outcome {
    matches_hermes(TOOLSETS, "bundle_non_core_tools", |case| {
        let (registry, _) = world(case)?;
        let tools = bundle_non_core_tools(text(case, "name")?, Some(&registry));
        Ok(json!(tools))
    })
}

/// `tools/toolsets.py::_select_tool_names`, with the lines that it prints and logs.
#[test]
fn the_toolsets_of_a_session_select_its_tools() -> Outcome {
    matches_hermes(TOOLSETS, "select_tool_names", |case| {
        let (registry, facts) = world(case)?;
        let (enabled, disabled) = (names(&case["enabled"]), names(&case["disabled"]));
        let request = ToolsetRequest {
            enabled: enabled.as_deref(),
            disabled: disabled.as_deref(),
            is_kanban_worker: facts.is_kanban_worker,
        };
        let mut notes = Vec::new();
        let (tools, log) = logged(Level::INFO, || {
            select_tool_names(request, Some(&registry), Some(&mut notes))
        });
        Ok(json!({"tools": sorted(tools), "notes": notes, "log": log}))
    })
}

fn platform_toolsets(case: &Value) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let (registry, facts) = world(case)?;
    let with_servers = case["without_mcp_servers"] != true;
    let resolver = ToolsetResolver::new(&case["config"], &registry, &facts);
    Ok(resolver.platform_toolsets(text(case, "platform")?, with_servers))
}

/// `tests/hermes_cli/test_tools_config.py`, `test_unlisted_toolsets.py`, `test_plugin_toolset_default_platforms.py`,
/// `test_disabled_toolsets_subset_cleanup.py` and `tools/toolsets.py::_get_platform_tools`.
#[test]
fn the_configuration_decides_the_toolsets_of_a_platform() -> Outcome {
    matches_hermes(TOOLSETS, "platform_toolsets", |case| {
        Ok(json!(platform_toolsets(case)?))
    })
}

/// `tests/hermes_cli/test_tools_config.py`, the tests of the log. A platform has its cases only here, because the
/// warning comes once for each platform of a process.
#[test]
fn a_configuration_without_a_valid_toolset_is_logged_once() -> Outcome {
    matches_hermes(TOOLSETS, "platform_warnings", |case| {
        let (toolsets, log) = logged(Level::INFO, || platform_toolsets(case));
        Ok(json!({"toolsets": toolsets?, "log": log}))
    })
}

fn source_of(case: &Value) -> CliSource {
    if case["source"] == "oneshot" {
        CliSource::Oneshot
    } else {
        CliSource::Cli
    }
}

/// `hermes_cli/gateway_session_store.py::_creation_policy` and `cli.py::_build_cli_from_args`.
#[test]
fn the_toolsets_flag_is_split_at_commas() -> Outcome {
    matches_hermes(TOOLSETS, "flag", |case| {
        let values = names(&case["values"]).unwrap_or_default();
        Ok(json!(parse_cli_toolsets_flag(&values, source_of(case))))
    })
}

/// `gateway/session_policy.py::_resolve_toolsets` and the tools that a session starts with. Also
/// `tests/agent/test_oneshot_interactive_surface.py` and `tests/tools/test_connectors_catalog.py`.
#[test]
fn the_toolsets_flag_is_obeyed_or_refused() -> Outcome {
    matches_hermes(TOOLSETS, "cli_toolsets", |case| {
        let (registry, facts) = world(case)?;
        let flag = names(&case["flag"]);
        let resolver = ToolsetResolver::new(&case["config"], &registry, &facts);
        Ok(
            match resolver.cli_toolsets(flag.as_deref(), source_of(case)) {
                Ok(chosen) => json!({
                    "enabled": chosen.enabled_toolsets,
                    "disabled": chosen.disabled_toolsets,
                    "tools": chosen.selected_tools,
                }),
                Err(refusal) => json!({"refusal": refusal.to_string()}),
            },
        )
    })
}

/// `tools/toolsets.py::session_disabled_toolsets`.
#[test]
fn a_session_turns_off_what_its_surface_cannot_show() -> Outcome {
    matches_hermes(TOOLSETS, "session_disabled_toolsets", |case| {
        let disabled = names(&case["disabled"]).unwrap_or_default();
        let is_one_shot = case["oneshot"] == true;
        let platform = text(case, "platform")?;
        Ok(json!(session_disabled_toolsets(
            &disabled,
            platform,
            is_one_shot
        )))
    })
}

/// `hermes_cli/toolset_validation.py::saved_toolset_resolver`.
#[test]
fn a_saved_name_is_valid_before_its_plugin_or_server_is_there() -> Outcome {
    matches_hermes(TOOLSETS, "saved_toolset_resolver", |case| {
        let (registry, facts) = world(case)?;
        let is_valid = saved_toolset_resolver(&case["config"], &registry, &facts);
        let names = names(&case["names"]).unwrap_or_default();
        let answers: Map<String, Value> = names
            .into_iter()
            .map(|name| (name.clone(), json!(is_valid(&name))))
            .collect();
        Ok(Value::Object(answers))
    })
}

/// `hermes_cli/toolset_validation.py::is_known_platform_bundle`, also for each platform that is a plugin of Hermes or
/// was a part of it.
#[test]
fn the_bundle_of_a_known_platform_is_known() -> Outcome {
    matches_hermes(TOOLSETS, "is_known_platform_bundle", |case| {
        let (registry, _) = world(case)?;
        let (platform, name) = (text(case, "platform")?, text(case, "name")?);
        Ok(json!(is_known_platform_bundle(platform, name, &registry)))
    })?;
    let file: Value = serde_json::from_str(TOOLSETS)?;
    let tables = &file["tables"];
    let registry = ToolRegistry::new();
    for key in ["platforms_as_plugins", "platforms_that_left"] {
        for platform in names(&tables[key]).ok_or("no platforms")? {
            let bundle = platform_default_toolset(&platform);
            assert!(
                is_known_platform_bundle(&platform, &bundle, &registry),
                "{bundle}"
            );
        }
    }
    Ok(())
}

/// `tests/hermes_cli/test_toolset_validation.py`.
#[test]
fn a_wrong_toolset_list_is_explained() -> Outcome {
    matches_hermes(TOOLSETS, "validate_platform_toolsets", |case| {
        let (registry, facts) = world(case)?;
        let is_valid = saved_toolset_resolver(&case["config"], &registry, &facts);
        let saved = &case["config"]["platform_toolsets"];
        Ok(json!(validate_platform_toolsets(
            saved, is_valid, &registry
        )))
    })
}

/// `hermes_cli/toolset_validation.py::parse_platform_toolsets_value`: a text can hold a list of Python.
#[test]
fn a_saved_list_can_be_a_text() -> Outcome {
    matches_hermes(TOOLSETS, "parse_platform_toolsets_value", |case| {
        Ok(json!(parse_platform_toolsets_value(&case["value"])))
    })
}

/// `agent/skill_utils.py::parse_config_string_list`.
#[test]
fn the_disabled_toolsets_can_be_a_text() -> Outcome {
    matches_hermes(TOOLSETS, "parse_config_string_list", |case| {
        Ok(json!(parse_config_string_list(&case["value"])))
    })
}

// ---------------------------------------------------------------------------
// The registry
// ---------------------------------------------------------------------------

fn tool(name: &str, toolset: &str) -> ToolRegistration {
    let parameters = json!({"type": "object", "properties": {}});
    let schema = json!({"name": name, "description": name, "parameters": parameters});
    registration(name, toolset, schema)
}

fn checked(
    name: &str,
    toolset: &str,
    check: impl Fn() -> bool + Send + Sync + 'static,
) -> ToolRegistration {
    let mut tool = tool(name, toolset);
    tool.check_fn = Some(Arc::new(check));
    tool
}

fn registry_of(tools: impl IntoIterator<Item = ToolRegistration>) -> Result<ToolRegistry, String> {
    let registry = ToolRegistry::new();
    register_all(&registry, tools)?;
    Ok(registry)
}

fn register_all(
    registry: &ToolRegistry,
    tools: impl IntoIterator<Item = ToolRegistration>,
) -> Result<(), String> {
    for tool in tools {
        let name = tool.name.clone();
        match registry.register(tool, false) {
            Ok(true) => {}
            Ok(false) => return Err(format!("{name} is taken")),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

fn definition_names(definitions: &[Value]) -> Vec<&str> {
    let names = definitions.iter();
    names
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect()
}

/// The names of the tools whose checks pass, sorted.
fn passing(registry: &ToolRegistry, names: &[&str]) -> Vec<String> {
    let names: HashSet<String> = names.iter().map(ToString::to_string).collect();
    let definitions = registry.get_definitions(&names, true);
    definition_names(&definitions)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// `tests/tools/test_registry.py::test_register_rejects_non_dict_parameters` and `test_register_rejects_non_dict_schema`.
#[test]
fn a_schema_that_is_no_object_is_refused() -> Outcome {
    let registry = ToolRegistry::new();
    let schema = json!({"name": "bad", "description": "x", "parameters": ["not", "an", "object"]});
    let refusal = registry.register(registration("bad", "core", schema), false);
    assert_eq!(
        refusal.map_err(|error| error.to_string()),
        Err(
            "Tool 'bad': schema['parameters'] must be an object (JSON Schema dict), got list"
                .to_owned()
        )
    );
    let refusal = registry.register(registration("bad2", "core", Value::Null), false);
    assert_eq!(
        refusal.map_err(|error| error.to_string()),
        Err("Tool 'bad2': schema must be a dict, got NoneType".to_owned())
    );
    assert_eq!(registry.get_all_tool_names(), [""; 0]);

    // A tool that takes no arguments can leave its parameters out.
    let schema = json!({"name": "noargs", "description": "x"});
    assert!(registry.register(registration("noargs", "core", schema), false)?);
    assert!(registry.get_entry("noargs").is_some());
    Ok(())
}

/// `tools/registry.py::ToolRegistry.register`: a tool of another toolset cannot take a name, unless it says so.
#[test]
fn a_tool_does_not_take_the_name_of_another_toolset() -> Outcome {
    let registry = registry_of([tool("read_file", "file")])?;
    let before = registry.generation();
    let (accepted, log) = logged(Level::INFO, || {
        registry.register(tool("read_file", "imposter"), false)
    });
    assert!(!accepted?);
    assert_eq!(
        log,
        [json!([
            "ERROR",
            "tools.registry",
            "Tool registration REJECTED: 'read_file' (toolset 'imposter') would shadow existing tool from toolset \
             'file'. Pass override=True to register() if the replacement is intentional, or deregister the existing \
             tool first."
        ])]
    );
    assert_eq!(registry.generation(), before);
    assert_eq!(
        registry.get_toolset_for_tool("read_file").as_deref(),
        Some("file")
    );

    assert!(registry.register(tool("read_file", "imposter"), true)?);
    assert_eq!(
        registry.get_toolset_for_tool("read_file").as_deref(),
        Some("imposter")
    );
    Ok(())
}

/// `tests/tools/test_registry.py::test_cross_mcp_toolsets_do_not_overwrite_atomically`.
#[test]
fn of_two_servers_that_register_one_name_at_once_only_one_gets_it() {
    let registry = ToolRegistry::new();
    let start = Barrier::new(2);
    let register = |toolset: &str| {
        start.wait();
        registry.register(tool("mcp__foo_bar__search", toolset), false)
    };
    let accepted = thread::scope(|scope| {
        let dash = scope.spawn(|| register("mcp-foo-bar"));
        let underscore = scope.spawn(|| register("mcp-foo_bar"));
        [dash.join().ok(), underscore.join().ok()]
    });
    let owner = registry.get_toolset_for_tool("mcp__foo_bar__search");
    match accepted {
        [Some(Ok(true)), Some(Ok(false))] => assert_eq!(owner.as_deref(), Some("mcp-foo-bar")),
        [Some(Ok(false)), Some(Ok(true))] => assert_eq!(owner.as_deref(), Some("mcp-foo_bar")),
        others => panic!("not exactly one owner: {others:?}"),
    }
}

/// `tests/tools/test_registry.py::TestToolsetAvailability` and `TestCheckFnExceptionHandling`. A check that panics
/// stands for one that raises.
#[test]
fn a_toolset_is_available_when_its_check_says_so() -> Outcome {
    let registry = registry_of([
        tool("t1", "free"),
        checked("t2", "locked", || false),
        checked("t3", "works", || true),
        checked("t4", "crashes", || panic!("boom")),
    ])?;
    assert!(registry.is_toolset_available("free"));
    assert!(!registry.is_toolset_available("locked"));
    assert!(!registry.is_toolset_available("crashes"));
    let (available, unavailable) = registry.check_tool_availability();
    assert_eq!(available, ["free", "works"]);
    let unavailable: Vec<&str> = unavailable.iter().map(|toolset| &*toolset.name).collect();
    assert_eq!(unavailable, ["crashes", "locked"]);
    Ok(())
}

/// `tests/tools/test_registry.py::TestToolsetAvailabilityAggregation`.
#[test]
fn one_tool_that_passes_makes_a_mixed_toolset_available() -> Outcome {
    let registry = registry_of([
        checked("read_terminal", "terminal", || false),
        checked("terminal", "terminal", || true),
        tool("process", "terminal"),
    ])?;
    let (available, unavailable) = registry.check_tool_availability();
    assert_eq!((available.len(), unavailable.len()), (1, 0));
    assert!(registry.is_toolset_available("terminal"));
    assert!(registry.get_available_toolsets()["terminal"].available);
    assert_eq!(
        registry.check_toolset_requirements().get("terminal"),
        Some(&true)
    );

    let registry = registry_of([
        checked("read_terminal", "terminal", || false),
        checked("terminal", "terminal", || false),
    ])?;
    let (available, unavailable) = registry.check_tool_availability();
    assert_eq!(available, [""; 0]);
    assert_eq!(unavailable[0].name, "terminal");
    assert_eq!(unavailable[0].tools, ["read_terminal", "terminal"]);
    Ok(())
}

/// `tests/tools/test_registry.py::test_toolset_requirements_drop_check_of_deregistered_tool`, and `_unique_env` of
/// `tools/registry.py`.
#[test]
fn the_requirements_of_a_toolset_forget_a_tool_that_left() -> Outcome {
    let mut gated = checked("gated", "mixed", || false);
    gated.requires_env = vec!["B_KEY".to_owned(), "A_KEY".to_owned()];
    let mut plain = tool("plain", "mixed");
    plain.requires_env = vec!["A_KEY".to_owned(), "C_KEY".to_owned()];
    let registry = registry_of([gated, plain])?;
    let keys = ["B_KEY", "A_KEY", "C_KEY"];
    assert_eq!(registry.get_toolset_requirements()["mixed"].env_vars, keys);
    assert_eq!(
        registry.get_available_toolsets()["mixed"].requirements,
        keys
    );
    let has_check = |registry: &ToolRegistry| {
        registry.get_toolset_requirements()["mixed"]
            .check_fn
            .is_some()
    };
    assert!(has_check(&registry));
    assert!(registry.deregister("gated"));
    assert!(!has_check(&registry));
    assert_eq!(
        registry.get_toolset_requirements()["mixed"].tools,
        ["plain"]
    );
    Ok(())
}

/// `tests/tools/test_registry.py::TestThreadSafety`. The registry changes while a check runs. A lock held during the
/// check would stop the change, and the check would never answer.
#[test]
fn the_registry_can_change_while_a_check_runs() -> Outcome {
    let registry = Arc::new(registry_of([tool("beta", "plain")])?);
    let shared = Arc::downgrade(&registry);
    let change = move || {
        let Some(registry) = shared.upgrade() else {
            return false;
        };
        registry.deregister("beta") && registry.register(tool("gamma", "new"), false) == Ok(true)
    };
    register_all(&registry, [checked("alpha", "gated", change)])?;

    let toolsets = registry.get_available_toolsets();
    assert!(toolsets["gated"].available);
    // The answer is about the tools from before the change.
    let toolsets: Vec<&String> = toolsets.keys().collect();
    assert_eq!(toolsets, ["plain", "gated"]);
    assert_eq!(registry.get_all_tool_names(), ["alpha", "gamma"]);
    Ok(())
}

/// `tools/registry.py::ToolRegistry.register_toolset_alias` and `deregister`.
#[test]
fn an_alias_leaves_with_the_last_tool_of_its_toolset() -> Outcome {
    let registry = registry_of([tool("a", "mcp-one"), tool("b", "mcp-one")])?;
    registry.register_toolset_alias("one", "mcp-one");
    assert!(registry.deregister("a"));
    assert_eq!(
        registry.get_toolset_alias_target("one").as_deref(),
        Some("mcp-one")
    );
    assert!(registry.deregister("b"));
    assert_eq!(registry.get_toolset_alias_target("one"), None);
    Ok(())
}

/// `tests/tools/test_toolsets.py::TestRegistryOwnedToolsets` and `TestResolveToolsetMemo`: a change of the registry
/// is there in the next answer.
#[test]
fn a_toolset_follows_the_registry() -> Outcome {
    let registry = registry_of([tool("live_tool", "live-toolset")])?;
    assert!(validate_toolset("live-toolset", Some(&registry)));
    assert_eq!(
        resolve_toolset("live-toolset", Some(&registry)),
        ["live_tool"]
    );
    register_all(&registry, [tool("another", "live-toolset")])?;
    assert_eq!(
        resolve_toolset("live-toolset", Some(&registry)),
        ["another", "live_tool"]
    );
    assert!(registry.deregister("another"));
    assert!(registry.deregister("live_tool"));
    assert!(!validate_toolset("live-toolset", Some(&registry)));
    Ok(())
}

// ---------------------------------------------------------------------------
// The checks of the tools: how long a verdict holds, and what happens when none comes
// ---------------------------------------------------------------------------

/// A server that can go away and come back, with a clock that only the test moves. `mail` is its tool, and `anchor` is
/// a tool that always works. This is the fixture of `tests/tools/test_tool_defs_memo_availability.py`.
struct Mail {
    registry: ToolRegistry,
    state: Arc<MailState>,
    cache: ToolDefinitionsCache,
}

struct MailState {
    start: Instant,
    now_ms: AtomicU64,
    is_up: AtomicBool,
    probes: AtomicUsize,
    /// How long the check of the server takes on the clock.
    probe_ms: AtomicU64,
}

impl Mail {
    fn new(is_up: bool) -> Result<Self, String> {
        let state = Arc::new(MailState {
            start: Instant::now(),
            now_ms: AtomicU64::new(0),
            is_up: AtomicBool::new(is_up),
            probes: AtomicUsize::new(0),
            probe_ms: AtomicU64::new(0),
        });
        let clock = Arc::clone(&state);
        let registry = ToolRegistry::with_clock(Arc::new(move || {
            clock.start + Duration::from_millis(clock.now_ms.load(Ordering::SeqCst))
        }));
        let server = Arc::clone(&state);
        let check = move || {
            server.probes.fetch_add(1, Ordering::SeqCst);
            let took = server.probe_ms.load(Ordering::SeqCst);
            server.now_ms.fetch_add(took, Ordering::SeqCst);
            server.is_up.load(Ordering::SeqCst)
        };
        register_all(
            &registry,
            [
                checked("mail", "mcp-mail", check),
                checked("anchor", "mcp-anchor", || true),
            ],
        )?;
        Ok(Self {
            registry,
            state,
            cache: ToolDefinitionsCache::new(),
        })
    }

    fn set_up(&self, is_up: bool) {
        self.state.is_up.store(is_up, Ordering::SeqCst);
    }

    /// Moves the clock to `ms` after the start of the test.
    fn at(&self, ms: u64) {
        self.state.now_ms.store(ms, Ordering::SeqCst);
    }

    fn wait(&self, ms: u64) {
        self.state.now_ms.fetch_add(ms, Ordering::SeqCst);
    }

    fn probes(&self) -> usize {
        self.state.probes.load(Ordering::SeqCst)
    }

    /// The tools of the next turn, from the cache that a session asks on every turn.
    fn tools(&self) -> Vec<String> {
        self.tools_of(&["mcp-mail", "mcp-anchor"])
    }

    fn tools_of(&self, toolsets: &[&str]) -> Vec<String> {
        let toolsets: Vec<String> = toolsets.iter().map(ToString::to_string).collect();
        let context = SchemaContext::default();
        let definitions =
            self.cache
                .get_or_compute(&self.registry, enabled_only(&toolsets), &context);
        definition_names(&definitions)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }
}

fn enabled_only(toolsets: &[String]) -> ToolsetRequest<'_> {
    ToolsetRequest {
        enabled: Some(toolsets),
        ..ToolsetRequest::default()
    }
}

fn ms(duration: Duration) -> Result<u64, Box<dyn Error>> {
    Ok(u64::try_from(duration.as_millis())?)
}

/// `_CHECK_FN_TTL_SECONDS`, `_CHECK_FN_FAILURE_GRACE_SECONDS`, `_CHECK_FN_GRACE_REUSE_SECONDS`.
#[test]
fn verdicts_hold_as_long_as_in_hermes() {
    let seconds = Duration::from_secs;
    assert_eq!(CHECK_FN_TTL, seconds(30));
    assert_eq!(CHECK_FN_FAILURE_GRACE, seconds(60));
    assert_eq!(CHECK_FN_GRACE_REUSE, seconds(5));
}

/// `test_reporter_reproducer_explicit_invalidation_reaches_quiet_memo`.
#[test]
fn an_invalidation_reaches_the_cached_definitions() -> Outcome {
    let mail = Mail::new(false)?;
    assert_eq!(mail.tools_of(&["mcp-mail"]), [""; 0]);
    mail.set_up(true);
    assert_eq!(mail.tools_of(&["mcp-mail"]), [""; 0]);
    mail.registry.invalidate_check_fn_cache();
    assert_eq!(mail.tools_of(&["mcp-mail"]), ["mail"]);
    assert!(mail.registry.deregister("mail"));
    assert_eq!(mail.tools_of(&["mcp-mail"]), [""; 0]);
    Ok(())
}

/// `test_false_to_true_recovers_on_natural_ttl_expiry` and `test_restricted_toolset_never_gains_the_recovered_tool`.
#[test]
fn a_server_that_comes_back_is_seen_when_its_verdict_ends() -> Outcome {
    let mail = Mail::new(false)?;
    assert_eq!(mail.tools(), ["anchor"]);
    mail.set_up(true);
    mail.at(ms(CHECK_FN_TTL)? - 1);
    assert_eq!(mail.tools(), ["anchor"]);
    mail.at(ms(CHECK_FN_TTL)?);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    assert_eq!(mail.tools_of(&["mcp-anchor"]), ["anchor"]);
    Ok(())
}

/// `test_memo_hits_within_verdict_ttl`.
#[test]
fn a_verdict_is_asked_for_once_in_its_time() -> Outcome {
    let mail = Mail::new(false)?;
    for _ in 0..5 {
        assert_eq!(mail.tools(), ["anchor"]);
        mail.wait(5_000);
    }
    assert_eq!(mail.probes(), 1);
    mail.wait(ms(CHECK_FN_TTL)?);
    mail.tools();
    mail.tools();
    assert_eq!(mail.probes(), 2);
    Ok(())
}

/// `test_true_to_false_respects_ttl_then_failure_grace`.
#[test]
fn a_server_that_goes_away_keeps_its_tool_for_the_grace_time() -> Outcome {
    let mail = Mail::new(true)?;
    let (ttl, grace) = (ms(CHECK_FN_TTL)?, ms(CHECK_FN_FAILURE_GRACE)?);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    mail.set_up(false);
    mail.at(ttl - 1);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    assert_eq!(mail.probes(), 1);

    mail.at(ttl + 1_000);
    let (tools, log) = logged(Level::INFO, || mail.tools());
    assert_eq!(tools, ["anchor", "mail"]);
    assert_eq!(
        log,
        [json!([
            "WARNING",
            "tools.registry",
            "check_fn mail failed (returned False) within 60s of last success; treating as transient and keeping \
             tool(s) available"
        ])]
    );
    mail.wait(1_000);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    assert_eq!(mail.probes(), 2);

    mail.at(grace + 1_000);
    let (tools, log) = logged(Level::INFO, || mail.tools());
    assert_eq!(tools, ["anchor"]);
    assert_eq!(
        log,
        [json!([
            "INFO",
            "tools.registry",
            "check_fn mail returned False; dependent tools will be unavailable this turn"
        ])]
    );
    Ok(())
}

/// `test_grace_verdict_reuse_bounds_failing_probes_and_ends_with_the_grace`.
#[test]
fn a_check_that_fails_in_the_grace_time_runs_every_five_seconds() -> Outcome {
    let mail = Mail::new(true)?;
    let (ttl, grace) = (ms(CHECK_FN_TTL)?, ms(CHECK_FN_FAILURE_GRACE)?);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    mail.set_up(false);
    mail.at(ttl + 1_000);
    let before = mail.probes();
    for _ in 0..15 {
        assert_eq!(mail.tools(), ["anchor", "mail"]);
        mail.wait(500);
    }
    assert_eq!(mail.probes() - before, 2);

    mail.at(grace - 1_000);
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    mail.at(grace + 500);
    assert_eq!(mail.tools(), ["anchor"]);
    Ok(())
}

/// `test_grace_reuse_window_starts_when_a_slow_failing_probe_returns`.
#[test]
fn a_slow_check_that_fails_does_not_run_on_every_turn() -> Outcome {
    let mail = Mail::new(true)?;
    assert_eq!(mail.tools(), ["anchor", "mail"]);
    mail.set_up(false);
    mail.state.probe_ms.store(5_100, Ordering::SeqCst);
    mail.at(ms(CHECK_FN_TTL)? + 1_000);
    let before = mail.probes();
    for _ in 0..3 {
        assert_eq!(mail.tools(), ["anchor", "mail"]);
        mail.wait(500);
    }
    assert_eq!(mail.probes() - before, 1);
    Ok(())
}

/// `tools/registry.py::get_cached_check_fn_result`, for displays that must not wait for a check.
#[test]
fn a_look_at_a_verdict_never_runs_the_check() -> Outcome {
    let mail = Mail::new(true)?;
    let check = mail
        .registry
        .get_entry("mail")
        .and_then(|entry| entry.check_fn);
    let check = check.ok_or("no check")?;
    assert_eq!(mail.registry.get_cached_check_fn_result(&check), None);
    assert_eq!(mail.probes(), 0);
    mail.tools();
    assert_eq!(mail.registry.get_cached_check_fn_result(&check), Some(true));
    mail.at(ms(CHECK_FN_TTL)?);
    assert_eq!(mail.registry.get_cached_check_fn_result(&check), None);
    assert_eq!(mail.probes(), 1);
    Ok(())
}

/// `tests/tools/test_toolsets.py::test_importing_toolsets_gives_the_registry_the_core_tool_names`, seen in the line of
/// `_check_fn_verdict` that names the core tools which a session loses.
#[test]
fn every_core_tool_that_a_session_loses_is_named() -> Outcome {
    let file: Value = serde_json::from_str(TOOLSETS)?;
    let core = names(&file["tables"]["core_tools"]).ok_or("no core tools")?;
    let mail = Mail::new(true)?;
    let shared = mail
        .registry
        .get_entry("mail")
        .and_then(|entry| entry.check_fn);
    let shared: CheckFn = shared.ok_or("no check")?;
    for name in &core {
        let mut tool = tool(name, "core");
        tool.check_fn = Some(Arc::clone(&shared));
        assert!(mail.registry.register(tool, false)?);
    }
    let names: HashSet<String> = HashSet::from(["mail".to_owned()]);
    assert_eq!(mail.registry.get_definitions(&names, true).len(), 1);

    mail.set_up(false);
    mail.at(ms(CHECK_FN_FAILURE_GRACE)?);
    let (definitions, log) = logged(Level::INFO, || mail.registry.get_definitions(&names, true));
    assert_eq!(definition_names(&definitions), [""; 0]);
    let lost = sorted(core).join(", ");
    assert_eq!(
        log,
        [json!([
            "WARNING",
            "tools.registry",
            format!(
                "check_fn mail returned False; previously available core tool(s) {lost} dropped (non-deferrable, so \
                 not searchable either); dependent tools will be unavailable this turn"
            )
        ])]
    );
    Ok(())
}

/// A door that a check waits at, so that a test decides when the check ends.
#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn open(&self) {
        *self.is_open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.opened.notify_all();
    }

    fn wait(&self) {
        let is_open = self.is_open.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.opened.wait_while(is_open, |is_open| !*is_open));
    }
}

/// Opens the gate also when the test fails, so that no thread stays behind.
struct OpenAtEnd(Arc<Gate>);

impl Drop for OpenAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

fn with_probe_timeout(registry: &ToolRegistry, probe_timeout: Duration) {
    registry.set_check_fn_timing(
        CHECK_FN_TTL,
        CHECK_FN_FAILURE_GRACE,
        CHECK_FN_GRACE_REUSE,
        probe_timeout,
    );
}

/// `test_check_fn_probe_timeout.py::test_a_wedged_check_fn_drops_only_its_tool_and_is_not_restarted`.
#[test]
fn a_check_that_hangs_drops_only_its_tool_and_runs_once() -> Outcome {
    let gate = Arc::new(Gate::default());
    let at_end = OpenAtEnd(Arc::clone(&gate));
    let (entered, entries) = mpsc::channel();
    let hanging = Arc::clone(&gate);
    let entered_cached = entered.clone();
    let cached = checked("wedged", "probe", move || {
        entered_cached.send("wedged").is_ok() && {
            hanging.wait();
            true
        }
    });
    let hanging = Arc::clone(&gate);
    let mut uncached = checked("uncached_wedged", "probe", move || {
        entered.send("uncached_wedged").is_ok() && {
            hanging.wait();
            true
        }
    });
    uncached.no_cache_check = true;
    let registry = registry_of([cached, uncached, tool("fine", "probe")])?;
    with_probe_timeout(&registry, Duration::from_millis(200));
    let every = ["wedged", "uncached_wedged", "fine"];

    // Two builds at once share the thread of the check that hangs.
    let start = Barrier::new(2);
    let build = || {
        start.wait();
        passing(&registry, &["wedged", "fine"])
    };
    let builds = thread::scope(|scope| {
        let (one, other) = (scope.spawn(build), scope.spawn(build));
        [one.join().ok(), other.join().ok()]
    });
    let fine = Some(vec!["fine".to_owned()]);
    assert_eq!(builds, [fine.clone(), fine]);
    assert_eq!(entries.try_iter().collect::<Vec<_>>(), ["wedged"]);

    // After an invalidation the check has no verdict, but it still hangs. It gets no second thread.
    registry.invalidate_check_fn_cache();
    let (tools, log) = logged(Level::INFO, || passing(&registry, &every));
    assert_eq!(tools, ["fine"]);
    assert_eq!(
        log,
        [
            json!([
                "WARNING",
                "tools.registry",
                "check_fn uncached_wedged did not answer within 0s; dependent tools will be unavailable this turn"
            ]),
            json!([
                "WARNING",
                "tools.registry",
                "check_fn wedged is still not answering; dependent tools will be unavailable this turn"
            ]),
        ]
    );
    registry.invalidate_check_fn_cache();
    assert_eq!(passing(&registry, &every), ["fine"]);
    assert_eq!(entries.try_iter().collect::<Vec<_>>(), ["uncached_wedged"]);

    // Once a check answers, the next one asks it again. The end of its thread is not visible here, so this waits
    // for the first run after it.
    drop(at_end);
    let deadline = Instant::now() + NEVER;
    loop {
        registry.invalidate_check_fn_cache();
        if passing(&registry, &every) == ["fine", "uncached_wedged", "wedged"] {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err("the checks stay parked after they answered".into());
        }
        thread::yield_now();
    }
}

/// `test_check_fn_probe_timeout.py::test_an_uncached_check_answers_for_its_own_caller_while_another_runs`.
#[test]
fn an_uncached_check_does_not_take_the_answer_of_another_caller() -> Outcome {
    let gate = Arc::new(Gate::default());
    let at_end = OpenAtEnd(Arc::clone(&gate));
    let (entered, entries) = mpsc::channel();
    let runs = AtomicUsize::new(0);
    let mut kanban = checked("kanban_probe", "probe", move || {
        let is_first = runs.fetch_add(1, Ordering::SeqCst) == 0;
        if is_first && entered.send(()).is_ok() {
            gate.wait();
        }
        is_first
    });
    kanban.no_cache_check = true;
    let registry = registry_of([kanban])?;
    with_probe_timeout(&registry, NEVER);
    thread::scope(|scope| {
        let parent = scope.spawn(|| passing(&registry, &["kanban_probe"]));
        entries.recv_timeout(NEVER)?;
        assert_eq!(passing(&registry, &["kanban_probe"]), [""; 0]);
        drop(at_end);
        assert_eq!(parent.join().ok(), Some(vec!["kanban_probe".to_owned()]));
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// The cache of the definitions
// ---------------------------------------------------------------------------

/// A registry with a tool whose check runs for each list that is not cached.
fn counted() -> Result<(ToolRegistry, Arc<AtomicUsize>), String> {
    let builds = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&builds);
    let mut counter = checked("counter", "probe", move || {
        count.fetch_add(1, Ordering::SeqCst);
        true
    });
    counter.no_cache_check = true;
    let registry = registry_of([counter, tool("execute_code", "code_execution")])?;
    Ok((registry, builds))
}

/// A choice of toolsets that no other index has. The second name is no toolset.
fn choice(index: usize) -> [String; 2] {
    ["probe".to_owned(), format!("fake_toolset_{index}")]
}

/// `test_get_tool_definitions_cache_isolation.py::test_cache_bounded_by_eviction` and
/// `test_concurrent_capacity_misses_evict_atomically`.
#[test]
fn a_full_cache_loses_its_oldest_list() -> Outcome {
    let (registry, builds) = counted()?;
    let cache = ToolDefinitionsCache::new();
    let context = SchemaContext::default();
    let ask = |index: usize| {
        let list = cache.get_or_compute(&registry, enabled_only(&choice(index)), &context);
        assert_eq!(list.len(), 1);
        builds.load(Ordering::SeqCst)
    };
    for index in 0..TOOL_DEFS_CACHE_MAX {
        assert_eq!(ask(index), index + 1);
    }
    let start = Barrier::new(2);
    thread::scope(|scope| {
        for index in [100, 101] {
            let (start, ask) = (&start, &ask);
            scope.spawn(move || {
                start.wait();
                ask(index)
            });
        }
    });
    let full = TOOL_DEFS_CACHE_MAX + 2;
    assert_eq!(builds.load(Ordering::SeqCst), full);
    for index in (2..TOOL_DEFS_CACHE_MAX).chain([100, 101]) {
        assert_eq!(ask(index), full, "{index} is no longer there");
    }
    assert_eq!(ask(0), full + 1);
    assert_eq!(ask(1), full + 2);
    Ok(())
}

/// `tools/schemas.py::_tool_defs_cache_key`: all that can change the list asks for a new one.
#[test]
fn a_cached_list_ends_with_what_it_was_made_of() -> Outcome {
    let (registry, builds) = counted()?;
    let cache = ToolDefinitionsCache::new();
    let enabled = ["probe", "code_execution"].map(str::to_owned);
    let reversed = ["code_execution", "probe"].map(str::to_owned);
    let disabled = ["web".to_owned()];
    let context = SchemaContext::default();
    let is_new = |request: ToolsetRequest<'_>, context: &SchemaContext| {
        let before = builds.load(Ordering::SeqCst);
        let list = cache.get_or_compute(&registry, request, context);
        assert_ne!(definition_names(&list), [""; 0]);
        builds.load(Ordering::SeqCst) > before
    };
    assert!(is_new(enabled_only(&enabled), &context));
    assert!(!is_new(enabled_only(&enabled), &context));
    // The names are sets in the key.
    assert!(!is_new(enabled_only(&reversed), &context));
    let nothing_disabled = ToolsetRequest {
        disabled: Some(&[]),
        ..enabled_only(&enabled)
    };
    assert!(!is_new(nothing_disabled, &context));

    assert!(is_new(ToolsetRequest::default(), &context));
    let some_disabled = ToolsetRequest {
        disabled: Some(&disabled),
        ..enabled_only(&enabled)
    };
    assert!(is_new(some_disabled, &context));
    let kanban = ToolsetRequest {
        is_kanban_worker: true,
        ..enabled_only(&enabled)
    };
    assert!(is_new(kanban, &context));
    let another_file = SchemaContext {
        config_version: Some("another".to_owned()),
        ..SchemaContext::default()
    };
    assert!(is_new(enabled_only(&enabled), &another_file));
    let strict = SchemaContext {
        code_execution: json!({"mode": "strict"}),
        ..SchemaContext::default()
    };
    assert!(is_new(enabled_only(&enabled), &strict));

    registry.invalidate_check_fn_cache();
    assert!(is_new(enabled_only(&enabled), &context));
    register_all(&registry, [tool("late", "probe")])?;
    assert!(is_new(enabled_only(&enabled), &context));
    cache.clear();
    assert!(is_new(enabled_only(&enabled), &context));
    Ok(())
}
