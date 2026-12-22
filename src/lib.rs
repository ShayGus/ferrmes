//! Rust port of Hermes Agent. Only the version command works today.

use std::ffi::OsStr;

/// A command that the `ferrmes` program can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print the name and the version of the program.
    Version,
}

/// The arguments do not name a command that the port has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownCommand;

impl Command {
    /// Reads the arguments that follow the program name.
    ///
    /// ```
    /// use ferrmes::Command;
    ///
    /// assert_eq!(Command::parse(["--version"]), Ok(Command::Version));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`UnknownCommand`] for all arguments except exactly one `--version`.
    pub fn parse<I>(args: I) -> Result<Self, UnknownCommand>
    where
        I: IntoIterator<Item: AsRef<OsStr>>,
    {
        let mut args = args.into_iter();
        match (args.next(), args.next()) {
            (Some(arg), None) if arg.as_ref() == "--version" => Ok(Self::Version),
            _ => Err(UnknownCommand),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_arguments_are_rejected() {
        assert_eq!(Command::parse([""; 0]), Err(UnknownCommand));
    }

    #[test]
    fn an_argument_after_the_version_is_rejected() {
        assert_eq!(Command::parse(["--version", "chat"]), Err(UnknownCommand));
    }
}
