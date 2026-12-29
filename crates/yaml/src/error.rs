use granit_parser::{ErrorKind, ScanError};

/// Why nobody can read the text. No message shows a value or a key of the text, because it can be a password.
#[derive(Debug, thiserror::Error)]
pub enum YamlError {
    #[error("special characters are not allowed")]
    Character,
    #[error(transparent)]
    Syntax(#[from] ScanError),
    #[error("{problem} at line {line}")]
    Parser { problem: &'static str, line: usize },
    #[error("found another document at line {line}")]
    SecondDocument { line: usize },
    #[error("found a duplicate key at line {line}")]
    DuplicateKey { line: usize },
    #[error("{problem} at line {line}")]
    Constructor { problem: &'static str, line: usize },
    /// Python raises an error of its own for the value of a scalar. `class` is the name of its class.
    #[error("found a value that is not possible at line {line} ({class})")]
    Value { class: &'static str, line: usize },
    #[error("the aliases make the text too large")]
    TooLarge,
}

impl YamlError {
    /// The name of the class of the error in Hermes.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            Self::Character => "ReaderError",
            Self::Syntax(error) => syntax_class(error.kind()),
            Self::Parser { .. } => "ParserError",
            Self::SecondDocument { .. } => "ComposerError",
            Self::DuplicateKey { .. } => "DuplicateKeyError",
            Self::Constructor { .. } => "ConstructorError",
            Self::Value { class, .. } => class,
            Self::TooLarge => "MemoryError",
        }
    }

    /// The line where Hermes sees the mistake, from one, in the text that has it. Nothing for a mistake whose line Hermes
    /// does not know either.
    #[must_use]
    pub fn line(&self, text: &str) -> Option<usize> {
        match self {
            Self::Syntax(error) => Some(line_of(error, text)),
            Self::Parser { line, .. }
            | Self::SecondDocument { line }
            | Self::DuplicateKey { line }
            | Self::Constructor { line, .. } => Some(*line),
            Self::Character | Self::Value { .. } | Self::TooLarge => None,
        }
    }
}

/// The parser of ferrmes names the line where the wrong part begins. Hermes reads on, and names the line where it stops.
fn line_of(error: &ScanError, text: &str) -> usize {
    use ErrorKind as E;
    let line = error.marker().line();
    let end = || text.matches('\n').count() + 1;
    match error.kind() {
        E::UnclosedFlowCollection { .. } | E::UnclosedQuotedScalar => end(),
        E::SimpleKeyExpected | E::TabInPlainScalar => {
            let mut rest = text.lines().enumerate().skip(line);
            rest.find(|(_, line)| !line.trim().is_empty())
                .map_or_else(end, |(before, _)| before + 1)
        }
        _ => line,
    }
}

fn syntax_class(kind: &ErrorKind) -> &'static str {
    use ErrorKind as E;
    match kind {
        E::UnknownAnchor | E::MultipleDocumentsUnsupported => "ComposerError",
        E::UnexpectedEofFlowSequence
        | E::UnexpectedEofFlowMapping
        | E::UnexpectedEofImplicitFlowMapping
        | E::UnexpectedEofBlockSequence
        | E::UnexpectedEofBlockMapping
        | E::UnexpectedEof
        | E::ExpectedStreamStart
        | E::ExpectedDocumentStart
        | E::ExpectedNodeContent
        | E::ExpectedBlockMappingKey
        | E::ExpectedFlowMappingSeparator
        | E::ExpectedFlowSequenceSeparator
        | E::ExpectedBlockSequenceEntry
        | E::UndeclaredTagHandle
        | E::DuplicateVersionDirective
        | E::UnsupportedYamlMajorVersion
        | E::MissingDocumentEndBeforeDirective
        | E::BlockEntryInFlowCollection
        | E::InvalidTrailingSingleQuotedScalar
        | E::InvalidTrailingDoubleQuotedScalar
        | E::InvalidColonPlacement
        | E::PlainScalarStartsWithDashFlowIndicator
        | E::MisplacedFlowCollectionEnd
        | E::MismatchedFlowCollectionEnd { .. }
        | E::UnclosedFlowCollection { .. } => "ParserError",
        _ => "ScannerError",
    }
}
