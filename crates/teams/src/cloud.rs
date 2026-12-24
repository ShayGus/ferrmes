//! The places of Microsoft's clouds. Most people use the public one.

/// The addresses and names of one cloud.
#[derive(Debug, PartialEq, Eq)]
pub struct Cloud {
    /// Where the bot gets its keys.
    pub login: &'static str,
    /// The tenant of a bot that names none.
    pub tenant: &'static str,
    /// What the key of the bot is for.
    pub scope: &'static str,
    /// The public keys of the service that sends the messages.
    pub keys: &'static str,
    /// The name of that service.
    pub issuer: &'static str,
}

const PUBLIC: Cloud = Cloud {
    login: "https://login.microsoftonline.com",
    tenant: "botframework.com",
    scope: "https://api.botframework.com/.default",
    keys: "https://login.botframework.com/v1/.well-known/keys",
    issuer: "https://api.botframework.com",
};

const US_GOVERNMENT: Cloud = Cloud {
    login: "https://login.microsoftonline.us",
    tenant: "MicrosoftServices.onmicrosoft.us",
    scope: "https://api.botframework.us/.default",
    keys: "https://login.botframework.azure.us/v1/.well-known/keys",
    issuer: "https://api.botframework.us",
};

const CHINA: Cloud = Cloud {
    login: "https://login.partner.microsoftonline.cn",
    tenant: "microsoftservices.partner.onmschina.cn",
    scope: "https://api.botframework.azure.cn/.default",
    keys: "https://login.botframework.azure.cn/v1/.well-known/keys",
    issuer: "https://api.botframework.azure.cn",
};

impl Cloud {
    /// The cloud with this name, from the variable `CLOUD`. An empty name is the public cloud.
    pub fn named(name: &str) -> Result<&'static Self, String> {
        match name.to_lowercase().as_str() {
            "" | "public" => Ok(&PUBLIC),
            // Both clouds of the government have these addresses.
            "usgov" | "usgovdod" => Ok(&US_GOVERNMENT),
            "china" => Ok(&CHINA),
            _ => Err(format!(
                "Unknown cloud environment: '{name}'. Valid values are: Public, USGov, USGovDoD, China."
            )),
        }
    }
}
