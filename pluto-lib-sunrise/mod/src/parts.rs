//! Native Parts and registration for the menu, block-entity and skull clusters
//! (the Sunrise L3a lane): what the Horizon tree reached by weaving into the
//! game's menu and block-entity machinery is declared and attached here
//! through the mod API instead — block entity types and their Parts, container
//! and fluid-tank declarations the game's own capability providers answer,
//! menu Parts, menu screen factories, skull models and block tint sources.
//!
//! Registration is inverted, as everywhere in this tree: a consumer fills
//! the pure registries from its own `register` hook, and PlutoLib's own
//! `register` hook then runs [`register_parts`] with PlutoLib's registrar,
//! declaring the types under the consumers' own ids (the platform keeps an
//! explicit `namespace:path` as declared). Consumers never call this pass
//! and never see a registrar; their code is the same on every platform.
//! The pass can only drain what is already registered, so a consumer's
//! package manifest declares its PlutoLib dependency with
//! `order = "before"` — the owner dispatches before the dependency —
//! which runs the consumer's `register` before PlutoLib's in the game's
//! registration dispatch.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::pure::base::{Nbt, NbtCompound};
use crate::pure::block_api_v1::Direction;
use crate::pure::block_entity_api_v1::{self, BlockEntityType, ItemSlot};
use crate::pure::block_entity_renderer_api_v1::{self, BlockEntityCanvas};
use crate::pure::player_api::ServerPlayer;
use crate::pure::screen_handler_api_v1::{LivingPreview, ScreenCanvas};
use crate::pure::{color_provider_api_v1, hud_api_v1, screen_handler_api_v1, skull_model_registry};

/// Declares the block entity types, containers, fluid tanks and menu
/// screens of everything the pure registries currently hold, and
/// attaches the block Parts of every behaviour block they hold. Called by
/// PlutoLib's own `register` hook only, after consumers' `register` hooks
/// have filled the pure registries (see the module docs). The menu Parts
/// are not attached here: they are owner-bound and go through
/// `register_declared` instead (see [`register_menu_parts`]).
pub fn register_parts(registrar: &mut dyn mod_api::Registrar) {
    register_block_entities(registrar);
    register_menu_screens(registrar);
    crate::block_part::register_parts(registrar);
    crate::item_part::register_parts(registrar);
}

// ---- Block entities ----

fn register_block_entities(registrar: &mut dyn mod_api::Registrar) {
    let types = block_entity_api_v1::registered_types();
    let mut by_id: BTreeMap<String, Vec<BlockEntityType>> = BTreeMap::new();
    let mut place_attached: std::collections::HashSet<String> = std::collections::HashSet::new();
    for entity_type in types {
        by_id.entry(entity_type.id.to_string()).or_default().push(entity_type);
    }
    for (id, group) in by_id {
        let blocks: Vec<String> = group.iter().map(|t| t.block.to_string()).collect();
        let block_refs: Vec<&str> = blocks.iter().map(String::as_str).collect();
        let key = registrar.block_entity_type(&id).blocks(&block_refs).build();
        let part = PlutoBlockEntityPart { blocks: blocks.clone(), subscribed: be_subscribed(&blocks), block_subscribed: block_subscribed(&blocks) };
        let _ = registrar.block_entity_part(&key, part);
        for entity_type in &group {
            let block = entity_type.block.to_string();
            let block_key = registrar.block_key(&block);
            if let Some(slots) = block_entity_api_v1::item_slots(&block) {
                let (faces, inputs, outputs) = block_entity_api_v1::container_access(&block)
                    .unwrap_or_else(|| {
                        let all: Vec<usize> = (0..slots as usize).collect();
                        (vec![all.clone(), all.clone(), all.clone(), all.clone(), all.clone(), all.clone()], all.clone(), all)
                    });
                registrar.block_container(&block_key, mod_api::ModContainer {
                    slots: slots as usize,
                    faces: faces.try_into().unwrap_or_else(|faces: Vec<Vec<usize>>| {
                        let mut fixed: [Vec<usize>; 6] = Default::default();
                        for (index, face) in faces.into_iter().enumerate().take(6) { fixed[index] = face; }
                        fixed
                    }),
                    inputs,
                    outputs,
                    insert_rules: Vec::new(),
                    menu: block_entity_api_v1::menu(&block),
                });
            }
            if let Some(tanks) = block_entity_api_v1::fluid_tanks(&block) {
                if !tanks.is_empty() {
                    let all: Vec<usize> = (0..tanks.len()).collect();
                    let (faces, inputs, outputs) = block_entity_api_v1::container_access(&block)
                        .map(|(faces, _, _)| (faces, all.clone(), all.clone()))
                        .unwrap_or_else(|| (vec![all.clone(), all.clone(), all.clone(), all.clone(), all.clone(), all.clone()], all.clone(), all));
                    let mut declaration = mod_api::ModFluidTanks::default();
                    declaration.tanks = tanks.iter().map(|capacity| *capacity as i32).collect();
                    declaration.faces = faces.try_into().unwrap_or_else(|faces: Vec<Vec<usize>>| {
                        let mut fixed: [Vec<usize>; 6] = Default::default();
                        for (index, face) in faces.into_iter().enumerate().take(6) { fixed[index] = face; }
                        fixed
                    });
                    declaration.inputs = inputs;
                    declaration.outputs = outputs;
                    registrar.block_fluids(&block_key, declaration);
                }
            }
            if block_entity_api_v1::has_place_hook(&block) && place_attached.insert(block.clone()) {
                let item_key = registrar.item_key(&block);
                registrar.attach_item_part(item_key, "pluto_lib:block_place", std::sync::Arc::new(PlutoBlockEntityPlacePart));
            }
        }
    }
}

/// The Part hooks one block entity type subscribes, from what its pure types
/// (one per block it serves) actually do: a type with no ticker gets no
/// ticker, a type with no renderer is never asked to draw.
fn be_subscribed(blocks: &[String]) -> &'static [Option<mod_api::HookId>] {
    use mod_api::hook_ids as ids;
    let mut hooks: Vec<Option<mod_api::HookId>> = vec![ids::block_entity];
    if blocks.iter().any(|b| block_entity_api_v1::ticks(b)) { hooks.push(ids::block_entity_tick); }
    if blocks.iter().any(|b| block_entity_api_v1::client_ticks(b) == Some(true)) { hooks.push(ids::block_entity_client_tick); }
    if blocks.iter().any(|b| block_entity_renderer_api_v1::BlockEntityRendererRegistry::has(b)) { hooks.push(ids::block_entity_submit); }
    if blocks.iter().any(|b| block_entity_api_v1::has_update_tag(b)) { hooks.push(ids::block_entity_update_tag); }
    if blocks.iter().any(|b| screen_handler_api_v1::ScreenHandlerRegistry::has_quick_move(b)) { hooks.push(ids::menu_quick_move); }
    if blocks.iter().any(|b| block_entity_api_v1::has_transfer_rule(b) || screen_handler_api_v1::ScreenHandlerRegistry::has_accepts(b)) {
        hooks.push(ids::can_place_item);
        hooks.push(ids::can_take_item_through_face);
    }
    Box::leak(hooks.into_boxed_slice())
}

/// The BlockPart hooks one block entity type subscribes: the two use
/// answers, for the blocks whose pure type answers a use or declares a
/// menu (a declared menu opens on use, so the part must hear the click
/// even when the type has no use hook of its own). Placement is
/// deliberately not here: the BlockPart `on_place` hook hears every state
/// write (a `/setblock`, a piston move) and carries neither the placed
/// stack nor the placer, so it cannot serve the pure place contract —
/// placement rides the item Part instead (see [`PlutoBlockEntityPlacePart`]).
fn block_subscribed(blocks: &[String]) -> &'static [Option<mod_api::HookId>] {
    use mod_api::hook_ids as ids;
    let mut hooks: Vec<Option<mod_api::HookId>> = Vec::new();
    if blocks.iter().any(|b| block_entity_api_v1::has_use_hook(b) || block_entity_api_v1::menu(b).is_some()) {
        hooks.push(ids::use_item_on);
        hooks.push(ids::use_without_item);
    }
    Box::leak(hooks.into_boxed_slice())
}

/// One block entity type's behaviour, forwarding every Part call to the pure
/// dispatch over snapshot copies of the entity's data and slots, exactly as
/// the woven factory and tick passes did inside the game.
struct PlutoBlockEntityPart {
    /// The blocks this type serves; the Part routes by the block it is asked
    /// about, never by the shared type id (floor/wall variants may differ).
    blocks: Vec<String>,
    subscribed: &'static [Option<mod_api::HookId>],
    block_subscribed: &'static [Option<mod_api::HookId>],
}

impl mod_api::BlockPart for PlutoBlockEntityPart {
    fn block_subscribed(&self) -> &'static [Option<mod_api::HookId>] { self.block_subscribed }

