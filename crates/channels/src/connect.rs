use crate::ListenError;

/// A channel that receives messages now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connected {
    /// The address of the web server that the channel opened on this computer.
    pub listener_url: Option<String>,
}

/// A channel that cannot receive messages.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// A nonfatal transport or handshake failure the gateway can retry.
    #[error("{0}")]
    Connection(String),
    /// The channel knows the reason. Hermes writes the code into the state of the gateway.
    #[error("{text}")]
    Fatal {
        code: &'static str,
        text: String,
        /// If the gateway tries again later.
        is_retryable: bool,
    },
    #[error(transparent)]
    Listen(#[from] ListenError),
    /// The channel wrote the reason into the log, and the gateway only knows that it has no connection.
    #[error("failed to connect")]
    Logged,
    /// The program cannot make a client for the web.
    #[error(transparent)]
    WebClient(#[from] reqwest::Error),
}
