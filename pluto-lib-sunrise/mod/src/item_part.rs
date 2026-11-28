//! PlutoLib's item queries and behaviours as a Sunrise `ItemPart`: the
//! native-API routes for the pure [`crate::pure::item_api_v1::ItemBehavior::bar`]
//! query and the pure [`crate::pure::dispense_api_v1::DispenseRegistry`]
//! behaviours.
//!
//! One part instance is attached to every item that has a pure bar
//! callback or a registered dispense behaviour; each part method
//! converts what the game hands it to the pure family's terms, asks the
//! pure registry, and writes the answer back in the host's own terms.
//! For the bar: a visible bar becomes `Some((width, colour))` with the
//! width in the host's thirteen steps, a hidden bar becomes `None`, and
//! no opinion leaves the bar the game arrived with untouched. For a
//! dispense: the claimed item's shot is spawned at the dispenser's
//! mouth and one item is consumed; an item nobody claimed keeps the
//! game's own dispensing.
//!
//! Registration: [`register_parts`] attaches the part for every such
//! item the pure registries hold when PlutoLib's own `register` hook
//! runs the registration pass (see `parts`). Consumers never attach the
//! part themselves: their `register` hooks only fill the pure
//! registries, and their manifests place PlutoLib's `register` after
//! theirs.

use std::sync::Arc;

use mod_api::{ClientHost, DispenseItemEvent, ItemBarEvent, ItemPart, Registrar, ServerHost};

use crate::pure::dispense_api_v1::{self, DispenseBehavior};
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

/// Attach the part to every item that registered a bar callback or a
/// dispense behaviour. Called from PlutoLib's `register`.
pub fn register_parts(registrar: &mut dyn Registrar) {
    let mut items: std::collections::BTreeSet<String> = item_api_v1::bar_items().into_iter().collect();
    items.extend(dispense_api_v1::dispense_items());
    for item in items {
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

    fn dispense_item(&self, host: &mut dyn ServerHost, event: &mut DispenseItemEvent<'_>) -> Option<mod_api::Dispensed> {
        // An item the registry cannot name cannot have a behaviour, and
        // an item nobody claimed keeps the game's own dispensing.
        let item = mod_api::__private::item_key_id(event.stack.item())?;
        let behaviour = dispense_api_v1::DispenseRegistry::get(item)?;
        match behaviour {
            DispenseBehavior::Shoot { entity, power, .. } => {
                // The shot the pure family computes: the projectile of
                // the behaviour's own entity type leaves the dispenser's
                // mouth along the facing, carrying one of the item.
                let (origin, motion) = dispense_api_v1::dispense_shot(event.pos, crate::hooks::pure_face(event.facing), power);
                let mut spawn = mod_api::EntitySpawn::new(mod_api::SpawnBody::Thrown { item: event.stack.clone() });
                spawn.velocity = motion;
                let shot = host
                    .level(event.dimension)
                    .and_then(|level| level.spawn_entity(host, &entity.to_string(), origin, &spawn));
                match shot {
                    Some(_) => {
                        // One item is consumed: the slot keeps the stack
                        // less one, or empties when the shot was its last.
                        let remainder = crate::hooks::slot_of(event.stack).and_then(|mut slot| {
                            slot.count = slot.count.saturating_sub(1);
                            crate::hooks::native_slot(Some(slot))
                        });
                        Some((remainder, 1000))
                    }
                    // The shot could not be made: the item stays in the
                    // slot and the dispenser plays its fail sound, as a
                    // vanilla behaviour that cannot fire does.
                    None => Some((Some(event.stack.clone()), 1001)),
                }
            }
        }
    }
}
