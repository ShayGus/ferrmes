//! Work without a person: timed jobs, workers and rooms.

mod boards;
mod cron;
mod detached;
mod goals;
mod tools;
mod wake;
mod wakes;
mod workers;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    boards::claims::RULES,
    boards::collect::RULES,
    boards::common::RULES,
    boards::deliver::RULES,
    boards::dispatch::RULES,
    boards::route::RULES,
    boards::settings::RULES,
    boards::watch::RULES,
    boards::words::RULES,
    cron::fire::RULES,
    cron::notices::RULES,
    cron::owner::RULES,
    cron::run::RULES,
    detached::chats::RULES,
    detached::entry::RULES,
    detached::routes::RULES,
    goals::after::RULES,
    goals::beats::RULES,
    goals::judge::RULES,
    goals::managers::RULES,
    goals::notices::RULES,
    goals::repeat::RULES,
    goals::restore::RULES,
    wake::RULES,
    wakes::admit::RULES,
    wakes::cards::RULES,
    wakes::identity::RULES,
    wakes::rotate::RULES,
    wakes::route::RULES,
    wakes::snapshot::RULES,
    wakes::ticks::RULES,
    workers::construct::RULES,
    workers::helpers::RULES,
    workers::request::RULES,
    workers::reserve::RULES,
    workers::route::RULES,
    workers::running::RULES,
];
