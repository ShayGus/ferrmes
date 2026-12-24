//! The key of the bot. Microsoft gives one for the secret of the bot, for about an hour. The library `azure_identity`
//! of Microsoft asks for it, and keeps it until 5 minutes before its end.

use std::{fmt, sync::Arc};

use azure_core::{
    cloud::{CloudConfiguration, CustomConfiguration},
    credentials::TokenCredential,
    error::ErrorKind,
    http::{ClientOptions, RetryOptions},
};
use azure_identity::{ClientSecretCredential, ClientSecretCredentialOptions};
use serde_json::Value;

use crate::{cloud::Cloud, web::Problem};

/// The numbers of Microsoft for a tenant that does not exist, and for a name that no tenant can have.
const NO_TENANT: [i64; 2] = [90002, 900_023];

/// The name and the secret of the bot.
pub struct Login {
    pub id: String,
    /// Where the tenant gives keys.
    tenant: String,
    cloud: &'static Cloud,
    keys: Arc<ClientSecretCredential>,
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Login {
    pub fn new(
        id: &str,
        secret: &str,
        tenant: &str,
        cloud: &'static Cloud,
    ) -> Result<Self, Problem> {
        let tenant = if tenant.is_empty() {
            cloud.tenant
        } else {
            tenant
        };
        let mut place = CustomConfiguration::default();
        cloud.login.clone_into(&mut place.authority_host);
        let client_options = ClientOptions {
            cloud: Some(Arc::new(CloudConfiguration::Custom(place))),
            // Hermes itself tries again.
            retry: RetryOptions::none(),
            ..ClientOptions::default()
        };
        let options = ClientSecretCredentialOptions { client_options };
        let secret = secret.to_owned().into();
        let keys = ClientSecretCredential::new(tenant, id.to_owned(), secret, Some(options))
            .map_err(|error| Problem::Login(error.to_string()))?;
        Ok(Self {
            id: id.to_owned(),
            tenant: format!("{}/{tenant}", cloud.login),
            cloud,
            keys,
        })
    }

    /// The key for a request.
    pub async fn key(&self) -> Result<String, Problem> {
        match self.keys.get_token(&[self.cloud.scope], None).await {
            Ok(key) => Ok(key.token.secret().to_owned()),
            Err(error) => {
                let problem = self.refused(&error);
                tracing::error!("Could not acquire access token: {problem}");
                Err(problem)
            }
        }
    }

    /// The error with the text of the library `msal` for Python.
    fn refused(&self, error: &azure_core::Error) -> Problem {
        // The library puts the answer of Microsoft into an error of its own.
        let cause = error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<azure_core::Error>());
        let ErrorKind::HttpResponse {
            status,
            raw_response: Some(answer),
            ..
        } = cause.unwrap_or(error).kind()
        else {
            return Problem::Login(error.to_string());
        };
        if status.is_server_error() {
            let status = (*status).into();
            let text = format!("HTTP Error: {status}");
            return Problem::Answer { status, text };
        }
        let answer: Value = serde_json::from_slice(answer.body()).unwrap_or_default();
        let numbers = answer["error_codes"].as_array().into_iter().flatten();
        if numbers
            .into_iter()
            .any(|number| NO_TENANT.iter().any(|known| number == known))
        {
            return Problem::Login(format!(
                "Unable to get authority configuration for {}. Authority would typically be in a format of \
                 https://login.microsoftonline.com/your_tenant or https://tenant_name.ciamlogin.com or \
                 https://tenant_name.b2clogin.com/tenant.onmicrosoft.com/policy.  Also please double check your tenant \
                 name or GUID is correct.",
                self.tenant
            ));
        }
        if let Some(more) = answer["error_description"].as_str() {
            tracing::error!("{more}");
        }
        let text = answer["error"].as_str();
        Problem::Login(text.unwrap_or("Error retrieving token").to_owned())
    }
}
