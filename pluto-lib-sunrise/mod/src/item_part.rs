//! PlutoLib's item queries and behaviours as a Sunrise `ItemPart`: the
//! native-API routes for the pure [`crate::pure::item_api_v1::ItemBehavior::bar`]
//! query, the pure [`crate::pure::dispense_api_v1::DispenseRegistry`]
//! behaviours, and the pure [`crate::pure::item_api_v1::ItemUseRegistry`]
//! reads (`use_duration` / `use_animation`).
//!
//! One part instance is attached to every item that has a pure bar
//! callback, a registered dispense behaviour, or a pure use
//! registration; each part method converts what the game hands it to
//! the pure family's terms, asks the pure registry, and writes the
//! answer back in the host's own terms. For the bar: a visible bar
//! becomes `Some((width, colour))` with the width in the host's
//! thirteen steps, a hidden bar becomes `None`, and no opinion leaves
//! the bar the game arrived with untouched. For a dispense: the
//! claimed item's shot is spawned at the dispenser's mouth and one
//! item is consumed; an item nobody claimed keeps the game's own
//! dispensing. For a use: a per-stack use decides from the stack
//! itself (read as [`crate::hooks::read_stack`] reads it), a per-item
//! use answers its registered time and pose, and no answer leaves the
//! game's own value untouched. The use registry's food / remainder
//! half is not served here: its game-side readers are the woven use
//! start / finish helpers, which sit in the reduced-build quarantine.
//!
//! Registration: [`register_parts`] attaches the part for every such
//! item the pure registries hold when PlutoLib's own `register` hook
//! runs the registration pass (see `parts`). Consumers never attach the
//! part themselves: their `register` hooks only fill the pure
//! registries, and their manifests place PlutoLib's `register` after
//! theirs.

use std::sync::Arc;

use mod_api::{ClientHost, DispenseItemEvent, Host, ItemBarEvent, ItemPart, Registrar, ServerHost, UseAnimationEvent, UseDurationEvent};

use crate::pure::dispense_api_v1::{self, DispenseBehavior};
use crate::pure::item_api_v1::{self, ItemBar, ItemBarContext, UseAction};

/// The part. Stateless: the callback is looked up per call from the pure
/// registry.
pub struct PlutoItemPart;

/// Attach the item part to `item` (a namespaced item id) on `registrar`.
/// PlutoLib-internal: [`register_parts`] calls it for each such item.
pub fn attach(registrar: &mut dyn Registrar, item: &str) {
    let key = registrar.item_key(item);
    registrar.attach_item_part(key, "pluto_lib:item", Arc::new(PlutoItemPart));
}

/// Attach the part to every item that registered a bar callback, a
/// dispense behaviour or a use. Called from PlutoLib's `register`.
pub fn register_parts(registrar: &mut dyn Registrar) {
    let mut items: std::collections::BTreeSet<String> = item_api_v1::bar_items().into_iter().collect();
    items.extend(dispense_api_v1::dispense_items());
    items.extend(item_api_v1::use_registry_items());
    for item in items {
        attach(registrar, &item);
    }
}

/// The host's pose for a pure use action; the two enums carry the same
/// twelve poses under the same names.
fn host_animation(action: UseAction) -> mod_api::UseAnimation {
    match action {
        UseAction::None => mod_api::UseAnimation::None,
        UseAction::Eat => mod_api::UseAnimation::Eat,
        UseAction::Drink => mod_api::UseAnimation::Drink,
        UseAction::Block => mod_api::UseAnimation::Block,
        UseAction::Bow => mod_api::UseAnimation::Bow,
        UseAction::Trident => mod_api::UseAnimation::Trident,
        UseAction::Crossbow => mod_api::UseAnimation::Crossbow,
        UseAction::Spyglass => mod_api::UseAnimation::Spyglass,
        UseAction::TootHorn => mod_api::UseAnimation::TootHorn,
        UseAction::Brush => mod_api::UseAnimation::Brush,
        UseAction::Bundle => mod_api::UseAnimation::Bundle,
        UseAction::Spear => mod_api::UseAnimation::Spear,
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

    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        // An item the registry cannot name cannot have a use registered.
        let Some(item) = mod_api::__private::item_key_id(event.stack.item()) else {
            return;
        };
        if item_api_v1::has_stack_use(item) {
            // A per-stack use decides from the stack; a stack it refuses
            // keeps the game's own time.
            let stack = crate::hooks::read_stack(event.stack);
            if let Some(duration) = item_api_v1::stack_use_duration(&stack) {
                event.duration = duration;
            }
        } else {
            event.duration = item_api_v1::use_duration(item, event.duration);
        }
    }

    fn use_animation(&self, _host: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        // An item the registry cannot name cannot have a use registered.
        let Some(item) = mod_api::__private::item_key_id(event.stack.item()) else {
            return;
        };
        let answer = if item_api_v1::has_stack_use(item) {
            let stack = crate::hooks::read_stack(event.stack);
            item_api_v1::stack_use_action(&stack)
        } else {
            item_api_v1::use_animation(item)
        };
        if let Some(action) = answer {
            *event.animation = host_animation(action);
        }
    }
}
