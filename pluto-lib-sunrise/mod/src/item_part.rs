//! PlutoLib's item queries and behaviours as a Sunrise `ItemPart`: the
//! native-API routes for the pure [`crate::pure::item_api_v1::ItemBehavior::bar`]
//! query, the pure [`crate::pure::dispense_api_v1::DispenseRegistry`]
//! behaviours, the pure [`crate::pure::item_api_v1::ItemUseRegistry`]
//! reads (`use_duration` / `use_animation`), the pure inventory tick
//! report, and the pure item-wear report ([`crate::pure::entity_events_v1::ItemDamage`]).
//!
//! One part instance is attached to every item that has a pure bar
//! callback, a registered dispense behaviour, a pure use
//! registration, or any pure item behaviour at all (the wear and
//! inventory-tick methods answer for the item as a whole); each part method converts what the game hands it to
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

use mod_api::{ClientHost, DamageItemEvent, DispenseItemEvent, Host, InventoryTickEvent, ItemBarEvent, ItemPart, Registrar, ServerHost, UseAnimationEvent, UseDurationEvent};

use crate::pure::dispense_api_v1::{self, DispenseBehavior};
use crate::pure::entity_events_v1;
use crate::pure::item_api_v1::{self, ItemBar, ItemBarContext, UseAction};
use crate::pure::player_api;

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
/// dispense behaviour, a use, or any item behaviour at all (the wear
/// and inventory-tick methods answer for the item as a whole, so an
/// item with any behaviour registered hears them). Called from
/// PlutoLib's `register`.
pub fn register_parts(registrar: &mut dyn Registrar) {
    let mut items: std::collections::BTreeSet<String> = item_api_v1::bar_items().into_iter().collect();
    items.extend(dispense_api_v1::dispense_items());
    items.extend(item_api_v1::use_registry_items());
    items.extend(item_api_v1::behavior_items());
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

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if !player_api::inventory_tick_heard() {
            return;
        }
        // A server tick of a carried stack: the part's dispatch names no
        // player, so the report names none, as its shape allows. The
        // stack is the place's own, read as data.
        let tick = player_api::InventoryTick {
            player: None,
            slot: event.slot,
            selected: event.selected,
            stack: event.place.with_stack(host, |view| view.project()).flatten().map(|stack| crate::hooks::read_stack(&stack)),
        };
        let dimension = host.dimension().to_owned();
        crate::hooks::scoped_entities(host, &dimension, || player_api::inventory_tick(&tick));
    }

    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> mod_api::Flow {
        // The wear of a player's stack, as the pure family hears it: the
        // holder is the acting player, whose state the host swaps in on
        // a player's own paths, and the event names them. A wear the
        // event names no holder for (a dispenser's tool), or whose
        // holder is not that player (a mob's armor), is not the pure
        // event's to shape.
        let Some(player) = host.players().acting_player() else { return mod_api::Flow::Continue };
        if event.entity.map(|living| living.id()) != Some(player.entity().id()) {
            return mod_api::Flow::Continue;
        }
        let Some(item) = mod_api::__private::item_key_id(event.stack.item()) else { return mod_api::Flow::Continue };
        let item = item.to_owned();
        let uuid = player.uuid();
        let worn_stack = crate::hooks::read_stack(event.stack);
        // Where the worn stack sits: the hand or armor slot whose stack
        // is this one (same item, same custom data), main hand first, as
        // the canonical search ordered it; a stack matched only in the
        // main inventory names no place.
        let living = host.living(player.entity());
        let mut worn = None;
        if let Some(living) = living {
            for (slot, stack_slot) in [
                (mod_api::EquipmentSlot::MainHand, entity_events_v1::StackSlot::MainHand),
                (mod_api::EquipmentSlot::OffHand, entity_events_v1::StackSlot::OffHand),
                (mod_api::EquipmentSlot::Feet, entity_events_v1::StackSlot::Feet),
                (mod_api::EquipmentSlot::Legs, entity_events_v1::StackSlot::Legs),
                (mod_api::EquipmentSlot::Chest, entity_events_v1::StackSlot::Chest),
                (mod_api::EquipmentSlot::Head, entity_events_v1::StackSlot::Head),
            ] {
                let held = living.with_equipment(host, slot, |view| view.project()).flatten();
                if held.is_some_and(|held| {
                    let data = crate::hooks::read_stack(&held);
                    data.item == worn_stack.item && data.custom_data == worn_stack.custom_data
                }) {
                    worn = Some(entity_events_v1::CarriedSlot::Equipment(stack_slot));
                    break;
                }
            }
        }
        let entity = player.entity();
        let effects = crate::hooks::entity_effects(host, entity);
        let holder = entity_events_v1::EntityState {
            kind: "minecraft:player".to_owned(),
            sprinting: entity.is_sprinting(host).unwrap_or(false),
            on_ground: entity.on_ground(host).unwrap_or(false),
            in_water: entity.is_in_water(host).unwrap_or(false),
            fire_ticks: entity.fire_ticks(host).unwrap_or(0),
            health: living.and_then(|living| living.health(host)),
            max_health: living.and_then(|living| living.max_health(host)),
            effects: effects.iter().map(|(id, _, _)| id.clone()).collect(),
            effect_levels: effects.iter().map(|(id, amplifier, _)| (id.clone(), *amplifier)).collect(),
            ..Default::default()
        };
        let wear = entity_events_v1::ItemDamage {
            player: uuid,
            name: player.name(host).unwrap_or_default().to_string(),
            item,
            stack: Some(worn_stack.clone()),
            slot: crate::hooks::slot_of(event.stack),
            amount: std::cell::Cell::new(event.amount),
            cancel: std::cell::Cell::new(false),
            replacement: std::cell::RefCell::new(None),
            holder: Some(holder),
            worn,
            carried: crate::hooks::carried_stacks(host, uuid),
            edits: std::cell::RefCell::new(Vec::new()),
        };
        match entity_events_v1::modify_item_damage(&wear) {
            Some((amount, replacement, edits)) => {
                event.amount = amount;
                crate::hooks::apply_carried_edits(host, uuid, edits);
                if let Some(replacement) = replacement {
                    // The replacement goes to the main-inventory stack
                    // that carried the worn stack's data, and the game
                    // then wears it by 0, so the wear here becomes 0. A
                    // worn armor piece is not in the main inventory: its
                    // replacement is not written and the wear stands, as
                    // the pure contract shapes it.
                    if let Some(target) = host.player(uuid) {
                        let slots = target
                            .with_inventory(host, |view| view.iter().take_while(|(slot, _)| *slot < 36).filter_map(|(slot, stack)| stack.project().map(|owned| (slot, owned))).collect::<Vec<_>>())
                            .unwrap_or_default();
                        for (slot, stack) in slots {
                            let data = crate::hooks::read_stack(&stack);
                            if data.item == worn_stack.item && data.custom_data == worn_stack.custom_data {
                                let _ = target.set_inventory_slot(host, slot, crate::hooks::native_slot(Some(replacement)));
                                event.amount = 0;
                                break;
                            }
                        }
                    }
                }
                mod_api::Flow::Continue
            }
            // A cancelled wear is no wear at all: the part's cancellation
            // is the hook's own.
            None => mod_api::Flow::Cancel,
        }
    }
}
