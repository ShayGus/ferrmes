//! `/browser` of a terminal: the agent takes the browser of the person, over the debug port of the browser.

use serde_json::{Value, json};

use super::{
    super::step::{Step, except, is_a, new, read},
    Request,
};
use crate::gateway::{
    python,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_.browser.manage", |call| {
        manage(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_browser:_cdp_http_reachable", |call| {
        answers(&Live::argument(&call, "parsed"), call.get("timeout")?).await
    }),
    function!(
        "tui_gateway.methods_browser:_reap_profile_browsers",
        |call| { close(&Live::name(&call, "hermes_constants:hermes_home_key")).await }
    ),
];

/// The address that a browser has if the person names none.
const NORMAL: &str = "hermes_cli.browser_connect:DEFAULT_BROWSER_CDP_URL";
const USE: &str = "browser.session_cdp:set_live_cdp_override";
/// The path of one page of a browser. Such an address is complete.
const ONE_PAGE: &str = "/devtools/browser/";

async fn manage(request: &Request<'_>) -> Step<Value> {
    let action = request
        .params
        .get("action")
        .cloned()
        .unwrap_or_else(|| "status".into());
    match action.as_str() {
        Some("status") => {
            // It is `tui_gateway.methods_browser:_resolve_browser_cdp_url` of Hermes. It asks no browser, so it is fast.
            let address = "browser.session_cdp:get_cdp_override_raw";
            let address: Value = request.any.function(address, ()).await?;
            Ok(request.ok(json!({"connected": is_true(&address), "url": address})))
        }
        Some("disconnect") => leave(request).await,
        Some("connect") => connect(request).await,
        _ => Ok(request.no(4015, format!("unknown action: {}", python::str_of(&action)))),
    }
}

/// Closes the browsers of this profile. Another profile keeps its own.
async fn close(any: &Live<'_>) -> Step<Value> {
    let home: Value = any.function("hermes_constants:hermes_home_key", ()).await?;
    any.other("browser.session_lifecycle:cleanup_profile_browsers")
        .make("", [home])
        .await?;
    Ok(Value::Null)
}

/// It is `tui_gateway.methods_browser:_browser_disconnect` of Hermes. A tool can open a browser during the change, so
/// it closes them before and after it.
async fn leave(request: &Request<'_>) -> Step<Value> {
    except(close(&request.any).await)?.ok();
    request.any.other(USE).make("", [Value::Null]).await?;
    except(close(&request.any).await)?.ok();
    Ok(request.ok(json!({"connected": false})))
}

/// An address of a browser in its parts.
struct Address<'a> {
    parsed: Live<'a>,
    scheme: String,
    host: String,
    path: String,
}

impl<'a> Address<'a> {
    async fn of(any: &Live<'a>, address: &str) -> Step<Self> {
        let parsed = any
            .other("urllib.parse:urlparse")
            .part_of("", [address])
            .await?;
        let Tuple { items }: Tuple<(String, Option<String>, String)> =
            read(&parsed, &["scheme", "hostname", "path"]).await?;
        let (scheme, host, path) = items;
        Ok(Self {
            parsed,
            scheme,
            host: host.unwrap_or_default(),
            path,
        })
    }

    async fn port(&self) -> Step<Option<i64>> {
        self.parsed.field("port").await
    }

