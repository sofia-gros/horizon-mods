//! The pipes mod's transport rules, exercised end to end over a small simulated world.
//! `SimOps` stands in for the host's neighbour adapter: plain containers and tanks behave the
//! way the memory world of PlutoLib's own tests behaves, and a pipe position is answered from
//! the pipe's saved data and inbox slots — inserts into a pipe land in the slot of the face
//! they came through and nothing can be taken out of a pipe, exactly what the registered
//! block entity types declare (and what the registry test below pins down).
use crate::common::face_index;
use crate::connections::{self, Family};
use crate::filter_pipe::{self, FaceMode, FilterState, ListMode};
use crate::fluid_pipe::{self, FlowState};
use crate::item_pipe::{self, PipeState, Transit};
use pluto_lib::{
    with_neighbours, with_ticking_dimension, with_world, BlockEntitySignal, BlockEntityTick, BlockEntityTypeRegistry, BlockPos, BlockState, Direction,
    FluidStack, Identifier, ItemSlot, MemoryBlockView, MemoryWorldOps, Nbt, NeighbourOps, NeighbourSlot, NeighbourTank, NbtCompound,
    TransferMode,
};
use std::collections::{BTreeMap, BTreeSet};

fn id(text: &str) -> Identifier {
    Identifier::parse(text).unwrap()
}
fn stack(text: &str, count: u32) -> ItemSlot {
    ItemSlot::new(id(text), count)
}
fn fluid(text: &str, amount: u32) -> FluidStack {
    FluidStack { fluid: id(text), amount, tag: None }
}

#[derive(Default)]
struct SimOps {
    states: BTreeMap<BlockPos, String>,
    chests: BTreeMap<BlockPos, Vec<Option<ItemSlot>>>,
    tanks: BTreeMap<BlockPos, Vec<(Option<FluidStack>, u32)>>,
    pipe_items: BTreeMap<BlockPos, Vec<Option<ItemSlot>>>,
    pipe_data: BTreeMap<BlockPos, NbtCompound>,
    /// Positions whose slots report `can_take` false (a casting table mid-cast).
    take_blocked: BTreeSet<BlockPos>,
}

impl SimOps {
    fn add_chest(&mut self, pos: BlockPos, state: &str, slots: Vec<Option<ItemSlot>>) {
        self.states.insert(pos, state.to_owned());
        self.chests.insert(pos, slots);
    }
    fn add_tank(&mut self, pos: BlockPos, state: &str, held: Option<FluidStack>, capacity: u32) {
        self.states.insert(pos, state.to_owned());
        self.tanks.insert(pos, vec![(held, capacity)]);
    }
    fn add_item_pipe(&mut self, pos: BlockPos, state: &str) {
        self.states.insert(pos, state.to_owned());
        self.pipe_data.insert(pos, NbtCompound::new());
        self.pipe_items.insert(pos, vec![None; 6]);
    }
    fn add_fluid_pipe(&mut self, pos: BlockPos, state: &str) {
        self.states.insert(pos, state.to_owned());
        self.pipe_data.insert(pos, NbtCompound::new());
    }
    fn tick_item(&mut self, pos: BlockPos, kind: item_pipe::Kind) {
        let mut data = self.pipe_data.remove(&pos).expect("item pipe data");
        let mut items = self.pipe_items.remove(&pos).expect("item pipe items");
        with_neighbours(self, || {
            let mut tick = BlockEntityTick { pos, data: &mut data, items: &mut items };
            item_pipe::tick_pipe(&mut tick, kind);
        });
        self.pipe_data.insert(pos, data);
        self.pipe_items.insert(pos, items);
    }
    fn add_filter_pipe(&mut self, pos: BlockPos, state: &str) {
        self.states.insert(pos, state.to_owned());
        self.pipe_data.insert(pos, NbtCompound::new());
        self.pipe_items.insert(pos, vec![None; filter_pipe::SLOT_COUNT]);
    }

    /// Registers the filter pipe's gate: the modes and the samples both into its saved
    /// data, exactly where the window leaves them (the modes by the buttons, the samples
    /// by the ghost callbacks).
    fn set_filter(&mut self, pos: BlockPos, samples: Vec<ItemSlot>, faces: [FaceMode; 6], list: ListMode) {
        let data = self.pipe_data.get_mut(&pos).expect("filter pipe data");
        let ids: Vec<Identifier> = samples.iter().map(|stack| stack.item.clone()).collect();
        let state = FilterState {
            faces: std::array::from_fn(|face| filter_pipe::FaceFilter { mode: faces[face], list, samples: ids.clone() }),
        };
        state.save_modes(data);
        state.save_samples(data);
    }

    fn tick_filter(&mut self, pos: BlockPos) {
        let mut data = self.pipe_data.remove(&pos).expect("filter pipe data");
        let mut items = self.pipe_items.remove(&pos).expect("filter pipe items");
        with_neighbours(self, || {
            let mut tick = BlockEntityTick { pos, data: &mut data, items: &mut items };
            filter_pipe::tick_pipe(&mut tick);
        });
        self.pipe_data.insert(pos, data);
        self.pipe_items.insert(pos, items);
    }