    fn use_item_on(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<mod_api::InteractionResult> {
        self.use_block(host, event.state, event.click)
    }

    fn use_without_item(&self, host: mod_api::HostSide, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<mod_api::InteractionResult> {
        self.use_block(host, event.state, event.click)
    }
}

impl PlutoBlockEntityPart {
    /// One right click on one of this type's blocks, answered by the pure
    /// use dispatch: the shared body of the Part's `use_item_on` and
    /// `use_without_item` (the pure registry keeps a single use hook for
    /// both, as the woven right-click pass did). The dispatch runs on the
    /// server only: the client instance defers (`None`), and the game's
    /// own dispatch lets the server's answer govern the click. The
    /// outcome is applied whole — the saved data and slots committed, a
    /// changed hand written back, the given stacks handed over (the rest
    /// dropped at the player's feet) — before the result is mapped, as
    /// the woven pass applied it.
    fn use_block(&self, host: mod_api::HostSide, state: mod_api::BlockState, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
        use crate::pure::base::action_result::ActionResult;
        let mod_api::HostSide::Server(host) = host else { return None };
        let host_ref: &dyn mod_api::Host = host;
        let block = parse_state_text(&host_ref.block_state_string(state)?).0;
        if !self.blocks.iter().any(|owned| owned == &block) { return None }
        // The part answers a use when the pure type answers one itself, and
        // when it only declares a menu: declaring one is the promise that
        // the game opens it when the block is used, and on this host that
        // open is the mod's to make (player.open_menu, as the menu part's
        // switch does below).
        let opens_menu = block_entity_api_v1::menu(&block).is_some();
        if !block_entity_api_v1::has_use_hook(&block) && !opens_menu { return None }
        let player = host.player(click.player)?;
        let level = player.level(host_ref)?;
        let entity = host.block_entity(level, click.pos)?;
        let mut answered = None;
        if block_entity_api_v1::has_use_hook(&block) {
            let snapshot = host_snapshot(host_ref, entity, click.pos, &block)?;
            let held = click.stack.and_then(|stack| crate::hooks::slot_of(stack));
            // The click itself carries no sneaking fact; the player's own
            // secondary-use state at this moment is the contract's field
            // (vanilla `isSecondaryUseActive`). Where the host cannot say,
            // the click reads as not sneaking.
            let sneaking = player.is_secondary_use_active(host_ref).unwrap_or(false);
            let (mut data, mut items) = (snapshot.data.clone(), snapshot.items.clone());
            let outcome = crate::hooks::scoped_be(host, || {
                block_entity_api_v1::BlockEntityTypeRegistry::use_block(&block, click.pos, &mut data, &mut items, held.clone(), sneaking)
            })?;
            if !snapshot.commit_host(host, entity, &data, &items) { return None }
            if outcome.held != held {
                let _ = mod_api::LivingRef::new(player.entity()).set_hand_item(host, click.hand, crate::hooks::native_slot(outcome.held.clone()));
            }
            for given in &outcome.give {
                if let Some(stack) = crate::hooks::native_slot(Some(given.clone())) {
                    if let Ok(Some(rest)) = player.give_stack(host, stack) {
                        let _ = player.drop_stack(host, rest, false);
                    }
                }
            }
            answered = Some(match outcome.result {
                ActionResult::Success => mod_api::InteractionResult::SuccessServer,
                ActionResult::Consume | ActionResult::ConsumePartial => mod_api::InteractionResult::Consume,
                ActionResult::Pass => mod_api::InteractionResult::Pass,
                ActionResult::Fail => mod_api::InteractionResult::Fail,
            });
            // A hook that decided the click keeps it. Only a pass leaves
            // the click to the block's own behaviour, which for a type
            // that declares a menu is the window opening below.
            if outcome.result != ActionResult::Pass { return answered }
        }
        if opens_menu && matches!(player.open_menu(host, entity), Ok(true)) {
            return Some(mod_api::InteractionResult::SuccessServer);
        }
        answered
    }
}

/// The block entity placement hook, riding the item Part: the game's
/// `on_block_placed_by` notice is the one placement surface that carries
/// the pure contract whole — it fires only for a block item's placement,
/// after the final state and the stack's block entity data are applied
/// and `setPlacedBy` has run, before the stack is consumed, and it
/// carries the placed stack at its pre-shrink count and the placer
/// (`None` for a dispenser, the contract's "the game names none").
/// Attached to the block's own item for every block whose type places
/// (see `register_block_entities`).
struct PlutoBlockEntityPlacePart;

#[mod_api::sunrise_part]
impl mod_api::ItemPart for PlutoBlockEntityPlacePart {
    fn on_block_placed_by(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        let host_ref: &dyn mod_api::Host = host;
        let Some(text) = host_ref.block_state_string(event.state) else { return };
        let block = parse_state_text(&text).0;
        if !block_entity_api_v1::has_place_hook(&block) { return }
        let Some(stack) = crate::hooks::slot_of(event.stack) else { return };
        let Some(entity) = host.block_entity(event.level, event.pos) else { return };
        let Some(snapshot) = host_snapshot(host_ref, entity, event.pos, &block) else { return };
        let player = event.placer.map(|placer| ServerPlayer {
            uuid: placer.uuid(),
            name: placer.name(host_ref).unwrap_or_default().to_owned(),
        });
        let (mut data, mut items) = (snapshot.data.clone(), snapshot.items.clone());
        let ran = crate::hooks::scoped_be(host, || {
            block_entity_api_v1::place(&block, event.pos, stack, player, &mut data, &mut items)
        });
        if ran {
            snapshot.commit_host(host, entity, &data, &items);
        }
    }
}

/// The entity snapshot a Part call works on: its saved data and item slots as
/// pure values, plus where menu data must be mirrored back to.
struct Snapshot {
    pos: [i32; 3],
    data: NbtCompound,
    items: Vec<Option<ItemSlot>>,
}

impl Snapshot {
    /// Writes the snapshot back through the mutable view: changed top-level
    /// data fields, changed slots, and the menu-data mirror the game's menu
    /// data slots carry.
    fn commit(&self, view: &mut mod_api::BlockEntityView<'_>, data: &NbtCompound, items: &[Option<ItemSlot>]) {
        if *data != self.data {
            for (key, value) in data.iter() {
                if self.data.get(key) != Some(value) {
                    view.set_nbt(key.as_str().into(), Some(crate::hooks::tag_from_nbt(value)));
                }
            }
            for key in self.data.keys() {
                if !data.contains_key(key) {
                    view.set_nbt(key.as_str().into(), None);
                }
            }
            if let Some(Nbt::IntArray(values)) = data.get("pluto:menu_data") {
                view.set_data_slots(values);
            }
        }
        for (index, slot) in items.iter().enumerate() {
            if self.items.get(index) != Some(slot) {
                let _ = view.set_item_slot(index as u32, crate::hooks::native_slot(slot.clone()));
            }
        }
    }

    /// Writes the snapshot back through the entity's host handle, for the
    /// Part calls that carry no subject view (a use, a placement): the
    /// saved data replaced whole (the pure data is the payload
    /// [`host_snapshot`] read), the changed slots written after it inside
    /// one transaction — data first, so a payload load can never undo a
    /// slot write — then the entity marked changed and synced to clients,
    /// as the woven passes synced it. False when the writes could not run
    /// (no transaction could open), leaving the entity untouched. The
    /// view commit's menu-data mirror has no counterpart here: no menu is
    /// open on the entity during a click or a placement.
    fn commit_host(&self, host: &mut dyn mod_api::ServerHost, entity: mod_api::BlockEntityRef, data: &NbtCompound, items: &[Option<ItemSlot>]) -> bool {
        use mod_api::HostTransaction as _;
        let data_changed = *data != self.data;
        let items_changed = items.iter().enumerate().any(|(index, slot)| self.items.get(index) != Some(slot));
        if !data_changed && !items_changed { return true }
        let written = host.transaction(|host, tx| {
            if data_changed {
                let _ = entity.replace_data(host, crate::hooks::compound_to_tag(data));
            }
            for (index, slot) in items.iter().enumerate() {
                if self.items.get(index) != Some(slot) {
                    let _ = entity.set_item_slot(host, tx, index as u32, crate::hooks::native_slot(slot.clone()));
                }
            }
            Ok::<(), ()>(())
        });
        if written.is_err() { return false }
        let _ = entity.set_changed(host);
        let _ = entity.sync(host);
        true
    }
}

/// A block entity's snapshot read through its host handle: the saved data
/// (the handle's `saveWithoutMetadata` payload, the same shape the
/// subject view's `nbt` carries) and the type's declared slots, as pure
/// values.
fn host_snapshot(host: &dyn mod_api::Host, entity: mod_api::BlockEntityRef, pos: [i32; 3], block: &str) -> Option<Snapshot> {
    let data = crate::hooks::compound_from_tag(&entity.data(host)?);
    let slots = block_entity_api_v1::item_slots(block).unwrap_or(0);
    let items = (0..slots)
        .map(|slot| entity.item_slot(host, slot).ok().flatten().and_then(|stack| crate::hooks::slot_of(&stack)))
        .collect();
    Some(Snapshot { pos, data, items })
}

impl mod_api::BlockEntityPart for PlutoBlockEntityPart {
    fn block_entity_subscribed(&self) -> &'static [Option<mod_api::HookId>] { self.subscribed }

    fn block_entity(&self, _level: mod_api::LevelSide, event: &mut mod_api::BlockEntityEvent<'_>) -> Option<mod_api::Compound> {
        let (_, data) = block_entity_api_v1::create(event.block)?;
        Some(crate::hooks::compound_to_tag(&data))
    }

    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        // The subject's loans alternate: no view is live while a host borrow is
        // held, so the tick runs in three loans — snapshot, host, commit. The
        // signal watch reads the level through the host, which the scope lends
        // only between view loans: first learn where the entity lives and what
        // it is (the pure dispatches resolve by the entity's type id, as the
        // view names it). The host borrow comes after the commit loan closes,
        // so a queued client sync is carried out of that loan.
        let mut sync = None;
        let mut prepared = None;
        event.subject.with_view(|view| {
            let snapshot = Snapshot {
                pos: view.position(),
                data: crate::hooks::compound_from_tag(view.nbt()),
                items: (0..view.item_slots()).map(|slot| view.item_slot(slot as u32).and_then(|stack| stack.to_owned()).and_then(|stack| crate::hooks::slot_of(&stack))).collect(),
            };
            prepared = Some((snapshot, view.id().to_owned(), view.level()));
        });
        let Some((snapshot, entity_id, level)) = prepared else { return };
        // The signal reaching the block, for a type that hears it change: only a
        // change is reported (the first sight of a block entity counts as one,
        // so a hook can settle its state). A level that cannot be read reports
        // nothing.
        let signal = block_entity_api_v1::block_of(&entity_id).as_deref().is_some_and(block_entity_api_v1::has_signal_hook)
            .then(|| {
                let host = event.subject.host();
                let key_dimension = host.dimension().to_owned();
                let strength = level.best_neighbor_signal(host, snapshot.pos)?.clamp(0, 15) as u8;
                crate::hooks::signal_changed(key_dimension, snapshot.pos, strength).then_some(strength)
            })
            .flatten();
        let (mut data, mut items) = (snapshot.data.clone(), snapshot.items.clone());
        // Inside the block entity scope: the signal settles before the tick
        // runs, so the ticker sees the state it leaves; the tick itself runs
        // with the full ambient reach (the ticking dimension, the ops, the
        // world, the neighbours and the books), as the pure contract shapes
        // it and as the use and place passes already run.
        let (signalled, ticked) = crate::hooks::scoped_be(event.subject.host(), || {
            let signalled = signal.is_some_and(|strength| block_entity_api_v1::signal(&entity_id, snapshot.pos, &mut data, &mut items, strength));
            let ticked = block_entity_api_v1::tick(&entity_id, snapshot.pos, &mut data, &mut items);
            (signalled, ticked)
        });
        // A signal hook's writes commit even on a tick-less pass.
        if !signalled && !ticked {
            return;
        }
        event.subject.with_view(|mut view| {
            // What clients are sent of this entity is its type's update tag,
            // and nothing refreshes their copy on its own: if the pass changed
            // the tag, queue the host's block update, or clients keep drawing
            // the snapshot they were last sent (a delivered pipe item shuttling
            // in place forever). The tag is a pure function of the data, so
            // unchanged data cannot have changed it and idle ticks pay nothing
            // for the comparison.
            let tag_changed = data != snapshot.data
                && block_entity_api_v1::update_tag(&entity_id, &data)
                    != block_entity_api_v1::update_tag(&entity_id, &snapshot.data);
            snapshot.commit(&mut view, &data, &items);
            if tag_changed {
                sync = Some(view.handle());
            }
        });
        if let Some(entity) = sync {
            let _ = entity.sync(event.subject.host());
        }
    }

    fn block_entity_client_tick(&self, event: &mut mod_api::BlockEntityClientTickEvent<'_>) {
        let mut prepared = None;
        event.subject.with_view(|view| {
            prepared = Some((view.handle(), view.position(), view.level(), view.state(), crate::hooks::compound_from_tag(view.nbt())));
        });
        let Some((handle, pos, level, state, data)) = prepared else { return };
        let host = event.subject.host();
        let Some(text) = host.block_state_string(state) else { return };
        let block = parse_state_text(&text).0;
        if !self.blocks.iter().any(|owned| owned == &block) { return }
        let mut client_data = client_transient(&handle);
        let world = ClientBlockView { host, level };
        if block_entity_api_v1::client_tick(&block, pos, &data, &mut client_data, &world, true) {
            store_client_transient(handle, client_data);
        }
    }

    fn block_entity_submit(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        if !block_entity_renderer_api_v1::BlockEntityRendererRegistry::has(event.block) { return }
        let data = crate::hooks::compound_from_tag(event.entity.nbt());
        let items: Vec<Option<ItemSlot>> = (0..event.entity.item_slots())
            .map(|slot| event.entity.copy_item_slot(slot as u32).and_then(|stack| crate::hooks::slot_of(&stack)))
            .collect();
        let mut canvas = DrawCanvas { draw: event.draw, host, state: event.state };
        block_entity_renderer_api_v1::render(event.block, event.pos, &data, &items, &mut canvas);
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<mod_api::Compound> {
        let data = crate::hooks::compound_from_tag(event.entity.nbt());
        block_entity_api_v1::update_tag(event.entity.id(), &data).map(|tag| crate::hooks::compound_to_tag(&tag))
    }

    fn menu_quick_move(&self, event: &mut mod_api::MenuQuickMoveEvent<'_>) -> mod_api::Flow {
        let mut handled = false;
        event.subject.with_view(|mut view| {
            let snapshot = Snapshot {
                pos: view.position(),
                data: crate::hooks::compound_from_tag(view.nbt()),
                items: (0..view.item_slots()).map(|slot| view.item_slot(slot as u32).and_then(|stack| stack.to_owned()).and_then(|stack| crate::hooks::slot_of(&stack))).collect(),
            };
            let block = block_entity_api_v1::block_of(view.id()).unwrap_or_default();
            let Some(mut stack) = event.stack.as_ref().and_then(|stack| crate::hooks::slot_of(stack)) else { return };
            let (mut data, mut items) = (snapshot.data.clone(), snapshot.items.clone());
            if screen_handler_api_v1::quick_move(&block, snapshot.pos, event.slot, event.container_slots, &mut stack, &mut data, &mut items) {
                handled = true;
                *event.stack = crate::hooks::native_slot(Some(stack));
                snapshot.commit(&mut view, &data, &items);
            }
        });
        if handled { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        let block = block_entity_api_v1::block_of(event.entity.id())?;
        let stack = crate::hooks::slot_of(event.stack)?;
        let data = crate::hooks::compound_from_tag(&event.entity.nbt);
        let items: Vec<Option<ItemSlot>> = event.entity.items.iter().map(|slot| slot.as_ref().and_then(|stack| crate::hooks::slot_of(stack))).collect();
        let transfer = block_entity_api_v1::BlockEntityTypeRegistry::item_transfer_allowed(
            &block, [event.pos.x, event.pos.y, event.pos.z], &data, &items, event.slot, None, crate::pure::block_entity_api_v1::TransferMode::Insert, stack.clone(),
        );
        let accepts = screen_handler_api_v1::accepts(&block, [event.pos.x, event.pos.y, event.pos.z], event.slot, &stack.item.to_string(), stack.count, None);
        Some(transfer && accepts)
    }

    fn can_take_item_through_face(&self, _host: &dyn mod_api::Host, event: &mut mod_api::CanTakeItemThroughFaceEvent<'_>) -> Option<bool> {
        let block = block_entity_api_v1::block_of(event.entity.id())?;
        let stack = crate::hooks::slot_of(event.stack)?;
        let data = crate::hooks::compound_from_tag(&event.entity.nbt);
        let items: Vec<Option<ItemSlot>> = event.entity.items.iter().map(|slot| slot.as_ref().and_then(|stack| crate::hooks::slot_of(stack))).collect();
        Some(block_entity_api_v1::BlockEntityTypeRegistry::item_transfer_allowed(
            &block, [event.pos.x, event.pos.y, event.pos.z], &data, &items, event.slot, Some(crate::hooks::pure_face(event.face)), crate::pure::block_entity_api_v1::TransferMode::Take, stack,
        ))
    }
}

/// Transient per-instance client data for client tickers, keyed by the
/// entity's generation-bound handle: instance-owned, never the saved data
/// and never a global position map (a replaced entity starts empty).
static CLIENT_TRANSIENT: Mutex<Option<std::collections::HashMap<mod_api::BlockEntityRef, NbtCompound>>> = Mutex::new(None);

fn client_transient(handle: &mod_api::BlockEntityRef) -> NbtCompound {
    CLIENT_TRANSIENT.lock().ok().and_then(|all| all.as_ref().and_then(|map| map.get(handle).cloned())).unwrap_or_default()
}

fn store_client_transient(handle: mod_api::BlockEntityRef, data: NbtCompound) {
    if let Ok(mut all) = CLIENT_TRANSIENT.lock() {
        let map = all.get_or_insert_with(Default::default);
        // The map is bounded by the resident entities a client actually
        // ticks; a level change replaces every handle, so a map that grew
        // past any plausible resident set is dropped whole.
        if map.len() > 8192 { map.clear(); }
        map.insert(handle, data);
    }
}

/// A [`crate::pure::block_api_v1::BlockView`] over the client's level, for
/// client tickers: block states read through the level handle, the rest
/// answered as a client can (a neighbour signal it cannot read is `None` —
/// unknown, never a guessed false — as the pure contract prescribes).
struct ClientBlockView<'a> {
    host: &'a dyn mod_api::ClientHost,
    level: mod_api::LevelRef,
}

impl ClientBlockView<'_> {
    fn native_state(&self, pos: [i32; 3]) -> Option<mod_api::BlockState> {
        self.level.block_state(self.host, pos)
    }
}

impl crate::pure::block_api_v1::BlockView for ClientBlockView<'_> {
    fn block_state(&self, pos: [i32; 3]) -> Option<crate::pure::world_api_v1::BlockState> {
        let text = self.host.block_state_string(self.native_state(pos)?)?;
        let (name, properties) = parse_state_text(&text);
        Some(crate::pure::world_api_v1::BlockState {
            block: crate::pure::base::Identifier::parse(&name).ok()?,
            properties,
        })
    }

