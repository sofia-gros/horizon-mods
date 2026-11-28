//! Pipes' player-facing settings, declared through PlutoLib's settings API
//! (`pluto_lib::settings_api`): the game keeps the values and draws them on
//! Pipes' own page in Options > Mods, and the renderers read the current
//! value back through the handles kept here — a flip on the Mods page takes
//! effect at once, with no restart and no transport change, because these
//! two toggles gate drawing only.
//!
//! The declaration alone does not reach the game: settings are owner-bound,
//! so the crate root's register hook hands the declared set to the game
//! under Pipes' own name (`pluto_lib::register_declared`) and forwards the
//! `setting_changed` notices the game delivers back to the owner.

use pluto_lib::{Setting, Settings};
use std::sync::OnceLock;

static SHOW_TRANSIT_ITEMS: OnceLock<Setting<bool>> = OnceLock::new();
static SHOW_TRANSIT_FLUIDS: OnceLock<Setting<bool>> = OnceLock::new();

/// Declare the two display toggles, both on until the player says otherwise.
pub fn register() {
    let settings = Settings::new("pipes");
    let _ = SHOW_TRANSIT_ITEMS.set(settings.register_bool("show_transit_items", true).done());
    let _ = SHOW_TRANSIT_FLUIDS.set(settings.register_bool("show_transit_fluids", true).done());
}

/// Whether stacks riding a pipe are drawn. Read live at render time, so the
/// Mods-page toggle applies to the next frame; before the declaration has
/// run, the declared default answers.
pub fn show_transit_items() -> bool {
    SHOW_TRANSIT_ITEMS.get().map_or(true, |handle| Settings::new("pipes").get(handle))
}

/// Whether the fluid a pipe holds is drawn. Same live read as above.
pub fn show_transit_fluids() -> bool {
    SHOW_TRANSIT_FLUIDS.get().map_or(true, |handle| Settings::new("pipes").get(handle))
}