    /// Ticks the filter pipe with the world scope open over `world`, as the host
    /// opens it around a real ticker: a stack the pipe drops lands in the memory
    /// world's summon record instead of nowhere.
    fn tick_filter_dropping(&mut self, pos: BlockPos, world: &mut MemoryWorldOps) {
        let mut data = self.pipe_data.remove(&pos).expect("filter pipe data");
        let mut items = self.pipe_items.remove(&pos).expect("filter pipe items");
        with_ticking_dimension("minecraft:overworld", || {
            with_world(world, || {
                with_neighbours(self, || {
                    let mut tick = BlockEntityTick { pos, data: &mut data, items: &mut items };
                    filter_pipe::tick_pipe(&mut tick);
                });
            });
        });
        self.pipe_data.insert(pos, data);
        self.pipe_items.insert(pos, items);
    }

    /// Places a stack in a pipe's inbox slot for `face`, as an insert through that face
    /// would have left it.
    fn put_in_inbox(&mut self, pos: BlockPos, face: Direction, held: ItemSlot) {
        self.pipe_items.get_mut(&pos).expect("pipe items")[face_index(face)] = Some(held);
    }

    fn inbox(&self, pos: BlockPos, face: Direction) -> Option<&ItemSlot> {
        self.pipe_items.get(&pos).and_then(|items| items[face_index(face)].as_ref())
    }

    fn tick_fluid(&mut self, pos: BlockPos, kind: fluid_pipe::Kind) {
        let mut data = self.pipe_data.remove(&pos).expect("fluid pipe data");
        let mut items: Vec<Option<ItemSlot>> = Vec::new();
        with_neighbours(self, || {
            let mut tick = BlockEntityTick { pos, data: &mut data, items: &mut items };
            fluid_pipe::tick_pipe(&mut tick, kind);
        });
        self.pipe_data.insert(pos, data);
    }
    fn power_item(&mut self, pos: BlockPos, powered: bool) {
        let mut data = self.pipe_data.remove(&pos).expect("item pipe data");
        let mut items = self.pipe_items.remove(&pos).expect("item pipe items");
        let mut signal = BlockEntitySignal { pos, data: &mut data, items: &mut items, strength: if powered { 15 } else { 0 }, powered };
        item_pipe::signal_pipe(&mut signal);
        self.pipe_data.insert(pos, data);
        self.pipe_items.insert(pos, items);
    }
    fn power_fluid(&mut self, pos: BlockPos, powered: bool) {
        let mut data = self.pipe_data.remove(&pos).expect("fluid pipe data");
        let mut items: Vec<Option<ItemSlot>> = Vec::new();
        let mut signal = BlockEntitySignal { pos, data: &mut data, items: &mut items, strength: if powered { 15 } else { 0 }, powered };
        fluid_pipe::signal_pipe(&mut signal);
        self.pipe_data.insert(pos, data);
    }
    fn pipe_fluid(&mut self, pos: &BlockPos) -> Option<Option<FluidStack>> {
        let data = self.pipe_data.get_mut(pos)?;
        let mut items: Vec<Option<ItemSlot>> = Vec::new();
        let tick = BlockEntityTick { pos: *pos, data, items: &mut items };
        Some(tick.fluid(0))
    }
    fn set_pipe_fluid(&mut self, pos: &BlockPos, held: Option<FluidStack>) {
        if let Some(data) = self.pipe_data.get_mut(pos) {
            let mut items: Vec<Option<ItemSlot>> = Vec::new();
            let mut tick = BlockEntityTick { pos: *pos, data, items: &mut items };
            tick.set_fluid(0, held);
        }
    }
    fn fluid_amount(&mut self, pos: BlockPos) -> u32 {
        if self.pipe_data.contains_key(&pos) {
            return self.pipe_fluid(&pos).flatten().map_or(0, |stack| stack.amount);
        }
        self.tanks.get(&pos).and_then(|tanks| tanks.first()).and_then(|(held, _)| held.as_ref()).map_or(0, |stack| stack.amount)
    }
    fn item_total(&self, pos: BlockPos, item: &str) -> u32 {
        self.chests.get(&pos).into_iter().flatten().flatten().filter(|stack| stack.item == id(item)).map(|stack| stack.count).sum()
    }
}

impl NeighbourOps for SimOps {
    fn item_slots(&mut self, pos: BlockPos, _: Direction) -> Option<Vec<NeighbourSlot>> {
        if let Some(items) = self.pipe_items.get(&pos) {
            return Some(items.iter().enumerate().map(|(slot, stack)| NeighbourSlot { slot, stack: stack.clone(), can_take: false }).collect());
        }
        let blocked = self.take_blocked.contains(&pos);
        self.chests.get(&pos).map(|slots| {
            slots.iter().enumerate().map(|(slot, stack)| NeighbourSlot { slot, stack: stack.clone(), can_take: stack.is_some() && !blocked }).collect()
        })
    }

    fn extract_item(&mut self, pos: BlockPos, _: Direction, slot: usize, count: u32) -> Option<ItemSlot> {
        if self.pipe_items.contains_key(&pos) {
            return None;
        }
        let held = self.chests.get_mut(&pos)?.get_mut(slot)?;
        let stack = held.as_mut()?;
        let taken = count.min(stack.count);
        if taken == 0 {
            return None;
        }
        let mut out = stack.clone();
        out.count = taken;
        stack.count -= taken;
        if stack.count == 0 {
            *held = None;
        }
        Some(out)
    }

