//! The server-stopped dispatch slot, shared between PlutoLib's bridge
//! crate and the woven module in the game that sees a server run return.
//!
//! The bridge installs its pure lifecycle dispatcher here from its
//! `register` hook, before any server starts. The woven server-stopped
//! module reads it at the end of a run and calls it only when the run
//! returned successfully: a failed final save is not a stopped server,
//! so nothing is installed — and nothing fires — for a failed return
//! unless the bridge ran first.
use std::sync::OnceLock;

static STOPPED: OnceLock<fn(bool)> = OnceLock::new();

/// Install the dispatcher called once per successfully stopped server
/// (`dedicated` says which kind of server it was). The first install
/// wins; later calls are ignored.
pub fn set_server_stopped(dispatch: fn(bool)) {
    let _ = STOPPED.set(dispatch);
}

/// The installed server-stopped dispatcher, if the bridge installed one.
pub fn server_stopped() -> Option<fn(bool)> {
    STOPPED.get().copied()
}