    fn is_air(&self, pos: [i32; 3]) -> bool {
        self.block_state(pos).is_some_and(|state| matches!(state.block.to_string().as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
    }

    fn is_face_sturdy(&self, pos: [i32; 3], face_dir: Direction) -> bool {
        let face = match face_dir {
            Direction::Down => mod_api::BlockFace::Down,
            Direction::Up => mod_api::BlockFace::Up,
            Direction::North => mod_api::BlockFace::North,
            Direction::South => mod_api::BlockFace::South,
            Direction::West => mod_api::BlockFace::West,
            Direction::East => mod_api::BlockFace::East,
        };
        self.level.block_face_sturdy(self.host, pos, face, mod_api::SupportType::Full).unwrap_or(false)
    }

    fn is_in_tag(&self, pos: [i32; 3], tag: &str) -> bool {
        let Some(state) = self.block_state(pos) else { return false };
        let Some(key) = mod_api::__private::block_key(&state.block.to_string()) else { return false };
        let Some(tag_id) = mod_api::Identifier::parse_namespaced(tag) else { return false };
        let Some(tag_key) = mod_api::__private::tag_key(&tag_id) else { return false };
        self.host.tags().block_in_tag(key, tag_key.typed::<mod_api::BlockKey>()).unwrap_or(false)
    }

    fn brightness(&self, pos: [i32; 3]) -> u8 {
        // The game's raw brightness (getMaxLocalRawBrightness): the
        // greater of the block light and the sky light past the sky's
        // darken, as the level view over a LevelHost computes it from
        // raw_brightness.
        let block = self.level.brightness(self.host, mod_api::LightLayer::Block, pos).unwrap_or(0);
        let sky = self.level.brightness(self.host, mod_api::LightLayer::Sky, pos).unwrap_or(0);
        let darken = self.level.get_sky_darken(self.host).unwrap_or(0);
        u8::try_from(block.max(sky - darken).clamp(0, 15)).unwrap_or(0)
    }

    // No route at the pin: propagates_skylight_down lives on the block
    // state table (BlockStates), which only a LevelHost lends; this view
    // holds a LevelRef, which has no path to the table.
    fn light_passes_up(&self, _pos: [i32; 3]) -> bool { false }

    fn is_water(&self, pos: [i32; 3]) -> bool {
        self.block_state(pos).is_some_and(|state| state.block.to_string() == "minecraft:water" || state.property("waterlogged") == Some("true"))
    }

    fn is_fluid_full(&self, pos: [i32; 3]) -> bool {
        self.level.fluid_state(self.host, pos).is_some_and(|fluid| fluid.amount >= 8)
    }

    fn is_area_loaded(&self, pos: [i32; 3], radius: i32) -> bool {
        let r = radius.max(0);
        [[0, 0], [r, r], [r, -r], [-r, r], [-r, -r]]
            .iter()
            .all(|[dx, dz]| self.level.is_loaded(self.host, [pos[0] + dx, pos[1], pos[2] + dz]))
    }

    fn is_full_block(&self, pos: [i32; 3]) -> bool {
        let mut boxes: Vec<[f64; 6]> = Vec::new();
        let _ = self.level.visit_block_collision(self.host, pos, &mut |shape| {
            boxes.push(shape);
            core::ops::ControlFlow::Continue(())
        });
        boxes.len() == 1 && boxes[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    }

    fn build_height(&self) -> [i32; 2] {
        self.level.height(self.host).map(|(min, max)| [min, max]).unwrap_or([-64, 320])
    }
}

/// Splits a canonical state string (`minecraft:stone[axis=y]`) into the block
/// name and its properties.
fn parse_state_text(text: &str) -> (String, std::collections::BTreeMap<String, String>) {
    match text.split_once('[') {
        Some((name, rest)) => {
            let properties = rest.trim_end_matches(']').split(',')
                .filter_map(|pair| pair.split_once('='))
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            (name.to_owned(), properties)
        }
        None => (text.to_owned(), Default::default()),
    }
}

// ---- The submit canvas ----

/// A pure [`BlockEntityCanvas`] over the game's block entity draw context.
struct DrawCanvas<'a> {
    draw: &'a mut dyn mod_api::BlockEntityDrawContext,
    host: &'a dyn mod_api::ClientHost,
    state: mod_api::BlockState,
}

impl BlockEntityCanvas for DrawCanvas<'_> {
    // The pure client_data is the client tick's transient store for this
    // entity; that store is keyed by the entity's BlockEntityRef, and the
    // submit event's data view exposes no handle (id/kind/data/nbt/items
    // only), nor does any client host surface lend a reference by
    // position — so the transient cannot be reached from a submit.
    fn client_data(&self) -> Option<&NbtCompound> { None }

    fn state_property(&self, name: &str) -> Option<String> {
        self.host.block_state_string(self.state).and_then(|text| parse_state_text(&text).1.get(name).cloned())
    }

    fn partial_tick(&self) -> Option<f32> { Some(self.draw.partial()) }

    fn game_time(&self) -> Option<i64> { Some(self.draw.game_time()) }

    fn push(&mut self) { self.draw.push(); }

    fn pop(&mut self) { self.draw.pop(); }

    fn translate(&mut self, by: [f32; 3]) { self.draw.translate(by); }

    fn rotate_about(&mut self, axis: [f32; 3], degrees: f32, pivot: [f32; 3]) { self.draw.rotate_about(axis, degrees, pivot); }

    fn scale(&mut self, by: [f32; 3]) { self.draw.scale(by); }

    fn quad(&mut self, sprite: &str, corners: [[f32; 3]; 4], uv: [f32; 4], tint: u32) -> bool {
        self.draw.quad(sprite, corners, uv, tint)
    }

    fn cube(&mut self, from: [f32; 3], to: [f32; 3], sprite: &str, tint: u32) -> bool {
        let face = Some(mod_api::CubeFace::new(sprite));
        self.draw.cube(from, to, [face, face, face, face, face, face], tint)
    }

    fn block(&mut self, block: &str, properties: &[(&str, &str)]) -> bool {
        let text = if properties.is_empty() {
            block.to_owned()
        } else {
            let joined = properties.iter().map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>().join(",");
            format!("{block}[{joined}]")
        };
        let Some(state) = self.host.block_state_id(&text) else { return false };
        self.draw.block(state)
    }

    fn item(&mut self, item: &ItemSlot) -> bool {
        self.item_with_context(item, block_entity_renderer_api_v1::ItemDisplayContext::Fixed)
    }

    fn item_with_context(&mut self, item: &ItemSlot, context: block_entity_renderer_api_v1::ItemDisplayContext) -> bool {
        let Some(stack) = crate::hooks::native_slot(Some(item.clone())) else { return false };
        self.draw.item(&stack, native_display_context(context), None, 0)
    }

    fn model(&mut self, model: &str, tint: u32) -> bool {
        // The host's render-assets service resolves a registered model by
        // id (RenderAssets::model); the draw context then draws the
        // resolved reference under the canvas's pose.
        let Some(id) = mod_api::Identifier::parse_namespaced(model) else { return false };
        let Ok(reference) = self.host.render_assets().model(&id) else { return false };
        self.draw.model(reference, tint).is_ok()
    }

    fn bake_layer(&mut self, layer: &str) -> Option<block_entity_renderer_api_v1::ModelPart> {
        self.host.bake_layer(layer).map(|part| pure_model_part(&part))
    }

    fn model_part(&mut self, part: &block_entity_renderer_api_v1::ModelPart, sprite: &str, tint: u32) -> bool {
        self.draw.model_part(&native_model_part(part), sprite, tint)
    }

    fn keep(&mut self) { self.draw.keep(); }
}

fn native_display_context(context: block_entity_renderer_api_v1::ItemDisplayContext) -> mod_api::ItemDisplayContext {
    use block_entity_renderer_api_v1::ItemDisplayContext as Pure;
    match context {
        Pure::None => mod_api::ItemDisplayContext::None,
        Pure::ThirdPersonLeftHand => mod_api::ItemDisplayContext::ThirdPersonLeftHand,
        Pure::ThirdPersonRightHand => mod_api::ItemDisplayContext::ThirdPersonRightHand,
        Pure::FirstPersonLeftHand => mod_api::ItemDisplayContext::FirstPersonLeftHand,
        Pure::FirstPersonRightHand => mod_api::ItemDisplayContext::FirstPersonRightHand,
        Pure::Head => mod_api::ItemDisplayContext::Head,
        Pure::Gui => mod_api::ItemDisplayContext::Gui,
        Pure::Ground => mod_api::ItemDisplayContext::Ground,
        Pure::Fixed => mod_api::ItemDisplayContext::Fixed,
        Pure::OnShelf => mod_api::ItemDisplayContext::OnShelf,
    }
}

/// A baked native model part as the pure renderer API's part tree.
fn pure_model_part(part: &mod_api::ModelPart) -> block_entity_renderer_api_v1::ModelPart {
    let pose = block_entity_renderer_api_v1::PartPose {
        translation: [part.x, part.y, part.z],
        rotation: [part.x_rot, part.y_rot, part.z_rot],
        scale: [part.x_scale, part.y_scale, part.z_scale],
    };
    let polygons = part.polygons.iter().map(|polygon| block_entity_renderer_api_v1::ModelPolygon {
        vertices: [
            pure_model_vertex(&polygon.vertices[0]),
            pure_model_vertex(&polygon.vertices[1]),
            pure_model_vertex(&polygon.vertices[2]),
            pure_model_vertex(&polygon.vertices[3]),
        ],
        normal: polygon.normal,
    }).collect();
    let children = part.children().map(|(name, child)| (name.to_owned(), pure_model_part(child))).collect();
    let mut converted = block_entity_renderer_api_v1::ModelPart::new(polygons, children, pose);
    converted.visible = part.visible;
    converted.skip_draw = part.skip_draw;
    converted
}

fn pure_model_vertex(vertex: &mod_api::ModelVertex) -> block_entity_renderer_api_v1::ModelVertex {
    block_entity_renderer_api_v1::ModelVertex { pos: vertex.pos, uv: [vertex.u, vertex.v] }
}

/// The pure part tree as a native model part for the draw context.
fn native_model_part(part: &block_entity_renderer_api_v1::ModelPart) -> mod_api::ModelPart {
    let mut pose = mod_api::PartPose::offset_and_rotation(
        part.pose.translation[0], part.pose.translation[1], part.pose.translation[2],
        part.pose.rotation[0], part.pose.rotation[1], part.pose.rotation[2],
    );
    pose.x_scale = part.pose.scale[0];
    pose.y_scale = part.pose.scale[1];
    pose.z_scale = part.pose.scale[2];
    let polygons = part.polygons.iter().map(|polygon| mod_api::ModelPolygon::new(
        [
            native_model_vertex(&polygon.vertices[0]),
            native_model_vertex(&polygon.vertices[1]),
            native_model_vertex(&polygon.vertices[2]),
            native_model_vertex(&polygon.vertices[3]),
        ],
        polygon.normal,
    )).collect();
    let children = part.children.iter().map(|(name, child)| (name.clone(), native_model_part(child))).collect();
    let mut converted = mod_api::ModelPart::new(polygons, children, pose);
    converted.visible = part.visible;
    converted.skip_draw = part.skip_draw;
    converted
}

fn native_model_vertex(vertex: &block_entity_renderer_api_v1::ModelVertex) -> mod_api::ModelVertex {
    mod_api::ModelVertex::new(vertex.pos, vertex.uv[0], vertex.uv[1])
}

// ---- Menus ----

fn menu_subscribed(key: &str) -> &'static [Option<mod_api::HookId>] {
    let mut ids = vec![
        mod_api::hook_ids::menu_clicked,
        mod_api::hook_ids::menu_removed,
    ];
    if screen_handler_api_v1::ScreenHandlerRegistry::get(key).is_some() {
        ids.push(mod_api::hook_ids::menu_button);
        ids.push(mod_api::hook_ids::menu_button_valid);
        ids.push(mod_api::hook_ids::menu_slot_rules);
    }
    Box::leak(ids.into_boxed_slice())
}