    fn insert_item(&mut self, pos: BlockPos, face: Direction, mut stack: ItemSlot) -> Option<ItemSlot> {
        if let Some(items) = self.pipe_items.get_mut(&pos) {
            let held = &mut items[face_index(face)];
            match held {
                Some(existing) if existing.item == stack.item && existing.custom_data == stack.custom_data && existing.damage == stack.damage => {
                    let room = 64u32.saturating_sub(existing.count).min(stack.count);
                    existing.count += room;
                    stack.count -= room;
                }
                None => {
                    *held = Some(stack.clone());
                    stack.count = 0;
                }
                _ => {}
            }
            return (stack.count > 0).then_some(stack);
        }
        let Some(slots) = self.chests.get_mut(&pos) else { return Some(stack) };
        for held in slots.iter_mut() {
            match held {
                Some(existing) if existing.item == stack.item && existing.custom_data == stack.custom_data && existing.damage == stack.damage => {
                    let room = 64u32.saturating_sub(existing.count).min(stack.count);
                    existing.count += room;
                    stack.count -= room;
                }
                None if stack.count > 0 => {
                    *held = Some(stack.clone());
                    stack.count = 0;
                }
                _ => {}
            }
            if stack.count == 0 {
                return None;
            }
        }
        Some(stack)
    }

    fn fluid_tanks(&mut self, pos: BlockPos, _: Direction) -> Option<Vec<NeighbourTank>> {
        if self.pipe_data.contains_key(&pos) {
            let held = self.pipe_fluid(&pos)?;
            return Some(vec![NeighbourTank { fluid: held, capacity: fluid_pipe::CAPACITY }]);
        }
        self.tanks.get(&pos).map(|tanks| tanks.iter().map(|(held, capacity)| NeighbourTank { fluid: held.clone(), capacity: *capacity }).collect())
    }

    fn drain_fluid(&mut self, pos: BlockPos, _: Direction, amount: u32) -> Option<FluidStack> {
        if self.pipe_data.contains_key(&pos) {
            let held = self.pipe_fluid(&pos)??;
            let taken = amount.min(held.amount);
            if taken == 0 {
                return None;
            }
            let left = held.amount - taken;
            self.set_pipe_fluid(&pos, (left > 0).then(|| fluid(&held.fluid.to_string(), left)));
            return Some(fluid(&held.fluid.to_string(), taken));
        }
        let tanks = self.tanks.get_mut(&pos)?;
        let (held, _) = tanks.iter_mut().find(|(held, _)| held.is_some())?;
        let stack = held.as_mut()?;
        let taken = amount.min(stack.amount);
        if taken == 0 {
            return None;
        }
        let out = fluid(&stack.fluid.to_string(), taken);
        stack.amount -= taken;
        if stack.amount == 0 {
            *held = None;
        }
        Some(out)
    }

    fn fill_fluid(&mut self, pos: BlockPos, _: Direction, stack: &FluidStack, execute: bool) -> u32 {
        if self.pipe_data.contains_key(&pos) {
            let held = self.pipe_fluid(&pos).flatten();
            let room = match &held {
                Some(own) if !own.same_fluid(stack) => 0,
                Some(own) => fluid_pipe::CAPACITY.saturating_sub(own.amount),
                None => fluid_pipe::CAPACITY,
            };
            let taken = room.min(stack.amount);
            if taken > 0 && execute {
                let merged = match held {
                    Some(mut own) => {
                        own.amount += taken;
                        own
                    }
                    None => fluid(&stack.fluid.to_string(), taken),
                };
                self.set_pipe_fluid(&pos, Some(merged));
            }
            return taken;
        }
        let Some(tanks) = self.tanks.get_mut(&pos) else { return 0 };
        for (held, capacity) in tanks.iter_mut() {
            let room = match held {
                Some(own) if !own.same_fluid(stack) => continue,
                Some(own) => capacity.saturating_sub(own.amount),
                None => *capacity,
            };
            let taken = room.min(stack.amount);
            if taken == 0 {
                continue;
            }
            if execute {
                match held {
                    Some(own) => own.amount += taken,
                    None => *held = Some(fluid(&stack.fluid.to_string(), taken)),
                }
            }
            return taken;
        }
        0
    }

    fn block_state(&mut self, pos: BlockPos) -> Option<String> {
        self.states.get(&pos).cloned()
    }
}

#[test]
fn ore_rides_from_a_chest_through_an_extraction_pipe_and_a_pipe_into_the_melter() {
    let (chest, extraction, pipe, melter) = ([0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(chest, "minecraft:chest", vec![Some(stack("minecraft:iron_ore", 3))]);
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=west]");
    sim.add_item_pipe(pipe, "pipes:item_pipe");
    sim.add_chest(melter, "tconstruct:seared_melter", vec![None, None]);
    sim.power_item(extraction, true);
    for _ in 0..60 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
        sim.tick_item(pipe, item_pipe::Kind::Transport);
    }
    assert_eq!(sim.item_total(chest, "minecraft:iron_ore"), 0, "the chest is empty");
    assert_eq!(sim.item_total(melter, "minecraft:iron_ore"), 3, "all three ores reached the melter, where its own ticker melts them");
}

