//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence.gateway.* persistence.sqlite.gateway.*

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod gateway_hosted_rooms;
mod gateway_routing;
mod sqlite_gateway_delivery_ledger;
mod sqlite_gateway_hosted_room_attachments;
mod sqlite_gateway_hosted_room_driver;
mod sqlite_gateway_hosted_room_peers;
mod sqlite_gateway_hosted_room_policy;
mod sqlite_gateway_hosted_room_replicas;
mod sqlite_gateway_hosted_rooms;
mod sqlite_gateway_hosted_rooms_common;
mod sqlite_gateway_hosted_rooms_legacy_import;
mod sqlite_gateway_hosted_rooms_schema;
mod sqlite_gateway_hosted_store;
mod sqlite_gateway_hosted_work;
mod sqlite_gateway_local_lineage;
mod sqlite_gateway_routes;
mod sqlite_gateway_routing;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    gateway_hosted_rooms::NAMES,
    gateway_routing::NAMES,
    sqlite_gateway_delivery_ledger::NAMES,
    sqlite_gateway_hosted_room_attachments::NAMES,
    sqlite_gateway_hosted_room_driver::NAMES,
    sqlite_gateway_hosted_room_peers::NAMES,
    sqlite_gateway_hosted_room_policy::NAMES,
    sqlite_gateway_hosted_room_replicas::NAMES,
    sqlite_gateway_hosted_rooms::NAMES,
    sqlite_gateway_hosted_rooms_common::NAMES,
    sqlite_gateway_hosted_rooms_legacy_import::NAMES,
    sqlite_gateway_hosted_rooms_schema::NAMES,
    sqlite_gateway_hosted_store::NAMES,
    sqlite_gateway_hosted_work::NAMES,
    sqlite_gateway_local_lineage::NAMES,
    sqlite_gateway_routes::NAMES,
    sqlite_gateway_routing::NAMES,
];
