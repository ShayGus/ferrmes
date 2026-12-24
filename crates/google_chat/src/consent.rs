//! How a person gives the bot a login: the person opens an address of Google, and gives the bot the code from there.

use std::iter;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Url};
use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::web::{Problem, text};
use ferrmes_base::python;

/// One try of a person to give the bot a login.
pub struct Consent {
    /// The secret that Google gave to the owner of the bot, from its file.
    secret: Value,
    pub redirect: String,
    /// It comes back with the code, so the bot knows that the code belongs to this try.
    pub state: String,
    /// Only the bot has this text, so a code is of no use to others.
    pub proof: String,
}

impl Consent {
    /// `file` is the content of the file with the secret.
    pub fn new(file: &Value, redirect: &str) -> Result<Self, Problem> {
        const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        let proof = random(&format!("{LETTERS}-._~"), 128)?;
        Self::again(file, redirect, random(LETTERS, 30)?, proof)
    }

    /// The same try, after the person went to Google.
    pub fn again(
        file: &Value,
        redirect: &str,
        state: String,
        proof: String,
    ) -> Result<Self, Problem> {
        let secret = file.get("web").or_else(|| file.get("installed"));
        let Some(secret) = secret else {
            return Err(Problem::Login(
                "Client secrets must be for a web or installed app.".to_owned(),
            ));
        };
        let needed = ["auth_uri", "token_uri", "client_id"];
        if needed.iter().any(|name| secret.get(*name).is_none()) {
            return Err(Problem::Login(
                "Client secrets is not in the correct format.".to_owned(),
            ));
        }
        let (secret, redirect) = (secret.clone(), redirect.to_owned());
        Ok(Self {
            secret,
            redirect,
            state,
            proof,
        })
    }

    /// The address that the person opens.
    pub fn address(&self, scopes: &[String]) -> Result<String, Problem> {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&self.proof));
        let address = Url::parse_with_params(
            text(&self.secret, "auth_uri"),
            [
                ("response_type", "code"),
                ("client_id", text(&self.secret, "client_id")),
                ("redirect_uri", &self.redirect),
                ("scope", &scopes.join(" ")),
                ("state", &self.state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ],
        );
        Ok(address
            .map_err(|error| Problem::Request(error.to_string()))?
            .into())
    }

    /// Gets the login for the code. Returns the content of its file. `scopes` is what the person permitted, when Google
    /// does not say it.
    pub async fn login(
        &self,
        client: &Client,
        code: &str,
        scopes: &[String],
    ) -> Result<Value, Problem> {
        let known = |name| text(&self.secret, name);
        let form = [
            ("grant_type", "authorization_code"),
            ("code_verifier", &self.proof),
            ("code", code),
            ("redirect_uri", &self.redirect),
        ];
        let asked = client.post(known("token_uri")).form(&form);
        let asked = asked.basic_auth(known("client_id"), Some(known("client_secret")));
        let answer = asked.send().await?;
        let answer = answer.text().await?;
        let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
        if let Some(error) = answer.get("error") {
            let more = text(&answer, "error_description");
            return Err(Problem::Login(format!(
                "({}) {more}",
                python::str_of(error)
            )));
        }
        let Some(key) = answer.get("access_token") else {
            return Err(Problem::Login(
                "(missing_token) Missing access token parameter.".to_owned(),
            ));
        };
        let permitted: Value = match text(&answer, "scope") {
            "" => json!(scopes),
            permitted => permitted.split_whitespace().collect(),
        };
        let mut file = json!({
            "token": key,
            "refresh_token": answer.get("refresh_token"),
            "token_uri": known("token_uri"),
            "client_id": known("client_id"),
            "client_secret": known("client_secret"),
            "scopes": permitted,
            "universe_domain": "googleapis.com",
            "account": "",
        });
        if let (Some(file), Some(seconds)) = (
            file.as_object_mut(),
            answer.get("expires_in").and_then(python::whole_number),
        ) {
            let end = chrono::TimeDelta::try_seconds(seconds).unwrap_or_default();
            let end = (chrono::Utc::now() + end).format("%Y-%m-%dT%H:%M:%SZ");
            file.insert("expiry".to_owned(), end.to_string().into());
            file.retain(|_, value| !value.is_null());
        }
        Ok(file)
    }
}

/// A secret text of these letters.
fn random(letters: &str, count: usize) -> Result<String, Problem> {
    let letters = letters.as_bytes();
    // A number above the last full round would make the first letters more likely.
    let limit = 256 - 256 % letters.len();
    let mut bytes = iter::repeat_with(|| {
        let mut byte = [0_u8];
        getrandom(&mut byte, GetRandomFlags::empty()).map(|_| usize::from(byte[0]))
    });
    let mut text = String::with_capacity(count);
    while text.len() < count {
        let Some(number) = bytes
            .next()
            .transpose()
            .map_err(|error| Problem::Request(error.to_string()))?
        else {
            break;
        };
        if number < limit {
            text.push(char::from(letters[number % letters.len()]));
        }
    }
    Ok(text)
}