#[test]
fn a_casting_tables_product_is_taken_only_once_it_can_be_taken() {
    let (table, extraction, chest) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    // The casting table: slot 0 is the cast (empty here), slot 1 the finished product.
    sim.add_chest(table, "tconstruct:seared_table", vec![None, Some(stack("tconstruct:iron_ingot", 1))]);
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=west]");
    sim.add_chest(chest, "minecraft:chest", vec![None]);
    sim.power_item(extraction, true);
    sim.take_blocked.insert(table);
    for _ in 0..30 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
    }
    assert_eq!(sim.item_total(table, "tconstruct:iron_ingot"), 1, "mid-cast (the side may not take): the product stays");
    assert_eq!(sim.item_total(chest, "tconstruct:iron_ingot"), 0);
    sim.take_blocked.remove(&table);
    for _ in 0..30 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
    }
    assert_eq!(sim.item_total(table, "tconstruct:iron_ingot"), 0);
    assert_eq!(sim.item_total(chest, "tconstruct:iron_ingot"), 1, "once the cast is done and the slot can be taken, the product rides to the chest");
}

#[test]
fn fluid_rides_from_the_smeltery_through_an_extraction_pipe_and_a_pipe_into_a_tank() {
    let (smeltery, extraction, pipe, tank) = ([0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_tank(smeltery, "tconstruct:smeltery_controller", Some(fluid("tconstruct:molten_iron", 900)), 4000);
    sim.add_fluid_pipe(extraction, "pipes:fluid_extraction_pipe[facing=west]");
    sim.add_fluid_pipe(pipe, "pipes:fluid_pipe");
    sim.add_tank(tank, "tconstruct:seared_ingot_tank", None, 4000);
    sim.power_fluid(extraction, true);
    for _ in 0..60 {
        sim.tick_fluid(extraction, fluid_pipe::Kind::Extraction);
        sim.tick_fluid(pipe, fluid_pipe::Kind::Transport);
    }
    let total = sim.fluid_amount(smeltery) + sim.fluid_amount(extraction) + sim.fluid_amount(pipe) + sim.fluid_amount(tank);
    assert_eq!(total, 900, "fluid is only ever moved, never created or lost");
    assert_eq!(sim.fluid_amount(smeltery), 0, "the smeltery is drained");
    assert!(sim.fluid_amount(tank) >= 600, "most of it reached the tank, the rest is still in the pipes: {}", sim.fluid_amount(tank));
}

#[test]
fn an_unpowered_extraction_pipe_pulls_nothing() {
    let (chest, extraction, dest) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(chest, "minecraft:chest", vec![Some(stack("minecraft:iron_ore", 2))]);
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=west]");
    sim.add_chest(dest, "minecraft:chest", vec![None]);
    for _ in 0..24 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
    }
    assert_eq!(sim.item_total(chest, "minecraft:iron_ore"), 2);
    assert_eq!(sim.item_total(dest, "minecraft:iron_ore"), 0);

    let (source, fluid_extraction, sink) = ([0, 66, 0], [1, 66, 0], [2, 66, 0]);
    sim.add_tank(source, "tconstruct:smeltery_controller", Some(fluid("tconstruct:molten_iron", 500)), 4000);
    sim.add_fluid_pipe(fluid_extraction, "pipes:fluid_extraction_pipe[facing=west]");
    sim.add_tank(sink, "tconstruct:seared_ingot_tank", None, 4000);
    for _ in 0..24 {
        sim.tick_fluid(fluid_extraction, fluid_pipe::Kind::Extraction);
    }
    assert_eq!(sim.fluid_amount(source), 500);
    assert_eq!(sim.fluid_amount(sink), 0);
}

#[test]
fn an_extraction_pipe_facing_its_own_run_pulls_from_the_chest_below() {
    let (extraction, pipe, dest, below) = ([1, 64, 0], [2, 64, 0], [3, 64, 0], [1, 63, 0]);
    let mut sim = SimOps::default();
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=east]");
    sim.add_item_pipe(pipe, "pipes:item_pipe");
    sim.add_chest(dest, "minecraft:chest", vec![None]);
    sim.add_chest(below, "minecraft:chest", vec![Some(stack("minecraft:cobblestone", 4))]);
    sim.power_item(extraction, true);
    for _ in 0..80 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
        sim.tick_item(pipe, item_pipe::Kind::Transport);
    }
    assert_eq!(sim.item_total(below, "minecraft:cobblestone"), 0, "the chest below is drained even though the pipe faces along its own run");
    assert_eq!(sim.item_total(dest, "minecraft:cobblestone"), 4, "and everything arrived at the end of the run");
}

#[test]
fn an_extraction_pipe_facing_its_own_run_pulls_from_a_chest_on_its_side() {
    let (extraction, pipe, dest, north) = ([1, 64, 0], [2, 64, 0], [3, 64, 0], [1, 64, -1]);
    let mut sim = SimOps::default();
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=east]");
    sim.add_item_pipe(pipe, "pipes:item_pipe");
    sim.add_chest(dest, "minecraft:chest", vec![None]);
    sim.add_chest(north, "minecraft:chest", vec![Some(stack("minecraft:iron_ore", 4))]);
    sim.power_item(extraction, true);
    for _ in 0..80 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
        sim.tick_item(pipe, item_pipe::Kind::Transport);
    }
    assert_eq!(sim.item_total(north, "minecraft:iron_ore"), 0, "the chest on the side is drained even though the pipe faces along its own run");
    assert_eq!(sim.item_total(dest, "minecraft:iron_ore"), 4, "and everything arrived at the end of the run");
}

