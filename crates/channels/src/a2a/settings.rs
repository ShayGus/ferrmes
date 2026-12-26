//! Scoped A2A configuration, routed agents and their public cards.
use super::{
    A2aRuntime, LOG,
    protocol::{either, text},
    security::Security,
};
use crate::{
    python::{self, strip, truth},
    url::SplitUrl,
};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};
use tracing::warn;

const DEFAULT_DESCRIPTION: &str = "Hermes Agent — a general-purpose agent reachable over A2A.";

#[derive(Clone)]
pub(super) struct Agent {
    pub slug: String,
    pub path: String,
    pub tenant: String,
    pub profile: String,
    pub local: bool,
    pub timeout: i64,
    pub(super) name: String,
    description: String,
    toolsets: Vec<String>,
}

type Variable = dyn Fn(&str) -> Option<String> + Send + Sync;

#[derive(Clone)]
pub struct A2aSettings {
    pub(super) bots: Vec<String>,
    pub(super) home: PathBuf,
    pub(super) port: i64,
    pub(super) security: Security,
    pub(super) public_url: String,
    variable: std::sync::Arc<Variable>,
    enabled: bool,
    pub(super) root: Agent,
    pub(super) agents: IndexMap<String, Agent>,
}

fn slugs(raw: &str) -> &str {
    let slug = strip(raw).trim_matches('/');
    if matches!(slug, "" | "root" | "default") {
        ""
    } else {
        slug.split('/').next().unwrap_or_default()
    }
}

fn names(raw: &Value) -> Vec<String> {
    match raw {
        Value::String(s) => s
            .split(',')
            .map(strip)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        Value::Array(list) => list.iter().map(python::json_str).collect(),
        Value::Object(map) => map.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

fn profile_agent(key: &str, item: &Value, root: &Agent) -> Option<Agent> {
    if !item.is_object() {
        return None;
    }
    let id = either(&item["slug"], &item["id"]);
    let slug = slugs(if id.is_empty() { key } else { &id });
    if slug.is_empty() {
        return None;
    }
    let path = text(&item["path"]);
    let segment = slugs(if path.is_empty() { slug } else { &path });
    if matches!(segment, "" | "health" | "metrics" | ".well-known") {
        warn!(target:LOG,"A2A: ignoring served agent {} with reserved/invalid path {}",python::str_repr(slug),python::str_repr(segment));
        return None;
    }
    let field = |k: &str, fallback: &str| {
        if truth(&item[k]) {
            python::json_str(&item[k])
        } else {
            fallback.to_owned()
        }
    };
    let profile = field("profile", slug);
    let profile = strip(&profile);
    let local =
        truth(&item["local"]) || matches!(profile, "" | "default") || profile == root.profile;
    let profile = if profile.is_empty() { slug } else { profile };
    let toolsets = ["advertised_toolsets", "toolsets", "capabilities"]
        .into_iter()
        .find_map(|name| truth(&item[name]).then(|| names(&item[name])))
        .unwrap_or_default();
    Some(Agent {
        slug: slug.to_owned(),
        path: format!("/{segment}"),
        tenant: strip(&field("tenant", slug)).to_owned(),
        profile: profile.to_owned(),
        local,
        name: field("name", &format!("Hermes {slug}")),
        description: field(
            "description",
            &format!("Hermes profile '{profile}' exposed over A2A."),
        ),
        timeout: root.timeout,
        toolsets,
    })
}

fn parse_number(value: &Value) -> Result<i64, String> {
    if let Some(s) = value.as_str() {
        return python::parse_int(s)?
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string());
    }
    python::as_integer(value).ok_or_else(|| {
        format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            python::json_type(value)
        )
    })
}

fn load_agents(
    extra: &Value,
    config: &Value,
    root: &Agent,
) -> Result<IndexMap<String, Agent>, String> {
    let mut raw = if truth(&extra["agents"]) {
        &extra["agents"]
    } else {
        &extra["served_agents"]
    };
    if raw.is_null() {
        raw = if truth(&config["a2a_served_agents"]) {
            &config["a2a_served_agents"]
        } else {
            &config["a2a"]["served_agents"]
        };
    }
    let mut agents = IndexMap::new();
    let mut tenants = BTreeMap::<String, String>::new();
    let mut add = |key: &str, item: &Value| -> Result<(), String> {
        if let Some(mut agent) = profile_agent(key, item, root) {
            if !agent.tenant.is_empty() {
                if let Some(existing) = tenants.get(&agent.tenant) {
                    warn!(target:LOG,"A2A: ignoring served agent {} with duplicate tenant {} already used by {}",python::str_repr(&agent.slug),python::str_repr(&agent.tenant),python::str_repr(existing));
                    return Ok(());
                }
                tenants.insert(agent.tenant.clone(), agent.slug.clone());
            }
            if truth(&item["timeout"]) {
                agent.timeout = parse_number(&item["timeout"])?;
            }
            agents.insert(agent.slug.clone(), agent);
        }
        Ok(())
    };
    match raw {
        Value::Object(map) => {
            for (key, item) in map {
                add(key, item)?;
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                add(&i.to_string(), item)?;
            }
        }
        _ => {}
    }
    Ok(agents)
}

