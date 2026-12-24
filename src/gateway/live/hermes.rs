//! The installed Hermes says what it is, before ferrmes becomes its gateway.

use std::{
    ffi::OsString,
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::ExitStatus,
    sync::OnceLock,
};

use ferrmes_agent::launch;
use ferrmes_objects::{Args, Error, Names, Native};
use ferrmes_stdlib::sys;
use sha2::{Digest, Sha256};

use super::GatewayProblem;
use crate::gateway::program::SUMS;

/// The first module that is different from the one of Hermes v1.0.8. The Python program sends the question, and then it
/// ends.
static DIFFERENT: OnceLock<String> = OnceLock::new();

pub(super) const NAMES: Names = &[(
    "ferrmes:takes",
    Native::Function(|args, _| Box::pin(async move { takes(&args).map(Into::into) })),
)];

/// Whether ferrmes can be the gateway of this Hermes. If yes, it gets the values that only Python knows.
fn takes(args: &Args) -> Result<bool, Error> {
    let home = PathBuf::from(args.text(0, "home")?);
    if let Some(module) = different_module(&home) {
        DIFFERENT.set(module.to_owned()).ok();
        return Ok(false);
    }
    for name in ["path", "executable"] {
        sys::set(name, args.need(1, name)?.clone());
    }
    Ok(true)
}

fn different_module(home: &Path) -> Option<&'static str> {
    let modules = SUMS.lines().filter_map(|line| line.split_once('\t'));
    modules
        .filter(|(module, sum)| {
            let path = home.join(module.replace('.', "/"));
            let text = fs::read(path.with_extension("py"));
            let text = text.or_else(|_| fs::read(path.join("__init__.py")));
            !text.is_ok_and(|text| hex(&text).starts_with(sum))
        })
        .map(|(module, _)| module)
        .next()
}

fn hex(text: &[u8]) -> String {
    Sha256::digest(text)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Gives this process to the gateway of Hermes when Hermes is not v1.0.8. Else `end` is the end of the command.
pub(super) fn or_own_gateway(
    end: ExitStatus,
    arguments: Vec<OsString>,
) -> Result<ExitStatus, GatewayProblem> {
    let Some(module) = DIFFERENT.get() else {
        return Ok(end);
    };
    eprintln!(
        "ferrmes: this Hermes is not v1.0.8 ({module} is different). Hermes runs its own gateway now. \
         To go back to it for all starts, run: ferrmes swap off"
    );
    Err(GatewayProblem::OwnGateway(
        launch::own_gateway(arguments)?.exec(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hermes_with_another_text_is_not_ours() {
        let home = tempfile::tempdir().unwrap();
        let first = SUMS.lines().next().unwrap().split_once('\t').unwrap().0;
        assert_eq!(different_module(home.path()), Some(first));
        let hermes = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-kit/hermes");
        if hermes.is_dir() {
            assert_eq!(different_module(&hermes), None);
        }
    }
}