#[test]
fn an_extraction_pipe_still_prefers_the_container_it_faces() {
    let (extraction, faced, below, dest) = ([1, 64, 0], [0, 64, 0], [1, 63, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(faced, "minecraft:chest", vec![Some(stack("minecraft:iron_ore", 3))]);
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=west]");
    sim.add_chest(below, "minecraft:chest", vec![Some(stack("minecraft:gold_ore", 2))]);
    sim.add_chest(dest, "minecraft:chest", vec![None]);
    sim.power_item(extraction, true);
    for _ in 0..60 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
    }
    assert_eq!(sim.item_total(faced, "minecraft:iron_ore"), 0, "the faced chest is drained first");
    assert_eq!(sim.item_total(dest, "minecraft:iron_ore"), 3, "and its contents arrived");
    assert_eq!(sim.item_total(below, "minecraft:gold_ore"), 2, "the chest below is untouched while the faced side has a container");
}

#[test]
fn an_extraction_pipe_facing_a_plain_block_pulls_from_the_chest_below() {
    let (extraction, dest, below, north) = ([1, 64, 0], [2, 64, 0], [1, 63, 0], [1, 64, -1]);
    let mut sim = SimOps::default();
    sim.states.insert(north, "minecraft:stone".to_owned());
    sim.add_item_pipe(extraction, "pipes:extraction_pipe[facing=north]");
    sim.add_chest(dest, "minecraft:chest", vec![None]);
    sim.add_chest(below, "minecraft:chest", vec![Some(stack("minecraft:cobblestone", 4))]);
    sim.power_item(extraction, true);
    for _ in 0..60 {
        sim.tick_item(extraction, item_pipe::Kind::Extraction);
    }
    assert_eq!(sim.item_total(below, "minecraft:cobblestone"), 0, "with no container faced, the scan finds the chest below");
    assert_eq!(sim.item_total(dest, "minecraft:cobblestone"), 4, "and everything arrived");
}

#[test]
fn a_fluid_extraction_pipe_facing_its_own_run_draws_from_the_tank_below() {
    let (extraction, pipe, dest, below) = ([1, 64, 0], [2, 64, 0], [3, 64, 0], [1, 63, 0]);
    let mut sim = SimOps::default();
    sim.add_fluid_pipe(extraction, "pipes:fluid_extraction_pipe[facing=east]");
    sim.add_fluid_pipe(pipe, "pipes:fluid_pipe");
    sim.add_tank(dest, "tconstruct:seared_ingot_tank", None, 4000);
    sim.add_tank(below, "tconstruct:seared_ingot_tank", Some(fluid("minecraft:water", 500)), 4000);
    sim.power_fluid(extraction, true);
    for _ in 0..60 {
        sim.tick_fluid(extraction, fluid_pipe::Kind::Extraction);
        sim.tick_fluid(pipe, fluid_pipe::Kind::Transport);
    }
    let total = sim.fluid_amount(extraction) + sim.fluid_amount(pipe) + sim.fluid_amount(dest) + sim.fluid_amount(below);
    assert_eq!(total, 500, "fluid is only ever moved, never created or lost");
    assert_eq!(sim.fluid_amount(below), 0, "the tank below is drained even though the pipe faces along its own run");
    assert!(sim.fluid_amount(dest) >= 250, "most of it reached the far tank, the rest is still in the pipes: {}", sim.fluid_amount(dest));
}

#[test]
fn a_junction_alternates_its_exits_and_never_sends_a_stack_back() {
    let (centre, north, south) = ([1, 64, 0], [1, 64, -1], [1, 64, 1]);
    let mut sim = SimOps::default();
    sim.add_item_pipe(centre, "pipes:item_pipe");
    sim.add_chest(north, "minecraft:chest", vec![None]);
    sim.add_chest(south, "minecraft:chest", vec![None]);
    for _ in 0..2 {
        sim.pipe_items.get_mut(&centre).unwrap()[face_index(Direction::West)] = Some(stack("minecraft:cobblestone", 1));
        for _ in 0..8 {
            sim.tick_item(centre, item_pipe::Kind::Transport);
        }
    }
    assert_eq!(sim.item_total(north, "minecraft:cobblestone"), 1, "the first stack takes the first exit");
    assert_eq!(sim.item_total(south, "minecraft:cobblestone"), 1, "the second stack takes the other exit (round robin)");
}

