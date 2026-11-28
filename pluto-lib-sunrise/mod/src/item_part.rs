//! PlutoLib's item bar as a Sunrise `ItemPart`: the native-API route for
//! the pure [`crate::pure::item_api_v1::ItemBehavior::bar`] query.
//!
//! One part instance is attached to every item that has a pure bar
//! callback; the part method converts the drawn stack to the pure
//! [`ItemBarContext`] (the stack as [`crate::hooks::read_stack`] reads it,
//! plus the bar the game itself would draw) and writes the callback's
//! answer back in the host's own terms: a visible bar becomes
//! `Some((width, colour))` with the width in the host's thirteen steps, a
//! hidden bar becomes `None`, and no opinion leaves the bar the game
//! arrived with untouched.
//!
//! Registration: [`register_parts`] attaches the part for every bar item
//! the pure registry holds when PlutoLib's own `register` hook runs the
//! registration pass (see `parts`). Consumers never attach the part
//! themselves: their `register` hooks only fill the pure registry, and
//! their manifests place PlutoLib's `register` after theirs.

use std::sync::Arc;

use mod_api::{ClientHost, ItemBarEvent, ItemPart, Registrar};

use crate::pure::item_api_v1::{self, ItemBar, ItemBarContext};

/// The part. Stateless: the callback is looked up per call from the pure
/// registry.
pub struct PlutoItemPart;

/// Attach the item part to `item` (a namespaced item id) on `registrar`.
/// PlutoLib-internal: [`register_parts`] calls it for each bar item.
pub fn attach(registrar: &mut dyn Registrar, item: &str) {
    let key = registrar.item_key(item);
    registrar.attach_item_part(key, "pluto_lib:item", Arc::new(PlutoItemPart));
}

/// Attach the part to every item that registered a bar callback.
/// Called from PlutoLib's `register`.
pub fn register_parts(registrar: &mut dyn Registrar) {
    for item in item_api_v1::bar_items() {
        attach(registrar, &item);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for PlutoItemPart {
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        // An item the registry cannot name cannot have a bar callback.
        let Some(item) = mod_api::__private::item_key_id(event.stack.item()) else { return };
        if !item_api_v1::has_bar(item) {
            return;
        }
        let context = ItemBarContext {
            item: item.to_owned(),
            stack: crate::hooks::read_stack(event.stack),
            vanilla: (*event.bar).map(|(width, color)| ItemBar::from_bar_width(width, color)),
        };
        if let Some(answer) = item_api_v1::item_bar(&context) {
            *event.bar = if answer.visible { Some((answer.bar_width(), answer.color)) } else { None };
        }
    }
}
