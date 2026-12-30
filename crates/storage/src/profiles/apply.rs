//! Does the repairs of a plan.

use tracing::warn;

use super::{
    Applied, Counts, DEFAULT, Failure, Fix, LOG, RepairPlan, WriteFile, json_files,
    keys::namespace, store::Route,
};
use crate::{StoreError, backup::quick_snapshot, hermes_format::show_path};

impl RepairPlan {
    /// First copies the files of each profile, and then does each repair. A repair that fails does not stop the others, and
    /// the next plan has it again.
    pub fn apply(&mut self, write: WriteFile<'_>) -> Applied {
        let mut applied = Applied::default();
        for (profile, store) in self.profiles.iter().zip(&self.stores) {
            if !store.path.exists() {
                continue;
            }
            let snapshot = quick_snapshot(&profile.home, "repair-profiles")
                .inspect_err(|error| {
                    let home = show_path(&profile.home);
                    warn!(target: LOG, "repair-profiles: snapshot of {home} failed: {error}");
                })
                .unwrap_or_default();
            applied.warnings.extend(snapshot.warnings);
            applied.snapshots.push((profile.name.clone(), snapshot.id));
        }
        for at in 0..self.findings.len() {
            let Some(result) = self.fix(at, write) else {
                continue;
            };
            let finding = &self.findings[at];
            match result {
                Ok(counts) => counts.into_iter().for_each(|count| applied.add(count)),
                Err((error, log_error)) => {
                    let (kind, subject) = (finding.kind, &finding.subject);
                    warn!(target: LOG, "repair-profiles: {kind} on {subject} failed\n{log_error}");
                    applied.failures.push(Failure {
                        kind,
                        subject: subject.clone(),
                        error,
                    });
                }
            }
        }
        applied
    }

    /// `None` if the finding has no repair. The error has the name of the class of Python.
    fn fix(&mut self, at: usize, write: WriteFile<'_>) -> Option<Result<Counts, (String, String)>> {
        let finding = &self.findings[at];
        let subject = &finding.subject;
        let stores = &self.stores;
        let one = |name, count: Result<usize, StoreError>| count.map(|count| vec![(name, count)]);
        let result = match finding.fix.as_ref()? {
            Fix::Move(number) => {
                let batch = &mut self.batches[*number];
                let names = [batch.from, batch.to].map(|place| &*self.profiles[place].name);
                return Some(batch.outcome(stores, names, subject));
            }
            Fix::Relabel(place) => one("relabelled", stores[*place].relabel(subject)),
            Fix::SeverParent(place) => one("severed", stores[*place].sever_parent(subject)),
            Fix::Rekey(place) => {
                let profile = &self.profiles[*place].name;
                one("rekeyed", stores[*place].rekey(subject, profile))
            }
            Fix::RekeyReceipt(place) => {
                let profile = &self.profiles[*place].name;
                // The count is the one of the chats, and this chat has its new key already.
                let rekeyed = stores[*place].rekey(subject, profile).map(|_| 1);
                one("receipts_rekeyed", rekeyed)
            }
            Fix::RelabelTopic(place, topic) => stores[*place].relabel_topic(topic),
            Fix::DeleteRoute(
                place,
                Route {
                    scope, session_key, ..
                },
            ) => one(
                "routing_deleted",
                stores[*place].delete_route(scope, session_key),
            ),
            Fix::MoveRoute(place, route) => self.move_route(*place, route),
            Fix::RekeyVoiceMode { owner } => {
                let path = json_files::voice_modes(&self.profiles[0].home);
                json_files::rekey_voice_mode(&path, subject, owner, write)
            }
            Fix::DropFromMirror => {
                let path = json_files::mirror(&self.profiles[0].home);
                json_files::drop_from_mirror(&path, subject, write)
            }
        };
        Some(result.map_err(|error| (error.in_python(), error.in_python_log())))
    }

    /// Reads the route again, because a repair before this one can have given it a new key.
    fn move_route(&self, place: usize, route: &Route) -> Result<Counts, StoreError> {
        let mut keys = vec![route.session_key.clone()];
        let start = namespace(DEFAULT);
        if let Some(tail) = route.session_key.strip_prefix(&start)
            && tail.starts_with(':')
        {
            keys.push(format!("{}{tail}", namespace(&self.profiles[place].name)));
        }
        let Some(route) = self.stores[place].route(&route.scope, &keys)? else {
            return Ok(Vec::new());
        };
        let adopted = self.stores[0].adopt_route(&route)?;
        let deleted = self.stores[place].delete_route(&route.scope, &route.session_key)?;
        Ok(vec![
            ("routing_adopted", adopted),
            ("routing_deleted", deleted),
        ])
    }
}

impl Applied {
    fn add(&mut self, (name, count): (&'static str, usize)) {
        match self.totals.iter_mut().find(|(known, _)| *known == name) {
            Some((_, total)) => *total += count,
            None => self.totals.push((name, count)),
        }
    }
}