#[test]
fn a_full_destination_holds_the_stack_until_it_has_room() {
    let (pipe, dest) = ([1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_item_pipe(pipe, "pipes:item_pipe");
    sim.add_chest(dest, "minecraft:chest", vec![Some(stack("minecraft:stone", 64))]);
    sim.pipe_items.get_mut(&pipe).unwrap()[face_index(Direction::West)] = Some(stack("minecraft:cobblestone", 5));
    for _ in 0..16 {
        sim.tick_item(pipe, item_pipe::Kind::Transport);
    }
    assert_eq!(sim.item_total(dest, "minecraft:cobblestone"), 0);
    let held = PipeState::load(sim.pipe_data.get(&pipe).unwrap());
    assert_eq!(held.transit.len(), 1, "the stack waits inside the pipe; it is not dropped or voided");
    assert_eq!(held.transit[0].stack.count, 5);
    sim.chests.get_mut(&dest).unwrap()[0] = None;
    for _ in 0..16 {
        sim.tick_item(pipe, item_pipe::Kind::Transport);
    }
    assert_eq!(sim.item_total(dest, "minecraft:cobblestone"), 5, "with room again, the delivery completes");
}

#[test]
fn fluids_do_not_mix() {
    let (water, extraction) = ([0, 64, 0], [1, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_tank(water, "tconstruct:seared_ingot_tank", Some(fluid("minecraft:water", 500)), 4000);
    sim.add_fluid_pipe(extraction, "pipes:fluid_extraction_pipe[facing=west]");
    sim.set_pipe_fluid(&extraction, Some(fluid("minecraft:lava", 100)));
    sim.power_fluid(extraction, true);
    for _ in 0..10 {
        sim.tick_fluid(extraction, fluid_pipe::Kind::Extraction);
    }
    assert_eq!(sim.fluid_amount(extraction), 100, "the lava stays undiluted");
    assert_eq!(sim.fluid_amount(water), 500, "no water was drawn into a lava pipe");

    let (west, east) = ([3, 64, 0], [4, 64, 0]);
    sim.add_fluid_pipe(west, "pipes:fluid_pipe");
    sim.add_fluid_pipe(east, "pipes:fluid_pipe");
    sim.set_pipe_fluid(&west, Some(fluid("minecraft:lava", 100)));
    sim.set_pipe_fluid(&east, Some(fluid("minecraft:water", 100)));
    for _ in 0..10 {
        sim.tick_fluid(west, fluid_pipe::Kind::Transport);
    }
    assert_eq!(sim.fluid_amount(west), 100);
    assert_eq!(sim.fluid_amount(east), 100, "neighbouring pipes of different fluids exchange nothing");
}

#[test]
fn saved_state_round_trips_through_data() {
    let mut custom = NbtCompound::new();
    custom.insert("Material".to_owned(), pluto_lib::Nbt::String("tconstruct:iron".to_owned()));
    let mut stack = stack("tconstruct:pick_head", 1);
    stack.damage = 7;
    stack.max_damage = Some(250);
    stack.custom_data = custom;
    let state = PipeState {
        transit: vec![Transit { stack, from: Direction::West, to: Direction::East, ticks: 3, retries: 1, returning: true }],
        cursor: 2,
        powered: true,
        clock: 5,
    };
    let mut data = NbtCompound::new();
    state.save(&mut data);
    assert_eq!(PipeState::load(&data), state);
    assert_eq!(PipeState::load(&NbtCompound::new()), PipeState::default());

    let flow = FlowState { powered: true, cursor: 4 };
    let mut data = NbtCompound::new();
    flow.save(&mut data);
    assert_eq!(FlowState::load(&data), flow);
}

#[test]
fn connections_follow_the_neighbour_and_the_family() {
    let mut view = MemoryBlockView::default();
    view.blocks.insert([1, 64, 0], BlockState::parse("minecraft:chest").unwrap());
    let base = BlockState::parse("pipes:extraction_pipe").unwrap();
    // The chest at x=1 is clicked on its west face, so the pipe lands at x=0 facing back east.
    let placed = connections::placement(base, [0, 64, 0], Direction::West, &view, Family::Items, true);
    assert_eq!(placed.property("east"), Some("true"), "an arm toward the chest");
    assert_eq!(placed.property("facing"), Some("east"), "it pulls out of the block it was placed against");
    assert_eq!(placed.property("north"), Some("false"));
    let air = BlockState::parse("minecraft:air").unwrap();
    let cleared = connections::shape_update(&placed, Direction::East, Some(&air), Family::Items).unwrap();
    assert_eq!(cleared.property("east"), Some("false"), "the arm goes when the neighbour does");
    assert!(!connections::connectable(Family::Fluids, &BlockState::parse("minecraft:chest").unwrap()));
    assert!(connections::connectable(Family::Fluids, &BlockState::parse("tconstruct:seared_ingot_tank").unwrap()));
    assert!(connections::connectable(Family::Items, &BlockState::parse("tconstruct:seared_table").unwrap()));
    assert!(connections::connectable(Family::Items, &BlockState::parse("tconstruct:seared_melter").unwrap()));
}

#[test]
fn the_registered_types_open_one_inbox_slot_per_face_and_refuse_takes() {
    item_pipe::register();
    fluid_pipe::register();
    for face in Direction::ALL {
        let access = BlockEntityTypeRegistry::sided_access("pipes:item_pipe", face).expect("item pipe sided access");
        assert_eq!(access.insert, vec![face_index(face)], "face {face:?} inserts into its own slot");
        assert!(access.take.is_empty(), "nothing may be taken out of a pipe");
    }
    let data = NbtCompound::new();
    let items: Vec<Option<ItemSlot>> = vec![None; 6];
    let ore = stack("minecraft:iron_ore", 1);
    let allowed = |slot: usize, face: Option<Direction>, mode: TransferMode| {
        BlockEntityTypeRegistry::item_transfer_allowed("pipes:item_pipe", [0, 0, 0], &data, &items, slot, face, mode, ore.clone())
    };
    assert!(allowed(face_index(Direction::East), Some(Direction::East), TransferMode::Insert));
    assert!(!allowed(face_index(Direction::West), Some(Direction::East), TransferMode::Insert), "a stack may only enter through the slot of the face it arrives on");
    assert!(!allowed(face_index(Direction::East), Some(Direction::East), TransferMode::Take), "takes are refused");
    let tanks = BlockEntityTypeRegistry::read_tanks("pipes:fluid_pipe", &NbtCompound::new()).expect("fluid pipe tanks");
    assert_eq!(tanks.len(), 1);
    assert_eq!(tanks[0].capacity, fluid_pipe::CAPACITY);
}

#[test]
fn a_whitelist_filter_pipe_passes_listed_items_and_returns_the_rest() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(west, "minecraft:chest", vec![None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], [FaceMode::Filter; 6], ListMode::Whitelist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:iron_ingot", 3));
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(east, "minecraft:iron_ingot"), 3, "the listed item crossed the filter pipe");
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "the unlisted item never crossed");
    assert_eq!(sim.item_total(west, "minecraft:gold_ingot"), 2, "the refused item rode back to the input chest");
    assert!(sim.inbox(filter, Direction::West).is_none(), "and it is not left waiting in the inbox");
}

#[test]
fn a_blacklist_filter_pipe_refuses_the_listed_items_only() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    // Two slots: the crossed iron and the returned gold both land in this chest.
    sim.add_chest(west, "minecraft:chest", vec![None, None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    sim.set_filter(filter, vec![stack("minecraft:gold_ingot", 1)], [FaceMode::Filter; 6], ListMode::Blacklist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    sim.put_in_inbox(filter, Direction::East, stack("minecraft:iron_ingot", 1));
    // The iron sits in the east inbox, so its run crosses toward the west chest instead.
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(west, "minecraft:iron_ingot"), 1, "the unlisted item crossed");
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "the listed item was refused");
    assert_eq!(sim.item_total(west, "minecraft:gold_ingot"), 2, "and the refused item rode back to the input chest");
    assert!(sim.inbox(filter, Direction::West).is_none(), "it does not wait in its inbox");
}

#[test]
fn a_closed_face_passes_nothing_even_for_a_listed_item() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(west, "minecraft:chest", vec![None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    let mut faces = [FaceMode::Filter; 6];
    faces[face_index(Direction::East)] = FaceMode::Closed;
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], faces, ListMode::Whitelist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:iron_ingot", 3));
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(east, "minecraft:iron_ingot"), 0, "the only exit is closed, so nothing crossed");
    assert_eq!(sim.item_total(west, "minecraft:iron_ingot"), 3, "the refused stack rode back to the input chest");
    assert!(sim.inbox(filter, Direction::West).is_none(), "it does not wait in the inbox for the face to open");
}

#[test]
fn a_refused_stack_rides_back_through_the_filter_pipe() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(west, "minecraft:chest", vec![None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], [FaceMode::Filter; 6], ListMode::Whitelist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    sim.tick_filter(filter);
    // One tick in, the refused stack is on its way back: a return ride headed for
    // the entry face, starting from the exit it was refused at — the transit the
    // renderer draws, running the route backwards.
    let state = PipeState::load(sim.pipe_data.get(&filter).expect("filter data"));
    assert_eq!(state.transit.len(), 1, "the refused stack left the inbox on a return ride");
    assert!(state.transit[0].returning, "the ride is marked as a return");
    assert_eq!((state.transit[0].from, state.transit[0].to), (Direction::East, Direction::West), "the ride runs the route backwards");
    for _ in 0..8 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(west, "minecraft:gold_ingot"), 2, "the returned stack reached the input side");
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "and it never crossed");
    assert!(sim.inbox(filter, Direction::West).is_none(), "nothing is left waiting in the filter");
}

