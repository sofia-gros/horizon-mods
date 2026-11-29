//! The filter pipe: an item pipe with a gate. A stack riding the run may cross a face of the
//! filter pipe only when that face's mode lets it: a face can apply the pipe's filter list,
//! pass everything, or pass nothing, and the list itself is a whitelist or a blacklist. The
//! list is registered in the pipe's own window — right-click the pipe, put one of an item in
//! a filter slot as its sample, and click the face squares to set how each side treats it —
//! in the style of the classic conduit filters. Items only; fluids have no filter pipe.
//!
//! How the state is kept: the window's nine sample slots are ghost slots — clicking one
//! with an item on the cursor registers that item as the sample and consumes nothing, and
//! clicking it empty (or right-clicking it) clears the sample. The ghost callback mirrors
//! each sample into the saved data beside the modes and the transit state, so a configured
//! pipe survives save/load exactly as it was. Routing reads both through [`FilterState`]:
//! the transfer rule refuses a refused stack at the entry face, and the ticker's filtered
//! routing (`item_pipe::tick_filtered`) holds or re-routes whatever the faces refuse later.
use crate::common::{face_index, FILTER_PIPE, NAMESPACE};
use crate::item_pipe::{tick_filtered, Around, PipeState};
use pluto_lib::{
    BlockEntityTick, BlockEntityType, BlockEntityTypeRegistry, Direction, GhostSlot, Identifier, ItemSlot, MenuButton,
    Nbt, NbtCompound, NbtCompoundExt, ScreenClick, ScreenDraw, ScreenHandlerRegistry, ScreenHandlerType, ScreenLayout,
    SidedAccess, SlotRule, TransferMode,
};

/// The block entity's first filter slot; the six before it are the per-face inbox slots of
/// every item pipe, and the ones after the filter slots are spares the window hides.
pub const FILTER_FIRST: usize = 6;
/// How many samples the window registers (a 3x3 grid).
pub const FILTER_SLOTS: usize = 9;
/// The block entity's slot count: 6 inbox + 9 filter + 3 spare, matching the menu below.
pub const SLOT_COUNT: usize = 18;
/// The menu the game opens for the filter pipe: Pipes' own menu type, declared in
/// `data/pipes/sunrise/menu/filter.json` with the same 18 slots and the 7 data slots
/// the modes ride. A vanilla type (generic_9x2) would be drawn by the game's own
/// screen, and the host routes a menu's clicks and buttons to a mod's handler only
/// for a mod-declared type — on a vanilla type the window stays a plain container
/// and the samples and controls below never run.
const MENU: &str = "pipes:filter";
/// The window's button id for the whitelist/blacklist toggle (the faces are 0..6).
const LIST_BUTTON: i32 = 6;

/// What one face of the filter pipe does with a stack that would cross it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceMode {
    /// The filter list decides (the whitelist/blacklist below).
    Filter,
    /// Everything crosses, listed or not.
    Open,
    /// Nothing crosses.
    Closed,
}

impl FaceMode {
    fn code(self) -> i32 {
        match self {
            FaceMode::Filter => 0,
            FaceMode::Open => 1,
            FaceMode::Closed => 2,
        }
    }

    fn from_code(code: i32) -> Self {
        match code {
            1 => FaceMode::Open,
            2 => FaceMode::Closed,
            _ => FaceMode::Filter,
        }
    }

    /// The next mode a click on the face's square cycles to.
    fn next(self) -> Self {
        match self {
            FaceMode::Filter => FaceMode::Open,
            FaceMode::Open => FaceMode::Closed,
            FaceMode::Closed => FaceMode::Filter,
        }
    }
}

/// Whether the filter list names what may pass or what may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListMode {
    /// Only listed items pass a filtering face.
    Whitelist,
    /// Listed items are refused at a filtering face; everything else passes.
    Blacklist,
}

/// The filter pipe's gate: the six face modes, the list mode, and the registered items.
/// Everything lives in the block entity's saved data — the modes under `filter_faces` /
/// `filter_list`, the samples as the positional `filter_samples` string list the ghost
/// callbacks maintain — so a state is assembled wherever the data is at hand (a tick, a
/// transfer rule, a menu button).
#[derive(Clone, Debug, PartialEq)]
pub struct FilterState {
    pub faces: [FaceMode; 6],
    pub list: ListMode,
    pub samples: Vec<Identifier>,
}

