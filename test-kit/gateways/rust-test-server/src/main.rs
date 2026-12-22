//! Smallest Rust gateway that the real Hermes v1.0.8 command line accepts.
//!
//! It has no agent loop, no tools and no storage. The test kit uses it as a gateway that gives wrong results.

mod control;
mod session;

use std::{
    collections::HashMap,
    env,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use tokio::net::TcpListener;

/// The id of this gateway process. A real gateway makes a new one at each start.
pub const INSTANCE_ID: &str = "0123456789abcdef0123456789abcdef";

pub struct Gateway {
    /// `HERMES_HOME`. It is also the id of the only profile.
    pub home: String,
    /// The commit of the Hermes checkout. The client compares it with its own.
    pub code_sha: String,
    /// The base address of the LLM server, with `/v1`.
    pub llm: String,
    pub http: reqwest::Client,
    /// The final answer of each turn, by admission id.
    answers: Mutex<HashMap<String, String>>,
}

impl Gateway {
    pub fn save_answer(&self, admission_id: &str, text: &str) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.insert(admission_id.to_owned(), text.to_owned());
    }

    pub fn answer(&self, admission_id: &str) -> Option<String> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.get(admission_id).cloned()
    }
}

/// A number that is different at each call. It is the source of all ids here.
#[must_use]
pub fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos())
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let (Some(home), Some(code_sha), Some(llm)) = (args.next(), args.next(), args.next()) else {
        anyhow::bail!("usage: seam HERMES_HOME CODE_SHA LLM_BASE_URL");
    };
    let socket = PathBuf::from(&home).join("gateway.sock");
    let gateway: &'static Gateway = Box::leak(Box::new(Gateway {
        home,
        code_sha,
        llm,
        http: reqwest::Client::builder().no_proxy().build()?,
        answers: Mutex::default(),
    }));

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let control = control::bind(&socket).with_context(|| format!("cannot open {}", socket.display()))?;

    tokio::select! {
        result = control::serve(control, gateway, &origin) => result,
        result = axum::serve(listener, session::routes(gateway)) => Ok(result?),
    }
}
