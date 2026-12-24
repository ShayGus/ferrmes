//! What an error of a download means. It is a part of `pm/network.py`.

use crate::{
    Step,
    rules::{HermesError, Rule, live::Live, macros::flow},
};

pub(super) const RULES: &[Rule] = &[flow!("pm.network:edge_block", |call| async {
    edge_block(&Live::argument(call, "exc")).await
})
.keeps(&["exc"])];

/// The text for a `403` or `429` that comes from the firewall in front of a server and not from the server. Such a
/// firewall blocks whole networks, and nothing is wrong with the installation then.
async fn edge_block(error: &Live<'_>) -> Step<Option<String>> {
    if !error.is_one_of(&["urllib.error:HTTPError"]).await? {
        return Ok(None);
    }
    let code: u16 = error.field("code").await?;
    if code != 403 && code != 429 {
        return Ok(None);
    }
    let address: Option<String> = error.field("filename").await?;
    let host = address.and_then(|address| {
        let host = url::Url::parse(&address).ok()?;
        Some(host.host_str()?.to_owned())
    });
    let host = host.unwrap_or_default();
    let headers = error.child("headers").await?;
    let header = async |name: &str| -> Step<String> {
        let value: Option<String> = match &headers {
            Some(headers) => headers.call("get", [name]).await?,
            None => None,
        };
        Ok(value.unwrap_or_default())
    };
    let is_cloudflare = async || {
        // The page of a block has no mark. But an answer from this server of Hermes always has this header.
        Ok::<_, HermesError>(
            !header("cf-mitigated").await?.is_empty()
                || host == "hermes-assets.nousresearch.com"
                    && header("server").await?.to_lowercase() == "cloudflare"
                    && header("cf-cache-status").await?.is_empty(),
        )
    };
    let firewall = if !header("x-vercel-mitigated").await?.is_empty() {
        "Vercel"
    } else if is_cloudflare().await? {
        "Cloudflare"
    } else {
        return Ok(None);
    };
    let host = if host.is_empty() { "the server" } else { &host };
    Ok(Some(format!(
        "{host}'s CDN firewall ({firewall}) refused this network. Your install is fine; retry from another network"
    )))
}
