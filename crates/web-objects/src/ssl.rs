//! `ssl`: whom a connection trusts.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ferrmes_net::trust::Trust;
use ferrmes_objects::{Args, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use crate::common::{lock, no_field};

pub(crate) const NAMES: Names = &[
    (
        "ssl:create_default_context",
        Native::Function(|args, _| Box::pin(async move { Ok(default_context(&args)) })),
    ),
    (
        "ssl:_create_unverified_context",
        Native::Function(|_, _| {
            Box::pin(async {
                Ok(Context::of(Trust {
                    accepts_any: true,
                    ..Trust::default()
                }))
            })
        }),
    ),
    // It trusts nobody until `load_default_certs`, and here it trusts the system from the start.
    (
        "ssl:SSLContext",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Context::of(Trust::default())) }),
        },
    ),
    ("ssl:PROTOCOL_TLS_CLIENT", Native::Value(|| 16.into())),
    ("ssl:CERT_NONE", Native::Value(|| 0.into())),
    ("ssl:CERT_REQUIRED", Native::Value(|| 2.into())),
];

fn default_context(args: &Args) -> Val {
    let file = args
        .get(1, "cafile")
        .map(|file| PathBuf::from(file.to_text()));
    Context::of(Trust {
        only: file,
        ..Trust::default()
    })
}

/// `ssl.SSLContext`
struct Context(Mutex<Trust>);

impl Context {
    fn of(trust: Trust) -> Val {
        Val::object(Self(Mutex::new(trust)))
    }
}

impl Object for Context {
    fn class(&self) -> &'static str {
        "ssl:SSLContext"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let checks = !lock(&self.0).accepts_any;
        match name {
            "verify_mode" => Some(if checks { 2 } else { 0 }.into()),
            "check_hostname" => Some(checks.into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "verify_mode" => lock(&self.0).accepts_any = value.int() == Some(0),
            // Without the check of the name but with the one of the certificate, everything is checked.
            "check_hostname" => {}
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        [
            "load_verify_locations",
            "load_default_certs",
            "set_default_verify_paths",
            "set_ecdh_curve",
            "set_alpn_protocols",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "load_verify_locations" => {
                    let file = args
                        .get(0, "cafile")
                        .map(|file| PathBuf::from(file.to_text()));
                    lock(&self.0).also.extend(file);
                }
                "set_ecdh_curve" => {
                    lock(&self.0).classic = args.text(0, "name")?.eq_ignore_ascii_case("x25519");
                }
                "load_default_certs" | "set_default_verify_paths" | "set_alpn_protocols" => {}
                _ => return Err(no_field("SSLContext", name)),
            }
            Ok(Val::None)
        })
    }
}

/// `ssl=` or `verify=` as a trust: `False` is no check, a text is the file with the certificates. `None` means that the
/// caller said nothing.
pub fn trust_of(value: Option<&Val>) -> Option<Trust> {
    let value = value?;
    if let Some(context) = value.as_object::<Context>() {
        return Some(lock(&context.0).clone());
    }
    match value {
        Val::Bool(checks) => Some(Trust {
            accepts_any: !checks,
            ..Trust::default()
        }),
        Val::Text(file) => Some(Trust {
            only: Some(PathBuf::from(&**file)),
            ..Trust::default()
        }),
        _ => None,
    }
}