/// Every menu the pure registries declare, as (menu type, pure handler
/// key): a block entity type's declared menu under its block's key, and an
/// item menu under its own id.
fn declared_menus() -> Vec<(String, String)> {
    let mut menus: Vec<(String, String)> = Vec::new();
    for entity_type in block_entity_api_v1::registered_types() {
        let block = entity_type.block.to_string();
        if let Some(menu) = block_entity_api_v1::menu(&block) {
            menus.push((menu, block));
        }
    }
    for key in screen_handler_api_v1::ScreenHandlerRegistry::registered_blocks() {
        let is_block_entity_menu = menus.iter().any(|(_, block)| block == &key);
        let is_menu_of_block = block_entity_api_v1::block_of_menu(&key).is_some();
        if !is_block_entity_menu && !is_menu_of_block {
            // An item menu: the handler key is the menu id itself.
            menus.push((key.clone(), key));
        }
    }
    menus
}

/// The menus one mod owns: a menu belongs to the mod whose namespace its
/// handler key carries — the owning block's id, or the menu id itself for
/// an item menu.
fn menus_owned_by(menus: &[(String, String)], namespace: &str) -> Vec<(String, String)> {
    menus.iter().filter(|(_, key)| key.split(':').next() == Some(namespace)).cloned().collect()
}

/// Registers the screen factory of every declared menu. A factory is
/// looked up by menu type alone, never by owner, so this pass runs once,
/// from [`register_parts`], under PlutoLib's registrar.
fn register_menu_screens(registrar: &mut dyn mod_api::Registrar) {
    for (menu, key) in declared_menus() {
        // A vanilla menu type already has the game's own screen: the
        // registrar refuses a factory for it ("duplicate menu screen
        // factory"), records the refusal, and startup then fails with
        // "Mod parts refused". Only mod-owned menu types get the PlutoLib
        // factory; a container on a vanilla type is drawn by the vanilla
        // screen (and, the host routing clicks and buttons only for a
        // mod-declared type, its window stays a plain container window —
        // the filter pipe's move to its own menu type is what this split
        // serves).
        if !mod_api::__private::is_vanilla_menu_type(&menu) {
            let factory = std::sync::Arc::new(PlutoMenuScreenFactory { key });
            let _ = registrar.register_menu_screen(&menu, factory);
        }
    }
}

