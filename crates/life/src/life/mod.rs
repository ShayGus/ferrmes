//! The life of the gateway: how it starts and ends, and what other programs can read about it.

mod backstop;
mod boot;
mod boots;
mod cache_edge;
mod command_line;
mod control;
mod control_server;
mod disk_care;
mod drain;
mod drain_watch;
mod dump;
mod forensics;
mod heartbeat;
mod homes;
mod hooks;
mod housekeeping;
mod idle_chats;
mod idle_exit;
mod idle_gates;
mod idle_restart;
mod integrity;
mod leases;
mod ledger;
mod lock;
mod markers;
mod memory;
mod objects;
mod old_code;
mod old_packages;
mod ownership;
mod pause;
mod process;
mod ready;
mod records;
mod report;
mod resolve;
mod restart;
mod restart_help;
mod running;
mod scopes;
mod sessions_only;
mod spool;
mod stall;
mod start;
mod state;
mod status;
mod status_writer;
mod stop;
mod stuck;
mod suspend;
mod suspend_watch;
mod systemd;
mod takeover;
mod tickets;
mod tokens;
mod watchdog;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    backstop::RULES,
    boot::jobs::RULES,
    boot::program::RULES,
    boot::replace::RULES,
    boot::signals::RULES,
    boot::verbs::RULES,
    boots::RULES,
    cache_edge::RULES,
    command_line::RULES,
    control::RULES,
    control_server::RULES,
    disk_care::RULES,
    drain::RULES,
    drain_watch::RULES,
    idle_chats::RULES,
    idle_exit::RULES,
    idle_gates::RULES,
    scopes::RULES,
    sessions_only::RULES,
    dump::RULES,
    forensics::RULES,
    heartbeat::RULES,
    homes::RULES,
    hooks::RULES,
    housekeeping::RULES,
    spool::RULES,
    stall::RULES,
    idle_restart::RULES,
    integrity::RULES,
    old_code::RULES,
    old_packages::RULES,
    leases::RULES,
    ledger::RULES,
    markers::RULES,
    memory::RULES,
    pause::RULES,
    process::RULES,
    ready::RULES,
    records::RULES,
    resolve::RULES,
    restart::RULES,
    restart_help::RULES,
    running::RULES,
    start::connect::RULES,
    start::crash::RULES,
    start::floods::RULES,
    start::handoff::RULES,
    start::owed::RULES,
    start::plugins::RULES,
    start::report::RULES,
    start::restore::RULES,
    start::resume::RULES,
    start::run::RULES,
    start::services::RULES,
    start::watchers::RULES,
    state::RULES,
    status::RULES,
    stop::agents::RULES,
    stop::home_notices::RULES,
    stop::notices::RULES,
    stop::phases::RULES,
    stop::platforms::RULES,
    stop::processes::RULES,
    stop::sessions::RULES,
    stop::settings::RULES,
    stop::verdict::RULES,
    stop::work::RULES,
    stuck::RULES,
    suspend::RULES,
    suspend_watch::RULES,
    systemd::RULES,
    takeover::RULES,
    tickets::RULES,
    ownership::RULES,
    report::RULES[0],
    report::RULES[1],
    report::RULES[2],
    report::RULES[3],
    report::RULES[4],
    report::RULES[5],
    status_writer::RULES,
    tokens::RULES,
    watchdog::RULES,
];
