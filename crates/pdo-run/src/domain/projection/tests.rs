//! The projection told as journals (`domain/journal.rs`): each event, then everything it changed.
//! What an event does in each status is a table.

use serde_json::json;

use crate::domain::event::{Event, EventKind};
use crate::domain::journal::{events, follow, run};
use crate::domain::projection::*;
use crate::domain::state::*;

mod nodes;
mod payloads;
mod resets;
mod runs;
mod skips;
mod tables;