/// Attaches the menu Parts of one mod's menus through that mod's own
/// registrar. A menu Part is owner-bound, like a setting: the game routes
/// a menu's button and close hooks to the mod whose package declares the
/// menu type, and asks the Part that mod attached — a Part attached by
/// PlutoLib under its own name would never hear a consumer menu's
/// buttons. (The click hook is asked of every Part on the type, but it
/// reaches a Part at all only for a mod-declared type, and the one Part
/// per menu keeps the pure dispatch single.) Called from
/// `register_declared`, the owner-bound drain, for the calling mod, and
/// by PlutoLib's own register hook for `"pluto_lib"`.
pub(crate) fn register_menu_parts(registrar: &mut dyn mod_api::Registrar, namespace: &str) {
    for (menu, key) in menus_owned_by(&declared_menus(), namespace) {
        let subscribed = menu_subscribed(&key);
        registrar.menu_part(&menu, PlutoMenuPart { key, subscribed });
    }
}

/// The native menu part: click feed, buttons, slot rules and the close
/// bookkeeping, all forwarded to the pure screen handlers.
struct PlutoMenuPart {
    /// The pure handler key (the owning block, or the menu id for item menus).
    key: String,
    subscribed: &'static [Option<mod_api::HookId>],
}

impl mod_api::MenuPart for PlutoMenuPart {
    fn menu_subscribed(&self) -> &'static [Option<mod_api::HookId>] { self.subscribed }

    fn menu_clicked(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuClickedEvent<'_>) -> mod_api::Flow {
        screen_handler_api_v1::menu_clicked(event.uuid, event.window, event.slot, event.button, event.mode);
        if self.dispatch_slot_click(host, event) {
            mod_api::Flow::Cancel
        } else if screen_handler_api_v1::is_ghost_slot(&self.key, event.slot as usize) {
            // A ghost slot's sample is data, never a stack: a click the slot
            // dispatch did not claim (a mode with no slot action — clone,
            // drag, pick-all) must not fall to the engine's stack moving.
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        }
    }

    /// The server asks the menu's owner to accept a button id before
    /// `menu_button` runs, and drops the press silently when nobody does
    /// (the host's `menu_button_valid` contract: only an accepted id
    /// reaches `menu_button`). The ids are the window's own — its client
    /// click handler chose them — so a window with a button callback
    /// accepts; its callback ignores ids it does not know. Without this,
    /// every button of every PlutoLib window is dead on the server.
    fn menu_button_valid(&self, _host: &dyn mod_api::Host, _event: &mut mod_api::MenuButtonValidEvent<'_>) -> mod_api::Flow {
        if screen_handler_api_v1::has_button_handler(&self.key) {
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        }
    }

    fn menu_button(&self, event: &mut mod_api::MenuButtonEvent<'_>) {
        let mut switch = None;
        let mut level = None;
        let mut carried = event.carried.as_ref().and_then(|stack| crate::hooks::slot_of(stack));
        event.subject.with_view(|mut view| {
            level = Some(view.level());
            let mut snapshot = Snapshot {
                pos: view.position(),
                data: crate::hooks::compound_from_tag(view.nbt()),
                items: (0..view.item_slots()).map(|slot| view.item_slot(slot as u32).and_then(|stack| stack.to_owned()).and_then(|stack| crate::hooks::slot_of(&stack))).collect(),
            };
            // The handler works on clones, as in menu_quick_move: press()
            // mutating the snapshot itself would leave commit() diffing the
            // changed state against itself, and every write would be lost.
            let (mut data, mut items) = (snapshot.data.clone(), snapshot.items.clone());
            if screen_handler_api_v1::press(&self.key, snapshot.pos, event.context.id, &mut data, &mut items, &mut carried, &mut switch) {
                snapshot.commit(&mut view, &data, &items);
            }
        });
        *event.carried = carried.as_ref().and_then(|slot| crate::hooks::native_slot(Some(slot.clone())));
        if let Some(target) = switch {
            let host = event.subject.host();
            if let (Some(player), Some(level)) = (host.player(event.context.player), level) {
                if let Some(entity) = host.block_entity(level, target) {
                    let _ = player.open_menu(host, entity);
                }
            }
        }
    }

    fn menu_slot_rules(&self, _host: &dyn mod_api::Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main { return }
        let Some(slot) = crate::hooks::slot_of(event.stack) else { return };
        let (mut may_place, mut max_stack) = (event.may_place, event.max_stack);
        let item = slot.item.to_string();
        screen_handler_api_v1::slot_rules(&self.key, event.slot, &item, slot.count, &mut may_place, &mut max_stack);
        event.may_place = may_place;
        event.max_stack = max_stack;
    }

    fn menu_removed(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuRemovedEvent<'_>) {
        screen_handler_api_v1::menu_closed(event.uuid, event.window);
        if event.owned_slots.is_empty() { return }
        let mut slots: Vec<Option<ItemSlot>> = event.owned_slots.iter()
            .map(|stack| stack.as_ref().and_then(|stack| crate::hooks::slot_of(stack)))
            .collect();
        screen_handler_api_v1::menu_input_closed(event.uuid, event.window, &mut slots);
        // Whatever the consumer left in the closing menu goes back to the
        // player, as a closing vanilla menu returns its contents.
        if let Some(player) = host.player(event.uuid) {
            for slot in slots.into_iter().flatten() {
                if let Some(stack) = crate::hooks::native_slot(Some(slot)) {
                    let _ = player.give_stack(host, stack);
                }
            }
        }
    }
}

impl PlutoMenuPart {
    /// Hands a click to the pure handler registered for exactly this slot
    /// and action (`ScreenHandlerType::on_slot_click`, audit D7): the
    /// handler owns the click, so a true answer cancels the menu's default
    /// action. Only block-entity menus are served — the handler's context
    /// is the opened block entity's position and saved data, resolved
    /// through the live menu's slot backings; an item or blockless menu
    /// has no block entity to resolve and keeps the native click. The
    /// click runs inside a host transaction, the live menu's equivalent
    /// of the staged state the pure contract describes: the handler's
    /// edits settle together or not at all.
    fn dispatch_slot_click(&self, host: &mut dyn mod_api::ServerHost, event: &mod_api::MenuClickedEvent<'_>) -> bool {
        use mod_api::HostTransaction;
        use screen_handler_api_v1::SlotAction;
        // The mode is the click type's id (the vocabulary's `menu_clicked`
        // doc): pickup, quick move, swap and throw are the operations the
        // pure contract names; clone, drag and pick-all remain native.
        let action = match event.mode {
            0 => SlotAction::Pickup,
            1 => SlotAction::QuickMove,
            2 => SlotAction::Swap,
            4 => SlotAction::Throw,
            _ => return false,
        };
        // The button gates the woven click bridge applies: a swap names a
        // hotbar button or the offhand, every other operation a mouse
        // button.
        let valid_button = match action {
            SlotAction::Swap => (0..=8).contains(&event.button) || event.button == 40,
            _ => (0..=1).contains(&event.button),
        };
        if !valid_button {
            return false;
        }
        let Ok(slot) = usize::try_from(event.slot) else { return false };
        let Some(handler) = screen_handler_api_v1::slot_click(&self.key, slot, action) else { return false };
        let mut handled = false;
        let _ = host.transaction(|host, tx| {
            handled = self.run_slot_click(host, tx, event, slot, action, &handler);
            Ok::<_, ()>(())
        });
        handled
    }

    fn run_slot_click(
        &self,
        host: &mut dyn mod_api::ServerHost,
        tx: &mod_api::TransactionContext,
        event: &mod_api::MenuClickedEvent<'_>,
        slot: usize,
        action: screen_handler_api_v1::SlotAction,
        handler: &screen_handler_api_v1::SlotClickHandler,
    ) -> bool {
        let Some(player) = host.player(event.uuid) else { return false };
        let Some(menu) = player.container_menu(host) else { return false };
        if menu.container_id(host) != Some(event.window) {
            return false;
        }
        let slot_count = menu.slot_count(host).unwrap_or(0);
        if slot >= slot_count {
            return false;
        }
        // The block entity the menu was opened on, through the slots that
        // show its storage: the clicked slot first, then the menu's own
        // order. (A linked section's slots name the neighbour instead; a
        // handler's own slots are declared before any linked ones.)
        let mut backing = None;
        for index in std::iter::once(slot).chain(0..slot_count) {
            if let Some(mod_api::MenuSlotBacking::BlockEntity { level, pos, .. }) = menu.slot_backing(host, index) {
                backing = Some((level, pos));
                break;
            }
        }
        let Some((level, pos)) = backing else { return false };
        let Some(entity) = host.block_entity(level, pos) else { return false };
        let Some(saved) = entity.data(host) else { return false };
        let mut data = crate::hooks::compound_from_tag(&saved);
        // The snapshot convention the other dispatches use: a holder's
        // modeled item slots are separate from its saved compound.
        data.remove("Items");
        let original = data.clone();
        let player_ref = ServerPlayer { uuid: event.uuid, name: player.name(host).unwrap_or_default().to_owned() };
        {
            let mut access = LiveMenu { host: &mut *host, tx, menu, player };
            handler(&mut screen_handler_api_v1::SlotClick {
                pos,
                player: &player_ref,
                authoritative: true,
                slot,
                button: event.button,
                action,
                data: &mut data,
                menu: &mut access,
            });
        }
        if data != original {
            let _ = entity.merge_data(host, crate::hooks::compound_to_tag(&data));
            // The menu-data mirror, as in `Snapshot::commit`.
            if let Some(Nbt::IntArray(values)) = data.get("pluto:menu_data") {
                let _ = entity.set_data_slots(host, values.clone());
            }
        }
        true
    }
}

/// The pure [`MenuAccess`](screen_handler_api_v1::MenuAccess) over the
/// live menu a click arrived on: reads are the menu's own, and writes go
/// through the game's storage setters and item places inside the click's
/// transaction, so they follow the slots' rules and settle (or roll
/// back) with it — the live equivalent of the staged menu state the
/// contract describes.
struct LiveMenu<'a> {
    host: &'a mut dyn mod_api::ServerHost,
    tx: &'a mod_api::TransactionContext,
    menu: mod_api::MenuRef,
    player: mod_api::PlayerRef,
}

