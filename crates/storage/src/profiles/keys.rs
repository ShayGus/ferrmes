//! The profile in the key of a chat, as `persistence/core/keys.py` of Hermes reads it.

/// A gateway that served only its own profile gave each key this start, whatever its profile was.
pub(super) const LEGACY: &str = "agent:main:";

/// The profile that owns the key. A key of another form has none.
pub(super) fn key_profile(key: &str) -> Option<&str> {
    let (name, _) = key.strip_prefix("agent:")?.split_once(':')?;
    match name {
        "" => None,
        "main" => Some("default"),
        "main~" => Some("main"),
        name => Some(name),
    }
}

/// The start of each key of a profile. `~` cannot be in the name of a profile, so the one with the name `main` has
/// keys of its own.
pub(super) fn namespace(profile: &str) -> String {
    match profile {
        "" | "default" => "agent:main".to_owned(),
        "main" => "agent:main~".to_owned(),
        name => format!("agent:{name}"),
    }
}