fn duration(raw: &str) -> Duration {
    let seconds = python::float(raw).unwrap_or(300.0).max(1.0);
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

impl A2aSettings {
    pub(super) fn timeout(&self) -> Duration {
        duration(&(self.variable)("A2A_REPLY_TIMEOUT").unwrap_or_default())
    }
    pub(super) fn max_turns(&self) -> i64 {
        (self.variable)("A2A_MAX_PINGPONG_TURNS")
            .as_deref()
            .and_then(python::integer)
            .unwrap_or(5)
            .clamp(1, 20)
    }
    pub(super) fn rate_limit(&self) -> usize {
        let raw = (self.variable)("A2A_RATE_LIMIT");
        usize::try_from(
            raw.as_deref()
                .and_then(python::integer)
                .unwrap_or(60)
                .max(1),
        )
        .unwrap_or(usize::MAX)
    }

    /// Capture the credentials and routes of the active profile. `variable` reads that profile's
    /// environment and scoped secrets, including the external fallback. Keep
    /// the reader live for request limits, timeouts and provider fields.
    ///
    /// # Errors
    /// Returns the configuration error when a port or routed timeout is not numeric.
    pub fn read(
        home: PathBuf,
        profile: &str,
        extra: &Value,
        config: &Value,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let get = |key: &str| variable(key).map_or_else(String::new, |s| strip(&s).to_owned());
        let port_env = variable("A2A_PORT").unwrap_or_default();
        let port = if port_env.is_empty() {
            extra.get("port").map_or(Ok(9900), parse_number)?
        } else {
            parse_number(&json!(port_env))?
        };
        let name = get("A2A_AGENT_NAME");
        let name = if name.is_empty() {
            format!(
                "hermes-{}",
                rustix::system::uname().nodename().to_string_lossy()
            )
        } else {
            name
        };
        let timeout = duration(&get("A2A_REPLY_TIMEOUT"));
        let toolsets = if truth(&extra["advertised_toolsets"]) {
            let raw = &extra["advertised_toolsets"];
            let set = if let Some(s) = raw.as_str() {
                s.chars().map(|c| c.to_string()).collect()
            } else {
                names(raw)
            };
            set.iter()
                .map(|s| strip(s))
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        } else {
            names(&json!(get("A2A_ADVERTISED_TOOLSETS")))
        };
        let root = Agent {
            profile: if profile.is_empty() {
                "default"
            } else {
                profile
            }
            .to_owned(),
            local: true,
            slug: String::new(),
            path: String::new(),
            tenant: String::new(),
            name,
            description: variable("A2A_AGENT_DESCRIPTION")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| DEFAULT_DESCRIPTION.to_owned()),
            toolsets,
            timeout: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
        };
        Ok(Self {
            home,
            port,
            security: Security::read(config, &get),
            public_url: get("A2A_PUBLIC_URL"),
            enabled: truth(&extra["enabled"]) || !strip(&port_env).is_empty(),
            variable: std::sync::Arc::new(variable),
            bots: crate::event::bot_users(&extra["bot_users"]),
            agents: load_agents(extra, config, &root)?,
            root,
        })
    }
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn route<'a>(&self, path: &'a str) -> (&Agent, &'a str) {
        for agent in self.agents.values() {
            if let Some(rest) = path.strip_prefix(&agent.path)
                && (rest.is_empty() || rest.starts_with('/'))
            {
                return (agent, rest);
            }
        }
        (&self.root, path)
    }
    pub(super) fn rpc_agent(&self, path: &str, params: &Value) -> Result<&Agent, String> {
        let (agent, _) = self.route(path);
        let tenant = text(&params["tenant"]);
        if agent.slug.is_empty()
            && !tenant.is_empty()
            && let Some(routed) = self.agents.values().find(|a| a.tenant == tenant)
        {
            return Ok(routed);
        }
        if !tenant.is_empty() && !agent.tenant.is_empty() && tenant != agent.tenant {
            return Err(format!(
                "tenant {} does not match routed agent {}",
                python::str_repr(&tenant),
                agent.slug
            ));
        }
        Ok(agent)
    }

    fn agent_url(&self, base: &str, agent: &Agent) -> String {
        let base = strip(base);
        let mut url = if base.is_empty() {
            let host = &self.security.host;
            let address = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.clone()
            };
            format!("http://{address}:{}/", self.port)
        } else {
            base.to_owned()
        };
        if !url.ends_with('/') {
            url.push('/');
        }
        if !agent.path.is_empty() {
            // urljoin resolves a relative directory against the base path.
            if let Ok(parts) = SplitUrl::new(&url)
                && (!parts.query.is_empty() || !parts.fragment.is_empty())
            {
                url.truncate(url.find(['?', '#']).unwrap_or(url.len()));
                url.truncate(url.rfind('/').map_or(0, |i| i + 1));
            }
            url.push_str(agent.path.trim_matches('/'));
            url.push('/');
        }
        url
    }
    pub(super) fn health(&self, agent: &Agent, base: &str, served: bool) -> Value {
        let mut result = json!({"status":"ok","agent":agent.name});
        if served {
            result["served_agents"]=std::iter::once(&self.root).chain(self.agents.values()).map(|a|json!({
                "slug":if a.slug.is_empty(){"default"}else{&a.slug},"name":a.name,"url":self.agent_url(base,a),
                "tenant":(!a.tenant.is_empty()).then_some(&a.tenant),"profile":a.profile,"local":a.local
            })).collect();
        }
        result
    }
    pub(super) fn card(&self, agent: &Agent, base: &str, runtime: &dyn A2aRuntime) -> Value {
        let url = self.agent_url(base, agent);
        let mut interface = json!({"url":url,"protocolBinding":"JSONRPC","protocolVersion":"1.0"});
        if !agent.tenant.is_empty() {
            interface["tenant"] = json!(agent.tenant);
        }
        let org = (self.variable)("A2A_PROVIDER_ORG").unwrap_or_else(|| "Hermes Agent".to_owned());
        let provider = (self.variable)("A2A_PROVIDER_URL").filter(|v| !v.is_empty());
        let mut card = json!({
            "name":agent.name,"description":agent.description,"url":url,"version":"1.0.0",
            "provider":{"organization":org,"url":provider.as_ref().unwrap_or(&url)},
            "supportedInterfaces":[interface],
            "capabilities":{"streaming":agent.local,"pushNotifications":true,"stateTransitionHistory":false,"extendedAgentCard":false},
            "defaultInputModes":["text/plain"],"defaultOutputModes":["text/plain"],
            "skills":skills(runtime.toolsets(),&agent.toolsets),
        });
        if !self.security.localhost_only() {
            card["securitySchemes"] = json!({"bearer":{"type":"http","scheme":"bearer"}});
            card["security"] = json!([{"bearer":[]}]);
        }
        card
    }
}

