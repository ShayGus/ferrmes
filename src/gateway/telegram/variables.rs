//! The variables of a profile, with the place that each one comes from.

use std::{collections::BTreeMap, env, io, path::Path, sync::Arc};

use ferrmes_channels::env_values;

/// The variables of a profile at one moment.
pub(crate) struct Variables {
    file: BTreeMap<String, String>,
    process: Arc<BTreeMap<String, String>>,
}

impl Variables {
    /// The variables of this process. They stay the same while it runs.
    pub(super) fn of_process() -> Arc<BTreeMap<String, String>> {
        env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect::<BTreeMap<_, _>>()
            .into()
    }

    pub(super) fn now(
        home: &Path,
        managed: Option<&Path>,
        process: &Arc<BTreeMap<String, String>>,
    ) -> io::Result<Self> {
        let mut file = env_values(home, process)?;
        // The file of an administrator replaces the one of the profile.
        if let Some(managed) = managed {
            let mut known = BTreeMap::clone(process);
            known.extend(file.clone());
            file.extend(env_values(managed, &known)?);
        }
        Ok(Self {
            file,
            process: Arc::clone(process),
        })
    }

    /// A value that the owner wrote into `.env`. It wins over `config.yaml`.
    fn chosen(&self, name: &str) -> Option<&str> {
        let value = self.file.get(name)?;
        (!is_blank(value)).then_some(value)
    }

    /// A value that a program gave to this process. `config.yaml` wins over it.
    pub(super) fn inherited(&self, name: &str) -> Option<&str> {
        self.process.get(name).map(String::as_str)
    }

    /// The value of a variable, with the ones that `config.yaml` sets.
    pub(super) fn value(&self, name: &str, bridged: &BTreeMap<&str, String>) -> Option<String> {
        let ours = self
            .chosen(name)
            .or_else(|| bridged.get(name).map(String::as_str));
        let ours = ours.or_else(|| self.file.get(name).map(String::as_str));
        ours.or_else(|| self.inherited(name)).map(str::to_owned)
    }

    pub(super) fn all(&self) -> BTreeMap<String, String> {
        let mut all = BTreeMap::clone(&self.process);
        all.extend(self.file.clone());
        all
    }
}

pub(super) fn is_blank(value: &str) -> bool {
    super::strip(value).is_empty()
}
