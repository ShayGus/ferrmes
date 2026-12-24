//! Timed jobs, kanban, bots and rooms.

pub mod automation;

use ferrmes_base::{address, files, python, rules};

use ferrmes_delivery::delivery;

use ferrmes_access::access;

use ferrmes_busy::busy;

use ferrmes_turn::turn;

use ferrmes_profiles::profiles;
