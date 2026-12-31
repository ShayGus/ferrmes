//! The settings of `config.yaml` for the parts of the gateway that read the file again while it runs.
//!
//! Implemented in `ferrmes_settings::LiveSettings`.

pub(super) use ferrmes_settings::{LiveSettings, Version, is_ignored, version};

#[cfg(test)]
pub(super) mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, SystemTime},
    };

    use chrono::{DateTime, TimeDelta};
    use ferrmes_yaml::Yaml;
    use serde_json::{Value, json};
    use tracing_subscriber::{
        Layer,
        layer::{Context, SubscriberExt as _},
    };

    use super::*;

    /// Counts the warnings about a damaged copy.
    #[derive(Default)]
    pub(in crate::gateway) struct Warnings(AtomicUsize);

    impl<S: tracing::Subscriber> Layer<S> for &'static Warnings {
        fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
            if event.metadata().target() == "hermes_cli.config_backups" {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    impl Warnings {
        /// The number of warnings of the work.
        fn of<T>(work: impl FnOnce() -> T) -> (T, usize) {
            let (warnings, subscriber) = Self::counter();
            let result = tracing::dispatcher::with_default(&subscriber, work);
            (result, warnings.count())
        }

        /// The subscriber that counts them.
        pub(in crate::gateway) fn counter() -> (&'static Self, tracing::Dispatch) {
            let warnings: &'static Self = Box::leak(Box::default());
            let subscriber = tracing_subscriber::registry().with(warnings);
            (warnings, subscriber.into())
        }

        pub(in crate::gateway) fn count(&self) -> usize {
            self.0.load(Ordering::Relaxed)
        }
    }

    /// Intent: the review of the plugin base, a `config.yaml` that is only a list or a text. The gateway keeps the plugins
    /// of the good copy for as long as Hermes does, and leaves the copy that Hermes leaves for the next start. Also
    /// ferrmes-1ca.2.5: each reader warns of a damaged copy as often as the one of Hermes. The answers come from `in_looks`
    /// in `test-kit/gateway_oracle.py`.
    #[test]
    fn each_reader_keeps_the_settings_and_warns_as_in_hermes() {
        let cases: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/cases.json")).unwrap();
        let answers: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/looks.json")).unwrap();
        let cases = cases["looks"].as_array().unwrap();
        assert_eq!(cases.len(), answers.len());
        for (case, answer) in cases.iter().zip(&answers) {
            assert_eq!(&looks_at(case), answer);
        }
    }

    #[test]
    fn a_restored_copy_counts_at_the_next_read_as_in_hermes() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let copies = home.join("backups/config");
        fs::create_dir_all(&copies).unwrap();
        fs::write(home.join("config.yaml"), "broken: [\n").unwrap();
        fs::write(
            copies.join("config.yaml.good.20260101-000000"),
            "plugins: {enabled: [older]}\n",
        )
        .unwrap();
        let newest = copies.join("config.yaml.good.20260102-000000");
        let settings = LiveSettings::new(|_| ());
        let restored = "plugins: {enabled: [restored]}\n";
        let copies = [
            "broken: [\n",
            "broken: [\n",
            "broken: [\n",
            restored,
            "broken: [\n",
        ];
        let verdicts = copies.map(|copy| {
            fs::write(&newest, copy).unwrap();
            let (look, warnings) = Warnings::of(|| settings.look_anew(home, true));
            json!({"enabled": enabled_in(look.settings.as_deref()), "backup_warnings": warnings})
        });
        let saved: Value = serde_json::from_str(include_str!(
            "../../crates/plugins/tests/hermes/python_runtime.json"
        ))
        .unwrap();
        assert_eq!(json!(verdicts), saved["settings_reads"]);
    }

    fn enabled_in(settings: Option<&Yaml>) -> Value {
        let enabled = || Some(settings?.get("plugins")?.get("enabled")?.to_json());
        enabled().into()
    }

    fn looks_at(case: &Value) -> Value {
        let home = tempfile::tempdir().unwrap();
        let (home, path) = (home.path(), home.path().join("config.yaml"));
        let copies = home.join("backups/config");
        fs::create_dir_all(&copies).unwrap();
        let name = |number| copies.join(format!("config.yaml.good.20260101-{number:06}"));
        let mut newest = None;
        for (number, text) in (0..).zip(case["copies"].as_array().unwrap()) {
            fs::write(name(number), text.as_str().unwrap()).unwrap();
            newest = text.as_str().map(str::to_owned);
        }
        let settings = LiveSettings::new(|_| ());
        let looks = (100..).zip(case["looks"].as_array().unwrap());
        let looks = looks.map(|(number, look)| {
            match look.get("text") {
                Some(Value::String(text)) => {
                    fs::write(&path, text).unwrap();
                    // Two writes in the same moment can leave the same times.
                    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(number);
                    let file = fs::File::options().write(true).open(&path).unwrap();
                    file.set_modified(time).unwrap();
                }
                Some(_) if path.exists() => fs::remove_file(&path).unwrap(),
                _ => {}
            }
            let last = version(&path).map_or(DateTime::UNIX_EPOCH, |version| {
                DateTime::from_timestamp(version[2], version[3].try_into().unwrap()).unwrap()
            });
            let now = last + TimeDelta::seconds(look["age"].as_i64().unwrap());
            let mut copy = |is_needed, number| {
                if is_needed {
                    fs::copy(&path, name(number)).unwrap();
                    newest = fs::read_to_string(&path).ok();
                }
            };
            let ((found, needs_copy), plugins) = Warnings::of(|| settings.look_at(home, now));
            copy(needs_copy, 2 * number);
            let (look, others) = Warnings::of(|| settings.look_anew(home, true));
            copy(look.needs_copy, 2 * number + 1);
            let ((), skills) = Warnings::of(|| settings.look_for_skills(home, now));
            json!({
                "enabled": enabled_in(found.as_deref()),
                "newest_copy": newest,
                "warnings": {"plugins": plugins, "others": others, "skills": skills},
            })
        });
        json!({"name": case["name"], "looks": looks.collect::<Vec<_>>()})
    }
}
