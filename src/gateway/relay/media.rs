//! The files of the messages. They do not go over the line of the messages: the connector keeps them, and this gateway
//! loads them from it or gives them to it.

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::{ending, mime_of, text_of},
    commands::step::{Step, except, is_a},
    python::{first_letters, is_true, number, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Bytes, Tuple},
    },
};

/// The public servers of files refuse the name that Python has without this.
const PROGRAM: &str = "HermesAgent-Relay/1.0 (+https://github.com/NousResearch/hermes-agent)";
/// The connector takes no larger file.
const MOST: &str = "gateway.relay.media:MEDIA_MAX_BYTES";
const PAUSES: &str = "gateway.relay.media:_UPLOAD_RETRY_DELAYS_S";
const LIMIT: f64 = 30.0;
/// After these answers a new try can help. The connector itself never answers 403 here, so a proxy did.
const TRY_AGAIN: [f64; 7] = [403.0, 408.0, 429.0, 500.0, 502.0, 503.0, 504.0];
const POST: &str = "gateway.relay.media:RelayMediaClient.upload_with_error.<locals>._post";
const GET: &str = "gateway.relay.media:RelayMediaClient.download_with_name.<locals>._get";

macro_rules! media {
    ($name:literal, |$client:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.media:RelayMediaClient.", $name),
            |call $(, $param: $type)*| async move {
                let $client = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "gateway.relay.media:media_base_url",
        |call, relay_dial_url: Option<String>| async {
            let url = relay_dial_url.unwrap_or_default();
            let url = strip(&url).trim_end_matches('/');
            let url = if let Some(place) = url.strip_prefix("ws://") {
                format!("http://{place}")
            } else if let Some(place) = url.strip_prefix("wss://") {
                format!("https://{place}")
            } else {
                url.to_owned()
            };
            let url = url.strip_suffix("/relay").unwrap_or(&url);
            let check = Live::name(call, "gateway.relay.media:require_tls_or_loopback");
            check.call::<String>("", [url]).await
        }
    ),
    media!("enabled", |client| async {
        for field in ["_base_url", "_gateway_id", "_secret"] {
            if !is_true(&client.field(field).await?) {
                return Ok(false);
            }
        }
        Ok(true)
    }),
    media!("_bearer", |client| async {
        let known: Tuple<(Value, Value)> = Tuple {
            items: (
                client.field("_gateway_id").await?,
                client.field("_secret").await?,
            ),
        };
        let make = "gateway.relay.media:make_upgrade_token";
        client.function::<String>(make, known.items).await
    }),
    media!("is_relay_media_url", |client, url: Option<String>| async {
        is_of_the_connector(client, &url.unwrap_or_default()).await
    }),
    media!("_warn_foreign_rehost", |client, url: String| async {
        warn_of_another(client, &url).await
    }),
    media!("upload", |client| async {
        let named = json!({"mime": client.given_or_none("mime"), "filename": client.given_or_none("filename")});
        let file = [client.given("file_path")];
        let end: Tuple<(Option<String>, String)> =
            client.call_named("upload_with_error", file, named).await?;
        Ok(end.items.0)
    }),
    media!(
        "upload_with_error",
        |client, mime: Option<String>, filename: Option<String>| async {
            let items = upload(client, mime, filename).await?;
            Ok(Tuple { items })
        }
    ),
    inner!(POST, |call| async {
        let items = post(&Live::argument(call, "self")).await?;
        Ok(Tuple { items })
    }),
    media!(
        "download",
        |client, url: Value, suggested_name: Value| async {
            let named = json!({"suggested_name": suggested_name});
            let found: Option<Tuple<(String, String)>> = client
                .call_named("download_with_name", [url], named)
                .await?;
            Ok(found.map(|found| found.items.0))
        }
    ),
    media!(
        "download_with_name",
        |client, url: Option<String>, suggested_name: Value| async {
            let Some(url) = url.filter(|url| !url.is_empty()) else {
                return Ok(Value::Null);
            };
            download(client, &url, suggested_name).await
        }
    ),
    inner!(GET, |call,
                 url: String,
                 headers: Value,
                 suggested_name: Option<String>| async {
        let client = Live::argument(call, "self");
        let found = get(&client, &url, headers, suggested_name).await;
        let classes = [
            "urllib.error:URLError",
            "http.client:HTTPException",
            "builtins:ValueError",
            "builtins:OSError",
        ];
        match except(found)? {
            Ok(items) => Ok(items.map(|items| Tuple { items })),
            Err(error) if is_a(&client, &error, &classes).await? => {
                let why = error.text();
                tracing::warn!("relay media download failed for {url}: {why}");
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }),
    flow!(
        "gateway.relay.media:_content_disposition_filename",
        |call, header: String| async {
            let any = Live::name(call, "gateway.relay.media:logger");
            name_in_header(&any, &header).await
        }
    ),
];

/// The scheme, the name of the computer and the port of an address.
type Origin = Tuple<(String, String, Option<i64>)>;

/// Whether the connector has this file. Only then the request may have the proof of this gateway: a person in a chat
/// can choose the address of a file.
async fn is_of_the_connector(client: &Live<'_>, url: &str) -> Step<bool> {
    let base: String = client.field("_base_url").await?;
    let security = |name: &str| client.other(&format!("hermes_cli.urllib_security:{name}"));
    let read = async {
        let split = client.other("urllib.parse:urlsplit");
        let place = split.part_of("", [url]).await?;
        let own = split.part_of("", [&base]).await?;
        let own: String = own.field("path").await?;
        let origin = security("url_origin").call::<Origin>("", [url]).await?;
        let known = security("url_origin").call::<Origin>("", [&base]).await?;
        Ok((
            place.field::<String>("netloc").await?,
            place.field::<String>("path").await?,
            own,
            origin.items,
            known.items,
        ))
    };
    let (computer, path, own_path, origin, known) = match read.await {
        Ok(parts) => parts,
        Err(error) if is_a(client, &error, &["builtins:ValueError"]).await? => return Ok(false),
        Err(error) => return Err(error),
    };
    if computer.contains(['@', '\\']) || !["http", "https"].contains(&origin.0.as_str()) {
        return Ok(false);
    }
    if origin.1.is_empty() || origin != known {
        return Ok(false);
    }
    // Without a lock on the line, only this computer may see the proof.
    if origin.0 == "http" && !security("dials_loopback").call::<bool>("", [url]).await? {
        return Ok(false);
    }
    // A proxy would follow `..` out of the folder with the files.
    let plain: String = client.function("urllib.parse:unquote", [&path]).await?;
    if plain.replace('\\', "/").split('/').any(|part| part == "..") {
        return Ok(false);
    }
    let own_path = own_path.trim_end_matches('/');
    Ok(path.starts_with(&format!("{own_path}/relay/media/")))
}

/// Says one time for each computer that its files look like those of the connector, but come without the proof.
async fn warn_of_another(client: &Live<'_>, url: &str) -> Step<()> {
    let base: String = client.field("_base_url").await?;
    let read = async {
        let place = client
            .other("urllib.parse:urlsplit")
            .part_of("", [url])
            .await?;
        let origin = client.other("hermes_cli.urllib_security:url_origin");
        let known = origin.call::<Origin>("", [&base]).await?;
        Ok((place, origin.call::<Origin>("", [url]).await?, known))
    };
    let (place, origin, known) = match read.await {
        Ok(parts) => parts,
        Err(error) if is_a(client, &error, &["builtins:ValueError"]).await? => return Ok(()),
        Err(error) => return Err(error),
    };
    if origin.items == known.items
        || !place
            .field::<String>("path")
            .await?
            .contains("/relay/media/")
    {
        return Ok(());
    }
    let warned = client.part("_warned_foreign_rehosts").await?;
    if warned.call("__contains__", [&origin]).await? {
        return Ok(());
    }
    warned.call::<Value>("add", [&origin]).await?;
    let (scheme, computer): (String, String) =
        (place.field("scheme").await?, place.field("netloc").await?);
    tracing::warn!(
        "relay media: {scheme}://{computer} serves a /relay/media/ path but is not on the relay origin {base}, so it \
         is fetched without the gateway bearer; if it is the connector, its PUBLIC_BASE_URL must share \
         GATEWAY_RELAY_URL's origin"
    );
    Ok(())
}

/// Runs a function in a thread, as the network and the disk are slow.
async fn in_thread<'a>(client: &Live<'a>, work: impl serde::Serialize) -> Step<Option<Live<'a>>> {
    let events = client.other("gateway.relay.media:asyncio.get_running_loop");
    let events = events.part_of("", ()).await?;
    events.make("run_in_executor", (Value::Null, work)).await
}

/// Gives a file to the connector. The result is its address there, or an empty address and the reason.
async fn upload(
    client: &Live<'_>,
    mime: Option<String>,
    name: Option<String>,
) -> Step<(Option<String>, String)> {
    if !client.part("enabled").await?.is_true().await? {
        return Ok((None, "relay media client has no credentials".to_owned()));
    }
    let given = client.given("file_path");
    let shown: String = client.function("builtins:str", [&given]).await?;
    let path = client.other("pathlib:Path").part_of("", [&given]).await?;
    let data = match in_thread(client, path.part("read_bytes").await?).await {
        Ok(data) => data,
        Err(error) if is_a(client, &error, &["builtins:OSError"]).await? => {
            tracing::warn!("relay media upload: cannot read {shown}");
            return Ok((None, "attachment file is unreadable".to_owned()));
        }
        Err(error) => return Err(error),
    };
    let size = match &data {
        Some(data) => data.length().await?,
        None => 0,
    };
    let most: usize = client.other(MOST).field("").await?;
    if size == 0 || size > most {
        tracing::warn!("relay media upload: {shown} size {size} outside (0, {most}]");
        return Ok((None, format!("attachment size {size} outside (0, {most}]")));
    }
    let name = match name.filter(|name| !name.is_empty()) {
        Some(name) => name,
        None => path.field("name").await?,
    };
    let kind = match mime.filter(|mime| !mime.is_empty()) {
        Some(mime) => Some(mime),
        None => mime_of(client, &name).await?,
    };
    let name = first_letters(&name, 255);
    let base: String = client.field("_base_url").await?;
    let known = json!({
        "self": client, "data": data, "name": name, "url": format!("{base}/relay/media"),
        "content_type": kind.as_deref().unwrap_or("application/octet-stream"),
    });
    let post = client.callback(POST, known, &[]).await?;
    let pauses: Vec<f64> = client.other(PAUSES).field::<Tuple<_>>("").await?.items;
    let count = pauses.len() + 1;
    let mut turn = 0;
    loop {
        let end = in_thread(client, &post).await?;
        let end: Tuple<(Option<String>, String, bool)> = match end {
            Some(end) => end.field("").await?,
            None => return Ok((None, String::new())),
        };
        let (place, why, can_try) = end.items;
        turn += 1;
        if place.is_some() {
            if turn > 1 {
                tracing::info!("relay media upload of {name} succeeded on attempt {turn}");
            }
            return Ok((place, String::new()));
        }
        let pause = pauses.get(turn - 1).filter(|_| can_try);
        let Some(pause) = pause else {
            tracing::warn!("relay media upload of {name} failed (attempt {turn}/{count}): {why}");
            return Ok((None, why));
        };
        tracing::warn!(
            "relay media upload of {name} failed (attempt {turn}/{count}): {why}; retrying in {pause:.0}s"
        );
        let sleep = "gateway.relay.media:asyncio.sleep";
        client.function::<Value>(sleep, [pause]).await?;
    }
}

/// One try to give the file: its address there, else the reason, and whether a new try can help.
async fn post(client: &Live<'_>) -> Step<(Option<String>, String, bool)> {
    let bearer: String = client.call("_bearer", ()).await?;
    let named = json!({
        "data": client.given("data"), "method": "POST", "headers": {
            "User-Agent": PROGRAM, "Authorization": format!("Bearer {bearer}"),
            "Content-Type": client.given("content_type"), "X-Media-Filename": client.given("name"),
        },
    });
    let request = client.other("gateway.relay.media:urllib.request.Request");
    let request = request
        .part_of_named("", [client.given("url")], named)
        .await?;
    let sent = async {
        let open = client.other("gateway.relay.media:open_credentialed_url");
        let scope = open.open("", [request], json!({"timeout": LIMIT})).await?;
        let answer = async {
            let answer = scope.object()?.make("read", ()).await?;
            let text: String = client.function("builtins:bytes.decode", [answer]).await?;
            let load = client.other("json:loads").part_of("", [text]).await?;
            load.call::<Value>("get", ["id"]).await
        };
        let answer = answer.await;
        scope.leave(answer).await
    };
    let error = match except(sent.await)? {
        Ok(id) if is_true(&id) => {
            let base: String = client.field("_base_url").await?;
            let place = format!("{base}/relay/media/{}", str_of(&id));
            return Ok((Some(place), String::new(), false));
        }
        Ok(_) => {
            let why = "connector answered without a media id";
            return Ok((None, why.to_owned(), false));
        }
        Err(error) => error,
    };
    if is_a(client, &error, &["urllib.error:HTTPError"]).await? {
        let part = |name: &str| client.other(&format!("gateway.relay.http_diagnostics:{name}"));
        let body: Bytes = part("read_error_body").call("", [&error]).await?;
        let secret: Option<String> = client.field("_secret").await?;
        let items = (bearer, secret.unwrap_or_default());
        let named = json!({"secrets": Tuple { items }});
        let why = part("describe_http_error").call_named("", (&error, body), named);
        let code = number(error.field("code")).unwrap_or_default();
        return Ok((None, why.await?, TRY_AGAIN.contains(&code)));
    }
    let lost = [
        "urllib.error:URLError",
        "builtins:OSError",
        "http.client:HTTPException",
    ];
    if is_a(client, &error, &lost).await? {
        let read = client.other("builtins:getattr");
        let reason = read.make("", (&error, "reason", Value::Null)).await?;
        let why: String = match reason {
            Some(reason) if reason.is_true().await? => {
                client.function("builtins:str", [reason]).await?
            }
            _ => error.text(),
        };
        return Ok((None, format!("transport error: {why}"), true));
    }
    if is_a(client, &error, &["builtins:ValueError"]).await? {
        let why = format!("unreadable connector response: {}", error.text());
        return Ok((None, why, false));
    }
    Err(error)
}

/// Loads a file. The proof of this gateway goes only to the connector.
async fn download(client: &Live<'_>, url: &str, name: Value) -> Step<Value> {
    let is_own: bool = client.call("is_relay_media_url", [url]).await?;
    if !is_own {
        client.call::<Value>("_warn_foreign_rehost", [url]).await?;
    } else if !client.part("enabled").await?.is_true().await? {
        return Ok(Value::Null);
    }
    let mut headers = Map::from_iter([("User-Agent".to_owned(), json!(PROGRAM))]);
    if is_own {
        let bearer: String = client.call("_bearer", ()).await?;
        headers.insert(
            "Authorization".to_owned(),
            json!(format!("Bearer {bearer}")),
        );
    }
    let known = json!({"self": client, "url": url, "headers": headers, "suggested_name": name});
    let get = client.callback(GET, known, &[]).await?;
    Ok(json!(in_thread(client, get).await?))
}

/// A line in the head of an answer, or an empty text.
async fn header(answer: &Live<'_>, name: &str) -> Step<String> {
    let value: Value = answer.call("headers.get", [name]).await?;
    Ok(text_of(Some(&value)))
}

async fn get(
    client: &Live<'_>,
    url: &str,
    headers: Value,
    name: Option<String>,
) -> Step<Option<(String, String)>> {
    let request = client.other("gateway.relay.media:urllib.request.Request");
    let request = request
        .part_of_named("", [url], json!({"headers": headers}))
        .await?;
    let open = client.other("gateway.relay.media:open_credentialed_url");
    let scope = open.open("", [request], json!({"timeout": LIMIT})).await?;
    let found = async {
        let answer = scope.object()?;
        let size = header(&answer, "Content-Length").await?;
        let size: Option<usize> = if size.is_empty() {
            None
        } else {
            Some(client.function("builtins:int", [size]).await?)
        };
        let most: usize = client.other(MOST).field("").await?;
        if size.is_some_and(|size| size > most) {
            tracing::warn!("relay media download too large: {url}");
            return Ok(None);
        }
        let data = answer.make("read", [most + 1]).await?;
        let length = match &data {
            Some(data) => data.length().await?,
            None => 0,
        };
        if size.is_some_and(|size| size != length) {
            tracing::warn!("relay media download incomplete: {url}");
            return Ok(None);
        }
        if length == 0 || length > most {
            return Ok(None);
        }
        let own = |name: &str| client.other(&format!("gateway.relay.media:{name}"));
        let mut name: String = own("clean_attachment_filename").call("", [name]).await?;
        if name.is_empty() {
            let place = header(&answer, "Content-Disposition").await?;
            name = own("_content_disposition_filename")
                .call("", [place])
                .await?;
        }
        let mut end = ending(&name);
        let letters = end.strip_prefix('.').unwrap_or_default();
        let is_good = !letters.is_empty()
            && end.len() <= 16
            && letters.bytes().all(|letter| letter.is_ascii_alphanumeric());
        if !is_good {
            let kind = header(&answer, "Content-Type").await?;
            let kind = kind.split(';').next().unwrap_or_default();
            let known: Option<String> =
                client.function("mimetypes:guess_extension", [kind]).await?;
            end = known
                .filter(|end| !end.is_empty())
                .unwrap_or_else(|| ".bin".to_owned());
        }
        let place = save(client, data, &end).await?;
        Ok(Some((place, name)))
    };
    let found = found.await;
    scope.leave(found).await
}

/// Writes the file under a new name in the folder for such files. Its real name goes with the message.
async fn save(client: &Live<'_>, data: Option<Live<'_>>, ending: &str) -> Step<String> {
    let make = client.other("gateway.relay.media:tempfile.mkstemp");
    let named = json!({"prefix": "relay_media_", "suffix": ending});
    let Tuple {
        items: (file, path),
    }: Tuple<(i64, String)> = make.call_named("", (), named).await?;
    let open = client.other("gateway.relay.media:os.fdopen");
    let scope = open.open("", (file, "wb"), json!({})).await?;
    let done = async { scope.object()?.call::<Value>("write", [data]).await }.await;
    scope.leave(done).await?;
    Ok(path)
}

/// The name of a file in the line `Content-Disposition`. The name with a charset is the better one.
async fn name_in_header(any: &Live<'_>, header: &str) -> Step<String> {
    if header.is_empty() {
        return Ok(String::new());
    }
    let read = async {
        let message = any.other("email.message:Message").part_of("", ()).await?;
        message.put("", "Content-Disposition", header).await?;
        let named = json!({"header": "content-disposition"});
        message
            .call_named::<Option<Vec<Tuple<(String, Value)>>>>("get_params", (), named)
            .await
    };
    let classes = [
        "builtins:ValueError",
        "builtins:TypeError",
        "builtins:IndexError",
    ];
    let parts = match read.await {
        Ok(parts) => parts.unwrap_or_default(),
        Err(error) if is_a(any, &error, &classes).await? => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let (mut plain, mut extended) = (String::new(), String::new());
    for part in parts.into_iter().skip(1) {
        let (key, value) = part.items;
        if key.to_lowercase() != "filename" {
            continue;
        }
        if value.get("$tuple").is_some() {
            if extended.is_empty() {
                extended = any
                    .function("email.utils:collapse_rfc2231_value", [value])
                    .await?;
            }
        } else if plain.is_empty() {
            plain = any.function("email.utils:unquote", [value]).await?;
        }
    }
    let name = if extended.is_empty() { plain } else { extended };
    any.function("gateway.relay.media:clean_attachment_filename", [name])
        .await
}