#[test]
fn a_refused_stack_with_nowhere_to_go_back_to_drops_at_the_filter_pipe() {
    let (filter, east) = ([1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], [FaceMode::Filter; 6], ListMode::Whitelist);
    // The stack sits in the west inbox, but no block stands on the west face:
    // whatever delivered it is gone, so it cannot ride back.
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    let mut world = MemoryWorldOps::default();
    sim.tick_filter_dropping(filter, &mut world);
    assert_eq!(world.summons.len(), 1, "the stack dropped at the filter pipe");
    let drop = &world.summons[0];
    assert_eq!(drop.kind, "minecraft:item");
    assert_eq!(drop.pos, [1.5, 64.5, 0.5], "dropped at the pipe's own position");
    let item = drop.nbt.get("Item").and_then(|nbt| nbt.as_compound()).expect("the drop carries its stack");
    assert_eq!(item.get("id"), Some(&Nbt::String("minecraft:gold_ingot".to_owned())));
    assert_eq!(item.get("count"), Some(&Nbt::Int(2)));
    assert!(sim.inbox(filter, Direction::West).is_none(), "the dropped stack is not also held");
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "and it never crossed");
}

#[test]
fn a_return_ride_that_stays_blocked_drops_instead_of_holding_forever() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    // The input chest is full of stone: the returned stack has nowhere to land.
    sim.add_chest(west, "minecraft:chest", vec![Some(stack("minecraft:stone", 64))]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], [FaceMode::Filter; 6], ListMode::Whitelist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    let mut world = MemoryWorldOps::default();
    for _ in 0..40 {
        sim.tick_filter_dropping(filter, &mut world);
    }
    assert_eq!(world.summons.len(), 1, "after a few blocked retries the stack dropped at the pipe");
    assert_eq!(world.summons[0].kind, "minecraft:item");
    let state = PipeState::load(sim.pipe_data.get(&filter).expect("filter data"));
    assert!(state.transit.is_empty(), "nothing is still riding or waiting");
    assert!(sim.inbox(filter, Direction::West).is_none());
    assert_eq!(sim.item_total(west, "minecraft:gold_ingot"), 0, "the full chest never took it");
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "and it never crossed");
}