impl Default for FilterState {
    fn default() -> Self {
        FilterState { faces: [FaceMode::Filter; 6], list: ListMode::Whitelist, samples: Vec::new() }
    }
}

/// The saved sample ids, one per window slot (an empty string is an empty slot): the
/// positional `filter_samples` list the ghost callbacks maintain in the saved data.
fn sample_slots(data: &NbtCompound) -> Vec<String> {
    let mut ids = vec![String::new(); FILTER_SLOTS];
    if let Some(Nbt::List(list)) = data.get("filter_samples") {
        for (slot, entry) in ids.iter_mut().zip(list.iter()) {
            if let Nbt::String(id) = entry {
                *slot = id.clone();
            }
        }
    }
    ids
}

impl FilterState {
    /// The gate as the saved data currently says it is.
    pub fn load(data: &NbtCompound) -> Self {
        let mut state = FilterState::load_modes(data);
        state.samples = sample_slots(data).into_iter().filter_map(|id| Identifier::parse(&id).ok()).collect();
        state
    }

    /// Only the modes, for the places that judge or change them without the slots at hand.
    pub fn load_modes(data: &NbtCompound) -> Self {
        let mut state = FilterState::default();
        if let Some(Nbt::IntArray(codes)) = data.get("filter_faces") {
            for (face, code) in state.faces.iter_mut().zip(codes.iter()) {
                *face = FaceMode::from_code(*code);
            }
        }
        if data.get_int("filter_list", 0) != 0 {
            state.list = ListMode::Blacklist;
        }
        state
    }

    /// Writes the modes back to the saved data (the samples have their own key, below).
    pub fn save_modes(&self, data: &mut NbtCompound) {
        let codes = self.faces.iter().map(|mode| mode.code()).collect();
        data.insert("filter_faces".to_owned(), Nbt::IntArray(codes));
        data.insert("filter_list".to_owned(), Nbt::Int(i32::from(self.list == ListMode::Blacklist)));
    }

    /// Writes the registered samples back to the saved data, at the head of the
    /// positional `filter_samples` list (the ghost callbacks maintain the same key in
    /// place, one entry per window slot).
    pub fn save_samples(&self, data: &mut NbtCompound) {
        let mut ids: Vec<Nbt> = self.samples.iter().map(|item| Nbt::String(item.to_string())).collect();
        ids.resize(FILTER_SLOTS, Nbt::String(String::new()));
        data.insert("filter_samples".to_owned(), Nbt::List(ids));
    }

    pub fn face_mode(&self, face: Direction) -> FaceMode {
        self.faces[face_index(face)]
    }

    /// Whether `stack` may cross `face` of this pipe, in either direction: the entry face
    /// and the exit face are judged by the same rule, which is what the window's one square
    /// per face promises.
    pub fn allows(&self, face: Direction, stack: &ItemSlot) -> bool {
        match self.face_mode(face) {
            FaceMode::Open => true,
            FaceMode::Closed => false,
            FaceMode::Filter => {
                let listed = self.samples.iter().any(|item| *item == stack.item);
                match self.list {
                    ListMode::Whitelist => listed,
                    ListMode::Blacklist => !listed,
                }
            }
        }
    }

    /// Cycles one face's mode (a click on its square in the window).
    pub fn cycle_face(&mut self, face: Direction) {
        let index = face_index(face);
        self.faces[index] = self.faces[index].next();
    }

    /// Swaps the list between whitelist and blacklist (the window's list button).
    pub fn toggle_list(&mut self) {
        self.list = match self.list {
            ListMode::Whitelist => ListMode::Blacklist,
            ListMode::Blacklist => ListMode::Whitelist,
        };
    }
}

/// The window's square for a face, in GUI pixels from the window's top left: two columns of
/// three on the window's left side, in `Direction::ALL` order (down, up, north, south, west,
/// east). The draw and the click share these, so what is drawn is what is pressed.
fn face_rect(face: Direction) -> [f32; 4] {
    let index = face_index(face) as f32;
    [8.0 + (index % 2.0) * 18.0, 17.0 + (index / 2.0).floor() * 18.0, 16.0, 16.0]
}

