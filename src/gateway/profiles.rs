//! All profiles of the user, for a command that works on their files.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use ferrmes_channels::{is_live_profile, live_profiles};
use ferrmes_storage::{os_error, profiles::Profile};
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;

use super::{
    command::{CommandHome, options_for},
    config::{Environment, is_no, is_standalone, is_yes, settings_alone},
    home::{DEFAULT_PROFILE, ProfileHome, named_profile, root_of},
    ownership::{RunningGateway, read_state},
};

/// The profiles of the user, first the default one.
pub(crate) struct Profiles {
    pub(crate) all: Vec<Profile>,
    /// The gateway of the default profile serves all of them.
    pub(crate) is_shared: bool,
}

impl Profiles {
    /// Finds the profiles that exist. The options of a profile without settings are those of `home`.
    pub(crate) async fn find(home: &CommandHome) -> Result<Self, String> {
        let root = root_of(&home.given);
        let named = named_homes(&root, &home.given)?;
        let env = Environment::read(&home.given).await.unwrap_or_default();
        let is_shared = is_shared(&root, &env);
        let mut all = Vec::with_capacity(named.len() + 1);
        all.push(Profile {
            name: DEFAULT_PROFILE.to_owned(),
            options: options_for(&root, &home.options).await,
            is_standalone: false,
            home: root,
        });
        for (name, path) in named {
            all.push(Profile {
                options: options_for(&path, &home.options).await,
                is_standalone: has_own_gateway(&path),
                home: path,
                name,
            });
        }
        Ok(Self { all, is_shared })
    }

    /// The number of the gateway of each profile that has one now.
    pub(crate) fn with_gateway(&self) -> Vec<(&str, i64)> {
        let gateway = |profile: &Profile| Some(gateway_of(&profile.home)?.pid);
        self.all
            .iter()
            .filter_map(|profile| Some((profile.name.as_str(), gateway(profile)?)))
            .collect()
    }
}

fn gateway_of(home: &Path) -> Option<RunningGateway> {
    RunningGateway::find(&ProfileHome::existing(home)?)
}

fn named_homes(root: &Path, given: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let profiles = root.join("profiles");
    let names = match live_profiles(&profiles) {
        // A plugin can run a profile that sees no other one.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let own = named_profile(given).filter(|(own_root, _)| {
                fs::canonicalize(own_root).ok() == fs::canonicalize(root).ok()
            });
            let Some((_, name)) = own else {
                return Err(os_error(&error, &[&profiles]));
            };
            let is_live = is_live_profile(&profiles, name);
            is_live.then(|| name.to_owned()).into_iter().collect()
        }
        names => names.map_err(|error| os_error(&error, &[&profiles]))?,
    };
    let home = |name: String| (name.clone(), profiles.join(name));
    Ok(names.into_iter().map(home).collect())
}

/// A gateway that runs knows it. Else only a setting says it, and a missing one means no: each profile can have a gateway
/// of its own then.
fn is_shared(root: &Path, env: &Environment) -> bool {
    if gateway_of(root).is_some()
        && let Some(state) = read_state(root)
        && let Some(served) = state["served_profiles"].as_array()
    {
        return !served.is_empty();
    }
    if let Some(text) = env.get("GATEWAY_MULTIPLEX_PROFILES") {
        // A `false` of an older version has no effect any more in Hermes: the gateway serves all profiles then too.
        if is_yes(&text) || is_no(&text) {
            return true;
        }
        tracing::warn!(
            target: "gateway.config",
            "Ignoring unrecognized GATEWAY_MULTIPLEX_PROFILES={} (expected one of ['1', 'on', 'true', 'yes'] or ['0', \
             'false', 'no', 'off']); falling back to config.yaml.",
            str_repr(text.as_str()),
        );
    }
    let is_set = |setting: Option<&Yaml>| setting.is_some_and(|setting| *setting != Yaml::Null);
    settings_alone(root).is_ok_and(|settings| {
        let section = settings.get("gateway");
        is_set(settings.get("multiplex_profiles"))
            || is_set(section.and_then(|section| section.get("multiplex_profiles")))
    })
}

fn has_own_gateway(home: &Path) -> bool {
    settings_alone(home)
        .inspect_err(|kind| {
            tracing::warn!(
                target: "hermes_cli.profiles",
                "Cannot read gateway.standalone from {} ({kind}); treating as not standalone",
                home.join("config.yaml").display(),
            );
        })
        .is_ok_and(|settings| is_standalone(&settings))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// `own_profile_dir_when_unlistable` in `hermes_cli/profiles_run_elsewhere.py` of Hermes. The answers are those of
    /// `hermes sessions repair-profiles` from both homes.
    #[test]
    fn a_profile_that_sees_no_other_one_finds_itself() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        let profiles = root.join("profiles");
        for name in ["acme", "beta"] {
            fs::create_dir_all(profiles.join(name))?;
            fs::write(profiles.join(name).join("SOUL.md"), "x")?;
        }
        fs::create_dir(profiles.join("empty"))?;
        let acme = ("acme".to_owned(), profiles.join("acme"));
        let beta = ("beta".to_owned(), profiles.join("beta"));
        assert_eq!(named_homes(root, root), Ok(vec![acme.clone(), beta]));

        fs::set_permissions(&profiles, fs::Permissions::from_mode(0o111))?;
        let from = |home: &Path| named_homes(root, home);
        let found = [&acme.1, &profiles.join("empty"), root].map(from);
        fs::set_permissions(&profiles, fs::Permissions::from_mode(0o755))?;
        let refusal = format!("[Errno 13] Permission denied: '{}'", profiles.display());
        assert_eq!(found, [Ok(vec![acme]), Ok(vec![]), Err(refusal)]);
        Ok(())
    }
}
