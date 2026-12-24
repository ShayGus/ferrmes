//! What the gateway of this computer writes about itself, so that another one finds it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{GATEWAY, meeting};
use crate::gateway::{
    python::{is_true, quoted, str_of},
    rules::{
        Answer, HermesError, Rule,
        values::{Record, Tuple},
    },
};

const RECORD: &str = meeting!("HostRecord");
const ROLES: [&str; 3] = [GATEWAY, "serve", "desktop-serve"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(meeting!("HostRecord.to_json"), &[], |call| {
        let record: Record<HostRecord> = call.get("self")?;
        Some(record.fields.to_json().into())
    }),
    Rule::plain(meeting!("HostRecord.from_json"), &[], |call| {
        let content: Value = call.get("payload")?;
        let record = content.as_object().and_then(HostRecord::read);
        Some(json!(record).into())
    }),
    Rule::plain(meeting!("_validated_role"), &[], |call| {
        let role: String = call.get("role")?;
        let role = if ROLES.contains(&role.as_str()) {
            Ok(role)
        } else {
            let text = format!("unknown host role: {}", quoted(&role));
            Err(HermesError::new("builtins:ValueError", text))
        };
        Some(Answer::result(role))
    }),
    Rule::plain(meeting!("dial_host"), &[], |call| {
        let record: Record<HostRecord> = call.get("record")?;
        Some(record.fields.address().into())
    }),
    Rule::plain(meeting!("describe"), &[], |call| {
        let record: Record<HostRecord> = call.get("record")?;
        Some(record.fields.describe().into())
    }),
];

/// The record of the program that has a role on this computer.
#[derive(Deserialize, Serialize)]
struct HostRecord {
    role: String,
    pid: Value,
    create_time: Option<f64>,
    host: String,
    port: Option<i64>,
    protocol_version: Value,
    token_fingerprint: String,
    /// The profiles that the program serves, not only the one that started it.
    profiles: Tuple<Vec<String>>,
    updated_at: String,
    home: String,
    start_time: Option<i64>,
    boot_epoch: String,
}

impl HostRecord {
    fn to_json(&self) -> Value {
        json!({
            "role": self.role,
            "home": self.home,
            "pid": self.pid,
            "createTime": self.create_time,
            "startTime": self.start_time,
            "bootEpoch": self.boot_epoch,
            "host": self.host,
            "port": self.port,
            "protocolVersion": self.protocol_version,
            "tokenFingerprint": self.token_fingerprint,
            "profiles": self.profiles.items,
            "updatedAt": self.updated_at,
        })
    }

    /// The record in a file. There is none without a number of a program and a known role.
    fn read(content: &Map<String, Value>) -> Option<Record<Self>> {
        let text = |name: &str| {
            let text = content.get(name).filter(|text| is_true(text));
            text.map_or_else(String::new, str_of)
        };
        let number_in = |name: &str| content.get(name).and_then(whole);
        let role = content.get("role")?.as_str()?;
        number_in("pid").filter(|pid| *pid > 0)?;
        if !ROLES.contains(&role) {
            return None;
        }
        let start_time = content.get("startTime").and_then(Value::as_i64);
        let version = content.get("protocolVersion").cloned();
        let profiles = content.get("profiles").and_then(Value::as_array);
        let create_time = content.get("createTime");
        let fields = Self {
            role: role.to_owned(),
            pid: content.get("pid").cloned().unwrap_or_default(),
            create_time: create_time.and_then(number),
            host: text("host"),
            port: number_in("port").filter(|port| (1..=65535).contains(port)),
            protocol_version: version
                .filter(|version| whole(version).is_some())
                .unwrap_or_else(|| json!(0)),
            token_fingerprint: text("tokenFingerprint"),
            profiles: Tuple {
                items: profiles
                    .into_iter()
                    .flatten()
                    .filter_map(|name| Some(name.as_str()?.to_owned()))
                    .collect(),
            },
            updated_at: text("updatedAt"),
            home: text("home"),
            start_time: start_time.filter(|time| *time > 0),
            boot_epoch: text("bootEpoch"),
        };
        let class = RECORD.to_owned();
        Some(Record { class, fields })
    }

    /// The address to connect to. A program that listens everywhere is on this computer too.
    fn address(&self) -> &str {
        match self.host.as_str() {
            "" | "0.0.0.0" | "::" | "*" => "127.0.0.1",
            host => host,
        }
    }

    fn describe(&self) -> String {
        let id = str_of(&self.pid);
        let host = Some(self.host.as_str()).filter(|host| !host.is_empty());
        let host = host.unwrap_or("127.0.0.1");
        let port = self.port.filter(|port| *port != 0);
        let place = port.map_or("no bound port".to_owned(), |port| format!("{host}:{port}"));
        let profiles = if self.profiles.items.is_empty() {
            "unknown".to_owned()
        } else {
            self.profiles.items.join(", ")
        };
        format!("PID {id} ({place}; profiles: {profiles})")
    }
}

/// A whole number of Python. `True` is one too.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(yes) => Some(i64::from(*yes)),
        value => value.as_i64(),
    }
}

/// The same as `float(value)` for a number.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(yes) => Some(f64::from(u8::from(*yes))),
        value => value.as_f64(),
    }
}
