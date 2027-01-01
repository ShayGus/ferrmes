//! Reads `config.yaml` and `.env` for the gateway and all chat apps, following Hermes Agent v1.0.8.
//!
//! - `.env` parsing follows `python-dotenv` 1.2.4 (`hermes_cli/dotenv_parser.py`).
//! - `${NAME}` and `${env:NAME}` expansion follows `_env_expand_match` in `hermes_cli/config.py`,
//!   including the two `hermes_cli.config` warnings for unset `${env:NAME}` and non-env sources.
//! - Administrator overlays follow `hermes_cli/managed_scope.py` and `hermes_cli/config_model_section.py`.
//! - Live settings recovery follows the three readers of Hermes:
//!   `_load_config_impl` (`LiveSettings::read`), `load_user_config_effective` (`LiveSettings::read_anew`),
//!   and `load_user_config_raw_last_good` (`LiveSettings::read_for_skills`).

mod dotenv;
mod expand;
mod live;
mod managed;
mod profile;
mod python;

pub use dotenv::{
    Assignment, Environment, env_values, literal_env_values, parse_assignments, publication_target,
    tidy_env_file,
};
pub use expand::{expand_json, expand_texts, expand_variables};
pub use live::{
    LiveSettings, Mistake, Version, is_ignored, newest_good_copy, settings_alone, settings_in,
    version,
};
pub use managed::{
    apply_managed_overlay, file_backend, managed_config, managed_dir, merged_section,
    normalize_root_model_keys, overlay_json, owner_of_setting, promote_bare_models,
    read_managed_config, reset_managed_warning,
};
pub use profile::{read_optional_utf8, warn_unusable_yaml, yaml_layers};
pub use python::{PythonError, SettingsError, os_error, os_error_class, os_error_text, utf8_error};