impl LiveMenu<'_> {
    /// How many of `stack` the slot takes in total (its placement rule
    /// and stack limit, the game's own answer): a handler-backed slot
    /// answers only the server-action probe.
    fn slot_capacity(&mut self, slot: usize, stack: &ItemSlot) -> u32 {
        let Some(native) = crate::hooks::native_slot(Some(stack.clone())) else { return 0 };
        if let Some(capacity) = self.menu.slot_holds(&*self.host, slot, &native) {
            return capacity;
        }
        self.menu.probe_slot_holds(&mut *self.host, slot, &native).ok().flatten().unwrap_or(0)
    }

    /// Sets what a slot's item place holds, in a nested transaction that
    /// is aborted unless the place ends up holding exactly what was
    /// asked: a place write may spill what does not fit where the game
    /// puts split-off items, and a direct set must not.
    fn set_place_stack(&mut self, place: &mod_api::ItemPlace, stack: Option<ItemSlot>) -> bool {
        use mod_api::HostTransaction;
        let mut done = false;
        let _ = self.host.transaction(|host, tx| {
            done = place_set(place, host, tx, stack.clone());
            if done { Ok::<_, ()>(()) } else { Err(()) }
        });
        done
    }
}

/// The whole-stack set behind [`LiveMenu::set_place_stack`]: replace,
/// resize or clear the place's stack with the game's own transfer
/// primitives. A shortfall answers false; the caller's nested
/// transaction then puts everything back.
fn place_set(place: &mod_api::ItemPlace, host: &mut dyn mod_api::ServerHost, tx: &mod_api::TransactionContext, stack: Option<ItemSlot>) -> bool {
    let amount = place.amount(host);
    match stack {
        None => {
            if amount == 0 {
                return true;
            }
            let Some(resource) = place.resource(host) else { return false };
            place.extract(host, tx, &resource, amount).is_ok_and(|taken| taken == amount)
        }
        Some(want) => {
            let Some(native) = crate::hooks::native_slot(Some(want.clone())) else { return false };
            let resource = mod_api::ItemResource::of(&native);
            if amount > 0 {
                let Some(current) = place.resource(host) else { return false };
                if current.matches(&native) {
                    if want.count == amount {
                        return true;
                    }
                    if want.count > amount {
                        return place.insert(host, tx, &resource, want.count - amount).is_ok_and(|put| put == want.count - amount);
                    }
                    return place.extract(host, tx, &resource, amount - want.count).is_ok_and(|taken| taken == amount - want.count);
                }
                if !place.extract(host, tx, &current, amount).is_ok_and(|taken| taken == amount) {
                    return false;
                }
            }
            place.insert(host, tx, &resource, want.count).is_ok_and(|put| put == want.count)
        }
    }
}

impl screen_handler_api_v1::MenuAccess for LiveMenu<'_> {
    fn slot_count(&self) -> usize {
        self.menu.slot_count(&*self.host).unwrap_or(0)
    }

    fn stack(&self, slot: usize) -> Option<ItemSlot> {
        self.menu.slot(&*self.host, slot).flatten().and_then(|stack| crate::hooks::slot_of(&stack))
    }

    fn set_stack(&mut self, slot: usize, stack: Option<ItemSlot>) -> bool {
        if slot >= self.slot_count() {
            return false;
        }
        let native = crate::hooks::native_slot(stack.clone());
        match self.menu.slot_backing(&*self.host, slot) {
            // The menu's own storage, set directly, as the staged set does.
            Some(mod_api::MenuSlotBacking::BlockEntity { level, pos, slot: inner }) => {
                let Some(entity) = self.host.block_entity(level, pos) else { return false };
                entity.set_item_slot(&mut *self.host, self.tx, inner as u32, native).is_ok()
            }
            Some(mod_api::MenuSlotBacking::Player(index)) => {
                self.player.set_inventory_slot(&mut *self.host, index as u32, native).is_ok()
            }
            Some(mod_api::MenuSlotBacking::Ender(index)) => {
                self.player.set_ender_chest_slot(&mut *self.host, index as u32, native).is_ok()
            }
            // Nothing goes into or out of a crafting result by a set.
            Some(mod_api::MenuSlotBacking::CraftResult) => false,
            _ => self.set_place_stack(&mod_api::ItemPlace::MenuSlot { menu: self.menu, slot }, stack),
        }
    }

    fn swap_stack(&self, button: i32) -> Option<ItemSlot> {
        // The swap targets ride the menu as its player slots (the hotbar
        // and offhand indices are the inventory's own numbers).
        let index = (0..self.slot_count()).find(|&index| {
            matches!(self.menu.slot_backing(&*self.host, index), Some(mod_api::MenuSlotBacking::Player(player)) if player == button as usize)
        })?;
        self.stack(index)
    }

    fn set_swap_stack(&mut self, button: i32, stack: Option<ItemSlot>) -> bool {
        if !(0..=8).contains(&button) && button != 40 {
            return false;
        }
        self.player.set_inventory_slot(&mut *self.host, button as u32, crate::hooks::native_slot(stack)).is_ok()
    }

    fn carried(&self) -> Option<ItemSlot> {
        self.menu.carried(&*self.host).flatten().and_then(|stack| crate::hooks::slot_of(&stack))
    }

    fn set_carried(&mut self, stack: Option<ItemSlot>) {
        let place = self.menu.cursor();
        self.set_place_stack(&place, stack);
    }

    fn same_item_and_components(&self, left: &ItemSlot, right: &ItemSlot) -> bool {
        match (crate::hooks::native_slot(Some(left.clone())), crate::hooks::native_slot(Some(right.clone()))) {
            (Some(left), Some(right)) => mod_api::ItemResource::of(&left).matches(&right),
            _ => false,
        }
    }

    fn max_stack_count(&self, stack: &ItemSlot) -> u32 {
        // A registered per-stack maximum (a filled tank stacks to 16) wins
        // over the item's own, as in the woven bridge.
        if let Some(limit) = crate::pure::item_api_v1::max_stack_size(&crate::pure::item_api_v1::MaxStackSizeContext {
            item: stack.item.to_string(),
            custom_data: stack.custom_data.clone(),
        }) {
            return limit;
        }
        let host: &dyn mod_api::Host = &*self.host;
        mod_api::__private::item_key(&stack.item.to_string()).and_then(|key| host.max_stack_size(key)).unwrap_or(0)
    }

    fn move_stack(&mut self, stack: &mut ItemSlot, start: usize, end: usize, reverse: bool) -> bool {
        if start >= end || stack.count == 0 {
            return false;
        }
        let order: Vec<usize> = if reverse { (start..end).rev().collect() } else { (start..end).collect() };
        let mut moved = false;
        // Top up the slots already holding the item, then the empty ones,
        // as the game's own shift-click move does.
        for &index in &order {
            if stack.count == 0 {
                break;
            }
            let Some(existing) = self.stack(index) else { continue };
            if existing.count == 0 || !self.same_item_and_components(&existing, stack) {
                continue;
            }
            let room = self.slot_capacity(index, stack).saturating_sub(existing.count);
            if room == 0 {
                continue;
            }
            let take = room.min(stack.count);
            let mut filled = existing.clone();
            filled.count += take;
            if self.set_stack(index, Some(filled)) {
                stack.count -= take;
                moved = true;
            }
        }
        for &index in &order {
            if stack.count == 0 {
                break;
            }
            if self.stack(index).is_some_and(|held| held.count > 0) {
                continue;
            }
            let capacity = self.slot_capacity(index, stack);
            if capacity == 0 {
                continue;
            }
            let take = capacity.min(stack.count);
            let mut placed = stack.clone();
            placed.count = take;
            if self.set_stack(index, Some(placed)) {
                stack.count -= take;
                moved = true;
            }
        }
        moved
    }

    fn crafting_remainder(&self, stack: &ItemSlot) -> Option<ItemSlot> {
        let native = crate::hooks::native_slot(Some(stack.clone()))?;
        let host: &dyn mod_api::Host = &*self.host;
        host.item_crafting_remainder(&native).and_then(|stack| crate::hooks::slot_of(&stack))
    }

    fn give_stack(&mut self, stack: ItemSlot) {
        let Some(native) = crate::hooks::native_slot(Some(stack)) else { return };
        // What the inventory could not take and the give itself could not
        // drop comes back; drop it here so the stack still leaves the
        // menu, as the contract's give does.
        if let Ok(Some(rest)) = self.player.give_stack(&mut *self.host, native) {
            let _ = self.player.drop_stack(&mut *self.host, rest, true);
        }
    }

    fn drop_stack(&mut self, stack: &ItemSlot) {
        let Some(native) = crate::hooks::native_slot(Some(stack.clone())) else { return };
        // A refused drop hands the stack back untouched; return it to the
        // player rather than lose it.
        if let Ok(Some(returned)) = self.player.drop_stack(&mut *self.host, native, true) {
            let _ = self.player.give_stack(&mut *self.host, returned);
        }
    }
}

/// Builds the native menu screen for a pure screen handler: layout, the
/// handler's own drawing, its button clicks and its tooltips.
struct PlutoMenuScreenFactory {
    key: String,
}

impl mod_api::MenuScreenFactory for PlutoMenuScreenFactory {
    fn create(&self, _host: &dyn mod_api::ClientHost, _open: mod_api::MenuScreenOpen<'_>) -> Option<mod_api::MenuScreen> {
        let layout = screen_handler_api_v1::layout(&self.key)?;
        let draw_key = self.key.clone();
        let click_key = self.key.clone();
        let tooltip_key = self.key.clone();
        let screen = mod_api::MenuScreen::new(mod_api::MenuScreenLayout {
            width: layout.width,
            height: layout.height,
            slots: layout.slots.iter().map(|slot| slot.map(|position| mod_api::ScreenSlot { position, no_item_icon: None })).collect(),
            inventory_x: layout.inventory_x,
            inventory_y: layout.inventory_y,
            // SDK 814d486a adds the equipment anchor fields; this screen
            // declares no player_equipment, so they are unused (0.0).
            armor_x: 0.0,
            armor_y: 0.0,
            offhand_x: 0.0,
            offhand_y: 0.0,
            title_label: None,
            inventory_label: None,
            own_labels: layout.own_labels,
            own_background: layout.own_background,
            recipe_book: None,
            recipe_book_toggle: None,
            recipe_book_big_result: false,
        });
        Some(screen
            .with_draw(move |host, frame, draw| {
                {
                    let mut canvas = GuiCanvas { draw: &mut *draw, host };
                    screen_handler_api_v1::draw(&draw_key, frame.origin, frame.data, [frame.pointer[0] as f32, frame.pointer[1] as f32], &mut canvas);
                }
                flush_queued_previews(host, draw);
            })
            .with_click(move |_host, frame, right| {
                screen_handler_api_v1::click(&click_key, frame.at, right, frame.data)
            })
            .with_tooltip(move |_host, frame, _slot, lines| {
                let mut text = Vec::new();
                screen_handler_api_v1::tooltip(&tooltip_key, frame.at, frame.data, &mut text);
                lines.extend(text.into_iter().map(|line| (mod_api::Text::literal(line), 0x00FF_FFFF)));
            }))
    }
}

