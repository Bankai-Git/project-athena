//! memory-guard: Hermes pre_tool_call hook enforcing the N.O.R.A.S. learning policy.
//!
//! User decisions 2026-11-25:
//!   * Hermes improves itself automatically (memory, skills, background review), but only
//!     with NETWORK knowledge.
//!   * Never save test or temporary data.
//!   * Knowledge must be cross-checked: at least 2 independent sources, at least one of
//!     them tier A. AI output (Hermes, Typhoon, any LLM) is never a source.
//!   * Conflicting sources -> not saved; queued for the administrator instead.
//!   * Nothing sensitive leaves the host through web searches either.
//!
//! Wire (Hermes agent/shell_hooks.py): stdin JSON {hook_event_name, tool_name, tool_input,
//! session_id, ...}; stdout {"action": "block", "message": ...} blocks the call; empty
//! stdout allows it. A crash or timeout fails closed (Hermes blocks the call).
//!
//! Rust port (2026-11-29, user decision) of server-ubuntu-1/hermes/hooks/memory_guard.py;
//! the rules, messages and files are unchanged.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDate, SecondsFormat, Timelike, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

mod settings;
mod stop;
mod util;
mod skills_fs;
mod db;
mod window;
mod sessions;
mod evidence;
mod github;
mod links;
mod sources;
mod writes;
mod notes;
mod knowledge;
mod delegation;
mod hook;
mod tiers;
mod auditor_rules;
mod gemini_check;

pub use settings::*;
pub use auditor_rules::*;
pub use gemini_check::*;
pub use stop::*;
pub use util::*;
pub use skills_fs::*;
pub use db::*;
pub use window::*;
pub use sessions::*;
pub use evidence::*;
pub use github::*;
pub use links::*;
pub use sources::*;
pub use writes::*;
pub use notes::*;
pub use knowledge::*;
pub use delegation::*;
pub use hook::*;
pub use tiers::*;