#[test]
fn open_faces_pass_everything_listed_or_not() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    sim.add_chest(west, "minecraft:chest", vec![None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    let mut faces = [FaceMode::Filter; 6];
    faces[face_index(Direction::West)] = FaceMode::Open;
    faces[face_index(Direction::East)] = FaceMode::Open;
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], faces, ListMode::Whitelist);
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 2));
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 2, "an unlisted item crossed between two open faces");
}

#[test]
fn filter_modes_and_samples_survive_a_save_load_round_trip() {
    let mut state = FilterState::default();
    state.faces[face_index(Direction::Up)].mode = FaceMode::Open;
    state.faces[face_index(Direction::Down)].mode = FaceMode::Closed;
    state.faces[face_index(Direction::East)].list = ListMode::Blacklist;
    state.faces[face_index(Direction::East)].samples = vec![id("minecraft:iron_ingot")];
    let mut data = NbtCompound::new();
    state.save_modes(&mut data);
    state.save_samples(&mut data);
    assert_eq!(FilterState::load(&data), state, "each face's mode, list and samples from the data");
    assert_eq!(FilterState::load(&NbtCompound::new()), FilterState::default(), "an untouched pipe filters by empty whitelists");
}

#[test]
fn the_filter_pipe_opens_only_its_inbox_and_never_judges_an_entry() {
    filter_pipe::register();
    for face in Direction::ALL {
        let access = BlockEntityTypeRegistry::sided_access("pipes:filter_pipe", face).expect("filter pipe sided access");
        assert_eq!(access.insert, vec![face_index(face)], "one inbox slot per face");
        assert!(access.take.is_empty(), "nothing may be taken out of a pipe");
    }
    let mut data = NbtCompound::new();
    let mut gate = FilterState::default();
    for face in gate.faces.iter_mut() {
        face.samples = vec![id("minecraft:iron_ingot")];
    }
    gate.save_modes(&mut data);
    gate.save_samples(&mut data);
    let items = vec![None; filter_pipe::SLOT_COUNT];
    let allowed = |held: ItemSlot, slot: usize, face: Option<Direction>, mode: TransferMode| {
        BlockEntityTypeRegistry::item_transfer_allowed("pipes:filter_pipe", [0, 0, 0], &data, &items, slot, face, mode, held)
    };
    assert!(allowed(stack("minecraft:iron_ingot", 1), face_index(Direction::East), Some(Direction::East), TransferMode::Insert), "a listed item may enter");
    assert!(allowed(stack("minecraft:gold_ingot", 1), face_index(Direction::East), Some(Direction::East), TransferMode::Insert), "an unlisted item may also enter: entry is never judged, the gate judges exits");
    assert!(!allowed(stack("minecraft:iron_ingot", 1), face_index(Direction::West), Some(Direction::East), TransferMode::Insert), "the slot must be the entry face's own");
    assert!(!allowed(stack("minecraft:iron_ingot", 1), face_index(Direction::East), Some(Direction::East), TransferMode::Take), "takes are refused");
    assert!(connections::connectable(Family::Items, &BlockState::parse("pipes:filter_pipe").unwrap()), "item pipes connect to a filter pipe");
}

#[test]
fn each_exit_face_judges_by_its_own_list() {
    let (west, filter, east) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut sim = SimOps::default();
    // Two slots: the crossed iron and the returned gold both land in this chest.
    sim.add_chest(west, "minecraft:chest", vec![None, None]);
    sim.add_filter_pipe(filter, "pipes:filter_pipe");
    sim.add_chest(east, "minecraft:chest", vec![None]);
    // Every face filters by a whitelist holding iron, except the east face, which is closed.
    let mut faces = [FaceMode::Filter; 6];
    faces[face_index(Direction::East)] = FaceMode::Closed;
    sim.set_filter(filter, vec![stack("minecraft:iron_ingot", 1)], faces, ListMode::Whitelist);
    // Iron arriving from the east leaves westward: the west face's own list passes it.
    sim.put_in_inbox(filter, Direction::East, stack("minecraft:iron_ingot", 2));
    // Gold arriving from the west could only leave eastward, and the east face is closed.
    sim.put_in_inbox(filter, Direction::West, stack("minecraft:gold_ingot", 1));
    for _ in 0..12 {
        sim.tick_filter(filter);
    }
    assert_eq!(sim.item_total(west, "minecraft:iron_ingot"), 2, "the exit face's own whitelist passed the iron");
    assert_eq!(sim.item_total(east, "minecraft:gold_ingot"), 0, "the closed exit face passed nothing");
    assert_eq!(sim.item_total(west, "minecraft:gold_ingot"), 1, "the refused gold rode back to the input chest");
    assert!(sim.inbox(filter, Direction::West).is_none(), "the gold does not wait in its inbox");
}