/// A pure [`ScreenCanvas`] over the game's menu drawing surface. Sprites are
/// the GUI atlas's (the surface's own sprite call); the block/item atlas
/// sprite goes through the checked GUI canvas the draw context lends
/// (`draw_gui`), and a scene through the context's own scene call. A living
/// preview cannot be drawn from the canvas either — making the figure needs
/// the host — so it queues for the flush at the end of the draw (see
/// [`flush_queued_previews`]). The map face stays the pure default: at this
/// pin the face's texture sits in the GUI atlas under a slot name the game
/// assigns internally (`sunrise/map<slot>`), the slot-to-map assignment is
/// not exposed, and the map's colours are readable only on the server — no
/// client canvas surface addresses a filled map's face (the
/// `pluto-map-face-flush` gap, recorded in REDUCED-LEDGER.md).
struct GuiCanvas<'a> {
    draw: &'a mut dyn mod_api::DrawContext,
    host: &'a dyn mod_api::ClientHost,
}

impl GuiCanvas<'_> {
    /// A pure block state resolved to the game's own state handle
    /// through the host's state-id service over the state's canonical
    /// text form, as the submit canvas's own `block` draw does.
    fn native_scene_state(&self, state: &crate::pure::world_api_v1::BlockState) -> Option<mod_api::BlockState> {
        self.host.block_state_id(&state.to_string())
    }
}

impl ScreenCanvas for GuiCanvas<'_> {
    fn fill(&mut self, rect: [f32; 4], argb: u32) { self.draw.fill(rect, argb); }

    fn sprite(&mut self, name: &str, src: [f32; 4], dst: [f32; 4]) -> bool {
        self.draw.sprite(name, src, dst, None)
    }

    fn sprite_tinted(&mut self, name: &str, src: [f32; 4], _sheet: [f32; 2], dst: [f32; 4], argb: u32) -> bool {
        self.draw.sprite(name, src, dst, Some(argb))
    }

    fn atlas_sprite(&mut self, name: &str, dst: [f32; 4], argb: u32) {
        // The packed-atlas call lives on the checked GUI canvas the draw
        // context lends; a one-call group commits on Ok, and a missing
        // sprite draws nothing, as the pure contract prescribes.
        let _ = self.draw.draw_gui(&mut |canvas| canvas.atlas_sprite(name, dst, argb));
    }

    fn scene(&mut self, rect: [f32; 4], blocks: &[screen_handler_api_v1::SceneBlock], view: &screen_handler_api_v1::SceneView) {
        // A scene block whose state the game's table cannot resolve makes
        // the whole scene undrawable (draw_scene refuses per block), so
        // the pure default — nothing drawn — stands for that scene.
        let mut native_blocks: Vec<mod_api::SceneBlock> = Vec::with_capacity(blocks.len());
        for block in blocks {
            let Some(state) = self.native_scene_state(&block.block) else { return };
            let entity = match &block.entity {
                None => None,
                Some(entity) => {
                    let Some(id) = mod_api::Identifier::parse_namespaced(&entity.block.to_string()) else { return };
                    Some(mod_api::SceneBlockEntity::new(id, state, mod_api::item::containers::ModBlockEntityFields {
                        nbt: crate::hooks::compound_to_tag(&entity.data),
                        items: entity.items.iter().map(|slot| crate::hooks::native_slot(slot.clone())).collect(),
                        data: Vec::new(),
                    }))
                }
            };
            native_blocks.push(mod_api::SceneBlock::new(block.pos, state, entity));
        }
        let scene = mod_api::Scene::new(native_blocks);
        let view = mod_api::SceneView::new(view.center, view.yaw, view.pitch, view.scale);
        let _ = self.draw.draw_scene(rect, &scene, view);
    }

    fn item(&mut self, item: &ItemSlot, at: [f32; 2], size: f32) -> bool {
        let Some(stack) = crate::hooks::native_slot(Some(item.clone())) else { return false };
        self.draw.item_stack(&stack, at, size)
    }

    fn text(&mut self, text: &str, at: [f32; 2], rgb: u32, shadow: bool) {
        self.draw.text(text, at, rgb | 0xFF00_0000, shadow);
    }

    fn text_width(&self, text: &str) -> f32 { self.draw.text_width(text) }

    fn living(&mut self, rect: [f32; 4], preview: &LivingPreview) {
        queue_preview(rect, preview.clone());
    }
}

// ---- Queued living previews ----

/// Living previews a canvas asked for during a draw, waiting for the flush
/// at the end of that draw: the draw itself holds only the drawing surface,
/// while making the figure needs the host (the item's equipment slot, the
/// stack's saved form), so the figure is built and drawn when the draw
/// ends — the bridge form of the woven `pluto-living-preview` flush at the
/// screen draw's return.
static QUEUED_PREVIEWS: Mutex<Vec<([f32; 4], LivingPreview)>> = Mutex::new(Vec::new());

fn queue_preview(rect: [f32; 4], preview: LivingPreview) {
    if let Ok(mut queue) = QUEUED_PREVIEWS.lock() {
        queue.push((rect, preview));
    }
}

fn take_queued_previews() -> Vec<([f32; 4], LivingPreview)> {
    QUEUED_PREVIEWS.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
}

/// The equipment slot key a preview's item is placed under: the slot the
/// item is equipped to, else the off hand — the pure contract's "a worn
/// piece on its part of the figure, anything else in the left hand" (the
/// figure is right-handed, as the smithing preview's stand is).
fn preview_equipment_key(equippable: Option<&str>) -> &'static str {
    match equippable {
        Some("head") => "head",
        Some("chest") => "chest",
        Some("legs") => "legs",
        Some("feet") => "feet",
        Some("body") => "body",
        Some("saddle") => "saddle",
        Some("mainhand") => "mainhand",
        _ => "offhand",
    }
}

/// The native figure for a queued preview, or none when the host has no
/// renderer for it: at this pin only the armor stand is drawn, exactly the
/// pure contract's reach (another kind draws nothing). The stand's data is
/// the game's own entity shape (26.3): its stance flags and an `equipment`
/// compound holding the item under its slot key, the stack in its saved
/// form (`ItemStack::to_nbt`, the `ItemStack.CODEC` compound the game's
/// equipment reader parses).
fn preview_entity(host: &dyn mod_api::Host, preview: &LivingPreview) -> Option<mod_api::GuiEntity> {
    if preview.kind.to_string() != "minecraft:armor_stand" {
        return None;
    }
    let mut data = NbtCompound::new();
    data.insert("ShowArms".to_owned(), Nbt::Byte(i8::from(preview.arms)));
    data.insert("NoBasePlate".to_owned(), Nbt::Byte(i8::from(!preview.base_plate)));
    if let Some(item) = &preview.item {
        if let Some(stack) = crate::hooks::native_slot(Some(item.clone())) {
            let key = preview_equipment_key(mod_api::ItemResource::of(&stack).equippable_slot(host).as_deref());
            if let Some(nbt) = stack.to_nbt(host) {
                let mut equipment = NbtCompound::new();
                equipment.insert(key.to_owned(), Nbt::Compound(crate::hooks::compound_from_tag(&nbt)));
                data.insert("equipment".to_owned(), Nbt::Compound(equipment));
            }
        }
    }
    Some(mod_api::GuiEntity::with_data(preview.kind.to_string(), crate::hooks::compound_to_tag(&data)))
}

/// Draws every queued preview into the finished draw's surface and empties
/// the queue: the flush the woven seam ran at the end of the HUD and screen
/// draws. The figure stands in the queued rect at two blocks to its height
/// (an armor stand is a shade under two blocks tall), turned as the
/// preview names.
pub(crate) fn flush_queued_previews(host: &dyn mod_api::Host, draw: &mut dyn mod_api::DrawContext) {
    for (rect, preview) in take_queued_previews() {
        let Some(entity) = preview_entity(host, &preview) else { continue };
        let view = mod_api::GuiEntityView::new(
            rect,
            (rect[3] - rect[1]) / 2.0,
            0.0,
            mod_api::GuiEntityLook::Turned { yaw: preview.yaw, pitch: 0.0 },
        );
        if view.is_drawable() {
            let _ = draw.entity(&entity, view);
        }
    }
}

// ---- The HUD pass ----

/// The local player's state as the pure HUD draw takes it: the inventory
/// the client last saw synced (hotbar first, then the main inventory), what
/// the player wears and holds, whether it is a spectator, and its active
/// effects. The effects come through the mod API's own effect read, whose
/// `show_icon` is vanilla's flag itself — the woven `pluto-effect-icon-head`
/// published a snapshot at the head of every HUD draw because the game's
/// own effect read carried no icon flag; the mod API's read carries it, so
/// the bridge reads the flags in place and no snapshot is published.
fn hud_inputs(host: &dyn mod_api::ClientHost) -> (Vec<Option<ItemSlot>>, hud_api_v1::HudEquipment, bool, Vec<hud_api_v1::HudEffect>) {
    let mut inventory: Vec<Option<ItemSlot>> = Vec::new();
    let mut equipment = hud_api_v1::HudEquipment::default();
    let mut effects: Vec<hud_api_v1::HudEffect> = Vec::new();
    let Some(player) = host.local_player() else {
        return (inventory, equipment, false, effects);
    };
    let spectator = player.is_spectator(host).unwrap_or(false);
    let entity = player.entity();
    equipment.right_handed = !matches!(entity.main_arm(host), Some(mod_api::MainHand::Left));
    if let Some(slots) = player.with_inventory(host, |view| {
        (0..41).map(|slot| view.get(slot).and_then(|stack| stack.project()).and_then(|stack| crate::hooks::slot_of(&stack))).collect::<Vec<_>>()
    }) {
        inventory = slots[..36].to_vec();
        equipment.feet = slots[36].clone();
        equipment.legs = slots[37].clone();
        equipment.chest = slots[38].clone();
        equipment.head = slots[39].clone();
        equipment.offhand = slots[40].clone();
    }
    if let Some(selected) = player.selected_slot(host) {
        equipment.main_hand = inventory.get(selected).cloned().flatten();
    }
    if let Some(living) = host.living(entity) {
        let mut found: Vec<mod_api::ActiveEffect> = Vec::new();
        let _ = living.visit_effects(host, &mut |effect| {
            found.push(effect);
            core::ops::ControlFlow::Continue(())
        });
        effects = found
            .iter()
            .map(|effect| hud_api_v1::HudEffect {
                beneficial: matches!(effect.id.category(host), Some(mod_api::EffectCategory::Beneficial)),
                visible: effect.show_icon,
            })
            .collect();
    }
    (inventory, equipment, spectator, effects)
}

