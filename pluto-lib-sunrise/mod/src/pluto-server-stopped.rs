// The woven half of PlutoLib's SERVER_STOPPED. The run loops' RETURN
// helpers call `finish` with the run's own result; only a successful
// return dispatches, so a failed final save is never reported as a
// stopped server. The dispatcher itself is the bridge's pure lifecycle
// dispatcher, installed before any server starts in the shared API
// crate (pluto_api::lifecycle) — this module only reads it, at the one
// moment the answer is known.
pub fn finish(value: crate::Result<()>, dedicated: bool) -> crate::Result<()> {
    // The outer loop returns Ok only after the final save and teardown.
    if value.is_ok()
        && let Some(dispatch) = pluto_lib::pluto_api::lifecycle::server_stopped()
    {
        dispatch(dedicated);
    }
    value
}