    /// It is `tui_gateway.methods_browser:_is_default_local_cdp` of Hermes: whether it is the normal address on this
    /// computer.
    async fn is_normal(&self) -> Step<bool> {
        if !matches!(self.scheme.as_str(), "http" | "ws")
            || !matches!(self.host.as_str(), "127.0.0.1" | "localhost")
            || !matches!(self.path.as_str(), "" | "/" | "/json" | "/json/version")
        {
            return Ok(false);
        }
        match self.port().await {
            Ok(port) => Ok(port == Some(9222)),
            Err(error) if error.is("builtins:ValueError") => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// What the terminal shows while it waits for the browser.
struct Notes<'a> {
    show: Live<'a>,
    chat: Value,
    texts: Vec<String>,
}

impl Notes<'_> {
    async fn add(&mut self, text: String, level: &str) -> Step<()> {
        // Without a chat, the terminal shows the texts of the answer.
        if is_true(&self.chat) {
            let note = json!({"message": text, "level": level});
            self.show
                .call::<Value>("", ("browser.progress", &self.chat, note))
                .await?;
        }
        self.texts.push(text);
        Ok(())
    }
}

/// It is `tui_gateway.methods_browser:_browser_connect` of Hermes.
async fn connect(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let normal: String = any.other(NORMAL).field("").await?;
    let wish = request.get("url");
    if !wish.is_null() && !wish.is_string() {
        let kind = python::class_name(wish);
        return Ok(request.no(4015, format!("browser url must be a string, got {kind}")));
    }
    let wish = python::strip(wish.as_str().unwrap_or_default());
    let mut url = if wish.is_empty() {
        normal.clone()
    } else {
        wish.to_owned()
    };
    let full = if url.contains("://") {
        url.clone()
    } else {
        format!("http://{url}")
    };
    let mut address = Address::of(any, &full).await?;
    if !matches!(address.scheme.as_str(), "http" | "https" | "ws" | "wss") {
        return Ok(request.no(4015, format!("unsupported browser url: {url}")));
    }
    if address.host.is_empty() {
        return Ok(request.no(4015, format!("missing host in browser url: {url}")));
    }
    let is_safe = matches!(address.scheme.as_str(), "https" | "wss");
    let mut port = match address.port().await {
        Ok(port) => port
            .filter(|port| *port != 0)
            .unwrap_or(if is_safe { 443 } else { 80 }),
        Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => {
            return Ok(request.no(4015, format!("invalid port in browser url: {url}")));
        }
        Err(error) => return Err(error),
    };
    if address.is_normal().await? {
        url = normal;
        address = Address::of(any, &url).await?;
        port = address
            .port()
            .await?
            .filter(|port| *port != 0)
            .unwrap_or(9222);
    }
    let chat = request.get("session_id");
    let mut notes = Notes {
        show: request.server("_emit"),
        chat: if is_true(chat) {
            chat.clone()
        } else {
            "".into()
        },
        texts: Vec::new(),
    };
    let found = find(request, &mut url, address, port, &mut notes).await;
    let address = match except(found)? {
        Ok(Ok(address)) => address,
        Ok(Err(answer)) => return Ok(answer),
        Err(error) => return Ok(request.no(5031, error.text())),
    };
    let mut answer = json!({"connected": true, "url": address});
    if !notes.texts.is_empty() {
        answer["messages"] = notes.texts.into();
    }
    Ok(request.ok(answer))
}

/// Looks for the browser and takes it. An `Err` in the result is the answer that it is not there.
async fn find(
    request: &Request<'_>,
    url: &mut String,
    mut address: Address<'_>,
    port: i64,
    notes: &mut Notes<'_>,
) -> Step<Result<String, Value>> {
    let any = &request.any;
    let is_page = |address: &Address<'_>| address.path.starts_with(ONE_PAGE);
    if matches!(address.scheme.as_str(), "ws" | "wss") && is_page(&address) {
        // A hosted browser has no other pages, so only a connection can show that it is there.
        let open = any.other("socket:create_connection");
        let args = [Tuple {
            items: (&address.host, port),
        }];
        match open.part_of_named("", args, json!({"timeout": 2.0})).await {
            Ok(open) => drop(open.make("close", ()).await?),
            Err(error) if is_a(any, &error, &["builtins:OSError"]).await? => {
                let error = error.text();
                let error = format!("could not reach browser CDP at {url}: {error}");
                return Ok(Err(request.no(5031, error)));
            }
            Err(error) => return Err(error),
        }
    } else if address.is_normal().await? {
        let Some(found) = start(any, port, notes).await? else {
            let none = json!({"connected": false, "url": url, "messages": notes.texts});
            return Ok(Err(request.ok(none)));
        };
        address = Address::of(any, &found).await?;
        *url = found;
    } else {
        let answers = request.server("_cdp_http_reachable");
        let is_there: Value = answers.call("", [&address.parsed]).await?;
        if !is_true(&is_there) {
            return Ok(Err(
                request.no(5031, format!("could not reach browser CDP at {url}"))
            ));
        }
    }
    let short = if is_page(&address) {
        address.parsed.call("geturl", ()).await?
    } else {
        let none = json!({"path": "", "params": "", "query": "", "fragment": ""});
        let short = address.parsed.part_of_named("_replace", (), none).await?;
        short.call::<String>("geturl", ()).await?
    };
    let close = request.server("_reap_profile_browsers");
    close.make("", ()).await?;
    any.other(USE).make("", [&short]).await?;
    close.make("", ()).await?;
    Ok(Ok(short))
}

/// It is `tui_gateway.methods_browser:_connect_local_default` of Hermes: finds a browser on this computer, or starts
/// one.
async fn start(any: &Live<'_>, port: i64, notes: &mut Notes<'_>) -> Step<Option<String>> {
    const FIND: &str = "hermes_cli.browser_connect:discover_local_cdp_url";

    let of = |name: &str| any.other(&format!("hermes_cli.browser_connect:{name}"));
    let system: Value = any.function("platform:system", ()).await?;
    let find = any.other(FIND);
    let named = json!({"timeout": 2.0});
    if let Some(found) = find.call_named::<Option<String>>("", [port], named).await? {
        let text = format!("Chromium-family browser is already listening at {found}");
        notes.add(text, "info").await?;
        return Ok(Some(found));
    }
    let mut new_port = port;
    let is_used: Value = of("local_port_in_use").call("", [port]).await?;
    if is_true(&is_used) {
        new_port = of("find_free_debug_port").call("", [port]).await?;
        let text = format!(
            "Port {port} is occupied by another application that isn't a CDP browser (an IDE debugger or dev server \
             may be using it) \u{2014} launching a debug browser on port {new_port} instead..."
        );
        notes.add(text, "info").await?;
    } else {
        let text = "Chromium-family browser isn't running with remote debugging \u{2014} attempting to launch...";
        notes.add(text.to_owned(), "info").await?;
    }
    let launch = of("launch_chrome_debug")
        .part_of("", (new_port, &system))
        .await?;
    if launch.field::<bool>("launched").await? {
        // The terminal does not wait longer than this for an answer.
        let find = new(
            "functools:partial",
            (&find, new_port),
            json!({"timeout": 1.0}),
        );
        let found: Option<String> = any
            .function("agent.deadline:poll_until", (find, 10.0, 0.5))
            .await?;
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            let text = format!("Chromium-family browser launched and listening on port {new_port}");
            notes.add(text, "info").await?;
            return Ok(Some(found));
        }
    }
    let hint: Option<String> = launch.field("hint").await?;
    let command: Option<String> = of("manual_chrome_debug_command")
        .call("", (new_port, &system))
        .await?;
    let mut lines: Vec<_> = hint.into_iter().filter(|hint| !hint.is_empty()).collect();
    if let Some(command) = command.filter(|command| !command.is_empty()) {
        let text =
            "Start a Chromium-family browser with remote debugging, then retry /browser connect:";
        lines.extend([text.to_owned(), command]);
    } else {
        let none = "No supported Chromium-family browser executable was found in this environment.";
        let text = format!(
            "Install one or start a Chromium-family browser with --remote-debugging-port={new_port}, then retry \
             /browser connect."
        );
        lines.extend([none.to_owned(), text]);
    }
    let end = "Browser not connected \u{2014} start a Chromium-family browser with remote debugging and retry /browser \
               connect";
    lines.push(end.to_owned());
    for line in lines {
        notes.add(line, "error").await?;
    }
    Ok(None)
}

/// Whether a browser answers at this address.
async fn answers(address: &Live<'_>, timeout: f64) -> Step<Value> {
    let Tuple {
        items: (scheme, place),
    }: Tuple<(String, String)> = read(address, &["scheme", "netloc"]).await?;
    let scheme = match scheme.as_str() {
        "ws" => "http",
        "wss" => "https",
        other => other,
    };
    let root = format!("{scheme}://{place}");
    let root = root.trim_end_matches('/');
    let open = address.other("urllib.request:urlopen");
    for page in [format!("{root}/json/version"), format!("{root}/json")] {
        let ask = async {
            let page = open.open("", [page], json!({"timeout": timeout})).await?;
            let status = (page.object()?, "status", 200);
            let status = address.function::<i64>("builtins:getattr", status).await;
            page.leave(status).await
        };
        if except(ask.await)?.is_ok_and(|status| (200..300).contains(&status)) {
            return Ok(true.into());
        }
    }
    Ok(false.into())
}