fn skills(mut registered: BTreeMap<String, Vec<String>>, configured: &[String]) -> Vec<Value> {
    let allowed: BTreeSet<_> = configured.iter().collect();
    registered.retain(|name, _| allowed.is_empty() || allowed.contains(name));
    if registered.is_empty() {
        registered.extend(allowed.into_iter().map(|key| (key.clone(), Vec::new())));
    }
    if registered.is_empty() {
        return vec![
            json!({"id":"general","name":"general","description":"General-purpose conversational agent","tags":["general"]}),
        ];
    }
    registered.into_iter().map(|(name,tools)|{
        let tags=std::iter::once(&name).chain(tools.iter().take(10)).collect::<Vec<_>>();
        json!({"id":format!("toolset.{name}"),"name":name,"description":format!("Hermes '{name}' capabilities"),"tags":tags})
    }).collect()
}

#[test]
fn hermes_skips_duplicate_tenant_before_timeout_conversion() {
    let read = |agents| {
        A2aSettings::read(
            PathBuf::new(),
            "default",
            &json!({"agents":agents}),
            &Value::Null,
            |_| None,
        )
    };
    let first = json!({"slug":"one","tenant":"same","timeout":42});
    let second = json!({"slug":"two","tenant":"same","timeout":"invalid"});
    for agents in [json!([first, second]), json!({"one":first,"two":second})] {
        let settings = read(agents).unwrap();
        assert_eq!(settings.agents.len(), 1);
        assert_eq!(settings.agents["one"].timeout, 42);
    }
    assert!(read(json!([second])).is_err());
}

#[test]
fn hermes_python_timeout_separators() {
    assert_eq!(duration("1_200"), Duration::from_secs(1200));
    assert_eq!(duration("١_٢.٥"), Duration::from_millis(12500));
    assert_eq!(duration("1__2"), Duration::from_secs(300));
}