/// The `render_gui_post` hook body: after the whole HUD walk, the pure HUD
/// callbacks draw over the HUD with the local player's state, and the
/// previews they queued flush into the same surface — the bridge form of
/// the woven head-of-HUD publish and end-of-HUD flush in one pass.
pub(crate) fn render_gui_post(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderGuiPostEvent<'_>) {
    if hud_api_v1::has_hud() {
        let (inventory, equipment, spectator, effects) = hud_inputs(host);
        let size = event.draw.size();
        let mut canvas = GuiCanvas { draw: &mut *event.draw, host };
        hud_api_v1::draw_hud(&mut canvas, size, &inventory, &equipment, spectator, &effects);
    }
    flush_queued_previews(host, &mut *event.draw);
}

/// The `screen_render_post` hook body: a screen has drawn itself, so the
/// previews its draw queued (through a canvas outside the menu Part's own
/// draw) flush over it.
pub(crate) fn screen_render_post(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    flush_queued_previews(host, &mut *event.draw);
}

// ---- Item menu seeds ----

/// Seed items for an item menu, recorded when the menu is opened (the open
/// call itself cannot carry contents) and transferred into the live menu by
/// the `player_container_open` hook, the surface's documented pattern.
static ITEM_MENU_SEEDS: std::sync::Mutex<Option<std::collections::HashMap<u128, Vec<Option<ItemSlot>>>>> = std::sync::Mutex::new(None);

pub(crate) fn note_item_menu_seed(player: u128, items: Vec<Option<ItemSlot>>) {
    let mut guard = ITEM_MENU_SEEDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.get_or_insert_with(Default::default).insert(player, items);
}

/// The `player_container_open` hook body: a pending seed for this player
/// moves into the freshly opened menu.
pub(crate) fn player_container_open(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerContainerOpenEvent<'_>) {
    let Some(menu) = event.menu else { return };
    let seed = {
        let mut guard = ITEM_MENU_SEEDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.as_mut().and_then(|seeds| seeds.remove(&event.player))
    };
    let Some(seed) = seed else { return };
    let items: Vec<Option<mod_api::ItemStack>> = seed.into_iter()
        .map(|slot| slot.and_then(|slot| crate::hooks::native_slot(Some(slot))))
        .collect();
    let _ = menu.set_items(host, items);
}

// ---- Block tints ----

/// How many tint layers one source answers for. The game colours a face by
/// its tint index and treats indices past the registered list as untinted;
/// the pure providers take the index as a query parameter, so a generous
/// fixed span covers every index a block model in practice declares.
const TINT_LAYERS: i32 = 8;

/// The `register_block_tint_sources` hook body: one native tint source per
/// (block, layer index) for every block with a pure colour provider.
pub(crate) fn register_block_tint_sources(event: &mut mod_api::RegisterBlockTintSourcesEvent<'_>) {
    for block in color_provider_api_v1::provided_blocks() {
        let layers: Vec<mod_api::TintLayer> = (0..TINT_LAYERS)
            .map(|index| mod_api::TintLayer::Source(std::sync::Arc::new(PlutoTintSource { block: block.clone(), index })))
            .collect();
        event.sources.register(layers, vec![block]);
    }
}

/// One (block, tint index) pair as a native block tint source, forwarded to
/// the pure colour provider. The native surface cannot enumerate a state's
/// properties, so the provider is asked with an empty property set — the
/// providers in use key on the block, position and index.
struct PlutoTintSource {
    block: String,
    index: i32,
}

impl PlutoTintSource {
    fn ask(&self, pos: Option<[i32; 3]>) -> u32 {
        color_provider_api_v1::block_color_from_host(&self.block, &Default::default(), pos, self.index).unwrap_or(0x00FF_FFFF)
    }
}

impl mod_api::BlockTintSource for PlutoTintSource {
    fn color(&self, _state: &mod_api::BlockState, _metadata: &dyn mod_api::BlockMetadata) -> u32 {
        self.ask(None)
    }

    fn color_in_world(&self, _state: &mod_api::BlockState, _metadata: &dyn mod_api::BlockMetadata, _level: &dyn mod_api::BlockAndTintGetter, pos: [i32; 3]) -> u32 {
        self.ask(Some(pos))
    }
}

// ---- Item tints ----

/// The `register_item_tint_sources` hook body: one native tint source,
/// `pluto_lib:item_color`. An item model names it for a layer and may
/// carry the layer's tint index as the source's `index` field; the
/// decode step binds that index, and the per-stack callback forwards
/// to the pure colour provider registered for the stack's item. A
/// provider answer is `0xRRGGBB` and becomes opaque ARGB; no provider
/// (or a declining one) leaves the layer untinted (opaque white). The
/// retexture half of the woven colour-layers seam is not expressible
/// here — tint sources change colour, not sprites (recorded in
/// SUNRISE.md's L5b section).
pub(crate) fn register_item_tint_sources(event: &mut mod_api::RegisterItemTintSourcesEvent<'_>) {
    let id = mod_api::Identifier::parse("pluto_lib:item_color").expect("static identifier");
    event.register(id, |config| {
        let index = tint_index_from_config(config);
        Ok(move |_: &dyn mod_api::ClientHost, input: &mod_api::ItemTintInput<'_>| {
            let context = color_provider_api_v1::ItemColorContext { stack: crate::hooks::read_stack(input.stack), tint_index: index };
            match color_provider_api_v1::ColorProviderRegistry::item_color(&context) {
                Some(rgb) => 0xFF00_0000 | (rgb & 0x00FF_FFFF),
                None => 0xFFFF_FFFF,
            }
        })
    });
}

/// The tint index a model declares for the `pluto_lib:item_color`
/// source (its `index` field, in any integer NBT shape); 0 when the
/// field is absent or not an integer.
fn tint_index_from_config(config: &mod_api::Tag) -> i32 {
    let mod_api::Tag::Compound(compound) = config else { return 0 };
    let compound = crate::hooks::compound_from_tag(compound);
    match compound.get("index") {
        Some(Nbt::Byte(value)) => i32::from(*value),
        Some(Nbt::Short(value)) => i32::from(*value),
        Some(Nbt::Int(value)) => *value,
        Some(Nbt::Long(value)) => i32::try_from(*value).unwrap_or(0),
        _ => 0,
    }
}

// ---- Skull models ----

/// The `create_skull_models` hook body: every pure skull definition is
/// registered with the game, whose own head decoding and rendering then
/// cover the custom kinds — the woven decode/parts/submit reaches are gone.
/// The definition's animation is not forwarded: the native surface animates
/// only the vanilla dragon and piglin kinds (its own documented limit), so
/// custom kinds render still, as the surface prescribes. A consumer
/// registers the definition's model layer itself through its own
/// `register_layer_definitions` hook — the pure registry holds no geometry.
pub(crate) fn create_skull_models(event: &mut mod_api::CreateSkullModelsEvent<'_>) {
    let definitions = match crate::pure::skull_model_registry::definitions() {
        Ok(definitions) => definitions,
        Err(message) => {
            eprintln!("pluto_lib: skull definitions unavailable: {message}");
            return;
        }
    };
    for definition in definitions {
        event.register(mod_api::SkullModel {
            kind: definition.item.to_string(),
            layer: definition.layer,
            texture: definition.texture.to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::preview_equipment_key;

    #[test]
    fn a_type_that_only_declares_a_menu_still_hears_the_use_hooks() {
        use crate::pure::base::Identifier;
        use crate::pure::block_entity_api_v1::{BlockEntityType, BlockEntityTypeRegistry};
        let id = |text: &str| Identifier::parse(text).unwrap();
        // The filter pipe's shape: slots and a declared menu, no use hook.
        // The part must still hear both use hooks, or the click that should
        // open the window never reaches the bridge at all.
        BlockEntityTypeRegistry::register(BlockEntityType::new(id("test:menu_only")).item_slots(18).menu("minecraft:generic_9x2"));
        BlockEntityTypeRegistry::register(BlockEntityType::new(id("test:no_use_no_menu")));
        let hooks = super::block_subscribed(&["test:menu_only".to_string()]);
        // HookId carries no PartialEq; match the variants themselves.
        assert!(hooks.iter().any(|hook| matches!(hook, Some(mod_api::HookId::UseItemOn))), "a menu-only type hears use_item_on");
        assert!(hooks.iter().any(|hook| matches!(hook, Some(mod_api::HookId::UseWithoutItem))), "a menu-only type hears use_without_item");
        assert!(super::block_subscribed(&["test:no_use_no_menu".to_string()]).is_empty(), "a type with neither a use hook nor a menu hears no use hooks");
    }

    #[test]
    fn menu_parts_follow_the_mod_that_declares_the_menu() {
        use crate::pure::base::Identifier;
        use crate::pure::block_entity_api_v1::{BlockEntityType, BlockEntityTypeRegistry};
        use crate::pure::screen_handler_api_v1::{ScreenHandlerRegistry, ScreenHandlerType, ScreenLayout};
        let id = |text: &str| Identifier::parse(text).unwrap();
        // A consumer-shaped declaration: a block entity with its own menu
        // type, and the screen handler under the block's key. The game
        // routes that menu's button and close hooks to the mod whose
        // package declares the type, so the Part drain for the declaring
        // mod — and only that drain — must take the menu.
        BlockEntityTypeRegistry::register(BlockEntityType::new(id("testmenus:window_block")).item_slots(18).menu("testmenus:window"));
        ScreenHandlerRegistry::register(ScreenHandlerType::new(id("testmenus:window_block"), ScreenLayout::new(176.0, 166.0)));
        let menus = super::declared_menus();
        let owned = super::menus_owned_by(&menus, "testmenus");
        assert!(
            owned.iter().any(|(menu, key)| menu == "testmenus:window" && key == "testmenus:window_block"),
            "the declaring mod's drain takes its menu under the block's key"
        );
        assert!(
            super::menus_owned_by(&menus, "pluto_lib").iter().all(|(_, key)| !key.starts_with("testmenus:")),
            "no other mod's drain takes the menu"
        );
    }

    #[test]
    fn preview_items_go_to_their_equipment_slot_else_the_left_hand() {
        for slot in ["head", "chest", "legs", "feet", "body", "saddle", "mainhand"] {
            assert_eq!(preview_equipment_key(Some(slot)), slot, "a worn piece goes on its part of the figure");
        }
        assert_eq!(preview_equipment_key(Some("offhand")), "offhand");
        assert_eq!(preview_equipment_key(None), "offhand", "anything else goes in the left hand");
        assert_eq!(preview_equipment_key(Some("not-a-slot")), "offhand");
    }
}
