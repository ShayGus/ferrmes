//! Who calls the bot over HTTP. Google signs its calls.

use std::time::Duration;

use chrono::Utc;
use google_cloud_auth::credentials::idtoken::verifier::{Builder, Verifier};
use serde_json::{Map, Value};

use crate::web::Problem;

/// Checks the signed names of callers. It keeps the public keys of Google for some time.
pub struct Callers(Verifier);

impl Callers {
    /// `audience` is the name of the bot that the caller must use.
    pub fn new(audience: &str) -> Self {
        Self(
            Builder::new([audience])
                .with_clock_skew(Duration::ZERO)
                .build(),
        )
    }

    /// What Google says about the caller, such as its `email`.
    pub async fn check(&self, token: &str) -> Result<Map<String, Value>, Problem> {
        let known = self.0.verify(token).await;
        let known = known.map_err(|error| Problem::Login(error.to_string()))?;
        let start = known.get("iat").and_then(Value::as_f64);
        let Some(start) = start else {
            return Err(Problem::Login(
                "Token does not contain required claim iat".to_owned(),
            ));
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "seconds have far fewer than 52 bits"
        )]
        let now = Utc::now().timestamp() as f64;
        if now < start {
            return Err(Problem::Login(format!(
                "Token used too early, {now} < {start}. Check that your computer's clock is set correctly."
            )));
        }
        Ok(known)
    }
}
