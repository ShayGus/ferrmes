//! The loggers of Hermes. The log file shows the name in front of each line, and drops a line below a warning whose name
//! is none of Hermes.

pub(crate) const TOOL: &str = "tools.terminal_tool";
pub(crate) const ENVIRONMENT: &str = "terminal_backends.environment";
pub(crate) const LOCAL: &str = "terminal_backends.local";
pub(crate) const PROCESSES: &str = "terminal_backends.process_registry";
pub(crate) const RESULT: &str = "tools.terminal_tool_result";
pub(crate) const PASSTHROUGH: &str = "terminal_backends.env_passthrough";
pub(crate) const SETTINGS: &str = "hermes_cli.terminal_env";