/// The window's whitelist/blacklist button, in the control column under the face squares.
const LIST_RECT: [f32; 4] = [6.0, 76.0, 48.0, 16.0];

/// How far the window's content sits from the panel's left edge: the control column (the
/// face squares, the list button and the legend) hugs the panel's left edge, and the filter
/// grid and the player's inventory live to its right.
const COLUMN_SHIFT: f32 = 58.0;

fn inside(at: [f32; 2], rect: [f32; 4]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

/// The window's layout: the panel is widened by the control column on its left edge; the
/// six inbox slots and the three spares are hidden (they are not the window's business),
/// the nine filter slots sit in a 3x3 grid right of the column, and the player's inventory
/// sits below them, shifted by the same column. The window draws its own labels: the
/// game's default label spots are fixed for the unwidened panel and would land on the
/// column.
fn layout() -> ScreenLayout {
    let mut layout = ScreenLayout::new(176.0 + COLUMN_SHIFT, 166.0).with_own_labels().inventory_at(8.0 + COLUMN_SHIFT, 84.0);
    for _ in 0..FILTER_FIRST {
        layout = layout.hidden_slot();
    }
    for slot in 0..FILTER_SLOTS {
        layout = layout.slot(62.0 + COLUMN_SHIFT + (slot % 3) as f32 * 18.0, 17.0 + (slot / 3) as f32 * 18.0);
    }
    for _ in 0..SLOT_COUNT - FILTER_FIRST - FILTER_SLOTS {
        layout = layout.hidden_slot();
    }
    layout
}

/// Draws the gate's current state: one square per face, coloured by its mode (blue applies
/// the list, green passes everything, red passes nothing) with the face's initial, the mode's
/// initial under it, and the list button naming the list's kind. The modes arrive through
/// the menu's data slots, which the ticker mirrors from the saved data every tick.
///
/// The canvas paints in absolute GUI pixels and `draw.origin` is the window's top left, so
/// every window-relative rect is shifted by the origin before it is painted — the rects
/// themselves stay window-relative and shared with `click`, whose press point already
/// arrives window-relative. (Without the shift the controls painted at the display's top
/// left, far from the centred window, while the presses were tested against the window.)
fn draw(draw: &mut ScreenDraw<'_>) {
    let origin = draw.origin;
    let rect_at = |rect: [f32; 4]| [rect[0] + origin[0], rect[1] + origin[1], rect[2], rect[3]];
    let point_at = |point: [f32; 2]| [point[0] + origin[0], point[1] + origin[1]];
    let mode = |index: usize| FaceMode::from_code(draw.data.get(index).copied().unwrap_or(0));
    for face in Direction::ALL {
        let rect = face_rect(face);
        let colour = match mode(face_index(face)) {
            FaceMode::Filter => 0xFF2F5D8A,
            FaceMode::Open => 0xFF3F7A3F,
            FaceMode::Closed => 0xFF8A2F2F,
        };
        draw.canvas.fill(rect_at(rect), colour);
        draw.canvas.text(&face.name()[..1].to_uppercase(), point_at([rect[0] + 5.0, rect[1] + 1.0]), 0xFFFFFF, false);
        let initial = match mode(face_index(face)) {
            FaceMode::Filter => "F",
            FaceMode::Open => "O",
            FaceMode::Closed => "X",
        };
        draw.canvas.text(initial, point_at([rect[0] + 5.0, rect[1] + 9.0]), 0xFFFFFF, false);
    }
    draw.canvas.fill(rect_at(LIST_RECT), 0xFF404040);
    let list = if draw.data.get(LIST_BUTTON as usize).copied().unwrap_or(0) != 0 { "Black" } else { "White" };
    draw.canvas.text(list, point_at([LIST_RECT[0] + 4.0, LIST_RECT[1] + 4.0]), 0xFFFFFF, false);
    draw.canvas.text("F filter", point_at([8.0, 100.0]), 0x404040, false);
    draw.canvas.text("O open", point_at([8.0, 110.0]), 0x404040, false);
    draw.canvas.text("X shut", point_at([8.0, 120.0]), 0x404040, false);
    draw.canvas.text("Filter Pipe", point_at([8.0 + COLUMN_SHIFT, 6.0]), 0x404040, false);
    draw.canvas.text("Inventory", point_at([8.0 + COLUMN_SHIFT, 72.0]), 0x404040, false);
}

/// Answers which of the window's own controls a press over no slot is on: a face square is
/// that face's button, the list button is its own, and anything else is the game's.
fn click(click: &ScreenClick<'_>) -> Option<i32> {
    if click.right {
        return None;
    }
    for face in Direction::ALL {
        if inside(click.at, face_rect(face)) {
            return Some(face_index(face) as i32);
        }
    }
    if inside(click.at, LIST_RECT) {
        return Some(LIST_BUTTON);
    }
    None
}

/// A window button was pressed on the server: a face square cycles that face's mode, the
/// list button swaps the list's kind. The saved data is the authority; the menu data slot
/// is set too, so the pressing window redraws at once.
fn on_button(button: &mut MenuButton<'_>) {
    let mut state = FilterState::load_modes(button.data);
    if (0..6).contains(&button.id) {
        let face = Direction::ALL[button.id as usize];
        state.cycle_face(face);
        state.save_modes(button.data);
        button.set_data(button.id as usize, state.face_mode(face).code());
    } else if button.id == LIST_BUTTON {
        state.toggle_list();
        state.save_modes(button.data);
        button.set_data(LIST_BUTTON as usize, i32::from(state.list == ListMode::Blacklist));
    }
}

pub(crate) fn tick_pipe(ctx: &mut BlockEntityTick<'_>) {
    let mut state = PipeState::load(ctx.data);
    let filter = FilterState::load(ctx.data);
    // The open window reads the modes from the menu's data slots; mirror them every tick
    // so a window opened after the modes were set shows them as they are.
    for face in Direction::ALL {
        ctx.set_menu_data(face_index(face), filter.face_mode(face).code());
    }
    ctx.set_menu_data(LIST_BUTTON as usize, i32::from(filter.list == ListMode::Blacklist));
    let mut world = Around { pos: ctx.pos };
    tick_filtered(&mut state, ctx.items, &mut world, &|face, stack| filter.allows(face, stack));
    state.save(ctx.data);
}

pub fn register() {
    let block = Identifier::new(NAMESPACE, FILTER_PIPE).expect("valid pipe id");
    BlockEntityTypeRegistry::register(
        BlockEntityType::new(block.clone())
            .item_slots(SLOT_COUNT as u32)
            .menu(MENU)
            // Clients are sent the saved data so the renderer can draw the stacks in
            // transit, as with the other item pipes.
            .sync_data()
            .ticker(tick_pipe)
            // One inbox slot per face, inserts only; the filter and spare slots are not
            // open to automation at all, and nothing may be taken out of a pipe.
            .sided_access(|face| SidedAccess { insert: vec![face_index(face)], take: Vec::new() })
            .item_transfer_rule(|transfer| {
                let Some(face) = transfer.face else { return false };
                transfer.mode == TransferMode::Insert
                    && transfer.slot == face_index(face)
                    && FilterState::load(transfer.data).allows(face, &transfer.stack)
            }),
    );
    let mut window = ScreenHandlerType::new(block, layout()).on_draw(draw).on_click(click).on_button(on_button);
    // A ghost sample is data, never a stack: the game's own routing (a shift-clicked stack
    // looking for a home, a drag) must never place a real stack into a sample slot —
    // samples are registered only through the ghost clicks below.
    window = window.on_slot_rule(|rule: &mut SlotRule<'_>| {
        if (FILTER_FIRST..FILTER_FIRST + FILTER_SLOTS).contains(&rule.slot) {
            rule.may_place = false;
        }
    });
    // The sample slots are ghost slots: a click registers the clicked item as the
    // sample and consumes nothing, an empty or right click clears it, and the
    // callback mirrors the sample into the saved data, where FilterState reads
    // the list from.
    for slot in 0..FILTER_SLOTS {
        window = window.on_ghost_slot(FILTER_FIRST + slot, move |ghost: &mut GhostSlot<'_>| {
            let mut ids = sample_slots(ghost.data);
            ids[slot] = ghost.sample.as_ref().map(|stack| stack.item.to_string()).unwrap_or_default();
            ghost.data.insert("filter_samples".to_owned(), Nbt::List(ids.into_iter().map(Nbt::String).collect()));
        });
    }
    ScreenHandlerRegistry::register(window);
}
