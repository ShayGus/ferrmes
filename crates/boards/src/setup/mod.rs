//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: plugins.platforms.whatsapp_cloud.setup_wizard plugins.platforms.photon.auth plugins.platforms.photon.cli plugins.platforms.whatsapp.adapter plugins.platforms.whatsapp_cloud.adapter plugins.platforms.mattermost.adapter

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod platforms_mattermost_adapter;
mod platforms_photon_auth;
mod platforms_photon_cli;
mod platforms_whatsapp_adapter;
mod platforms_whatsapp_cloud_adapter;
mod platforms_whatsapp_cloud_setup_wizard;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    platforms_mattermost_adapter::NAMES,
    platforms_photon_auth::NAMES,
    platforms_photon_cli::NAMES,
    platforms_whatsapp_adapter::NAMES,
    platforms_whatsapp_cloud_adapter::NAMES,
    platforms_whatsapp_cloud_setup_wizard::NAMES,
];
