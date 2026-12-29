//! The home of a command that works on the files of a profile without a gateway.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use ferrmes_storage::{StoreAdmin, StoreError, StoreOptions};
use tracing::level_filters::LevelFilter;

use super::{
    config::Config,
    home::{HomeSources, profile_name},
    privacy,
};
use crate::logging::Log;

/// A profile, as one command sees it. The log of the process begins with it.
pub(crate) struct CommandHome {
    /// The path as the person gave it.
    pub(crate) given: PathBuf,
    /// The same folder without links. Hermes shows this path for the store.
    pub(crate) path: PathBuf,
    pub(crate) options: StoreOptions,
    /// It writes its last lines when it goes away.
    _log: Log,
}

impl CommandHome {
    pub(crate) async fn open(sources: HomeSources) -> Result<Self, String> {
        let given = sources.setup_path().await?;
        let (config, log) = read_config_and_start_log(&given).await;
        let path = fs::canonicalize(&given).unwrap_or_else(|_| given.clone());
        let options = options(&path, &config);
        Ok(Self {
            given,
            path,
            options,
            _log: log,
        })
    }

    pub(crate) fn store_path(&self) -> PathBuf {
        self.path.join("state.db")
    }

    pub(crate) fn admin(&self) -> Result<StoreAdmin, StoreError> {
        StoreAdmin::new(self.store_path(), self.options.clone())
    }
}

/// Begins the log of a command that needs no store.
pub(crate) async fn start_log(home: &Path) -> Log {
    read_config_and_start_log(home).await.1
}

async fn read_config_and_start_log(home: &Path) -> (Config, Log) {
    let config = Config::read(home)
        .await
        .unwrap_or_else(|_| Config::without_files());
    let is_managed = privacy::is_managed(home, |name| env::var(name).ok());
    let log = Log::start(home, is_managed, config.log(), LevelFilter::OFF);
    (config, log)
}

/// The options of a profile, which can be the one in `ours`. A profile without settings uses those of the one in `ours`, but
/// not its provider.
pub(super) async fn options_for(home: &Path, ours: &StoreOptions) -> StoreOptions {
    if !home.join("config.yaml").exists() {
        return StoreOptions {
            profile: Some(profile_name(home).to_owned()),
            home: Some(home.to_owned()),
            database: ours.database.clone().for_a_home_without_settings(),
            opened_by: ours.opened_by,
        };
    }
    let config = Config::read(home).await;
    let options = options(home, &config.unwrap_or_else(|_| Config::without_files()));
    if fs::canonicalize(home).ok() == ours.home {
        return options;
    }
    StoreOptions {
        database: options.database.for_another_home(),
        ..options
    }
}

fn options(home: &Path, config: &Config) -> StoreOptions {
    StoreOptions {
        profile: Some(profile_name(home).to_owned()),
        home: Some(home.to_owned()),
        database: config.database(home),
        opened_by: Some("profile_scope"),
    }
}
