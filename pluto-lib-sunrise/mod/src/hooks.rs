//! The Sunrise bridge: it turns Sunrise's mod_api hook points into PlutoLib's Fabric-like events.
//!
//! The direction is the inverse of the old woven bridge. Nothing in this crate names a game crate:
//! the hook points arrive as `mod_api` events, and the woven support modules come and register
//! themselves into the pure registries this crate owns (see SUNRISE.md, L2). What a hook body
//! cannot reach through `mod_api` stays unwired and is listed in the L2 disposition table rather
//! than faked.

use mod_api::{
    AttachmentCodec, AttachmentDescriptor, AttachmentError, AttachmentKey, AttachmentSyncCodec,
    CodecContext, Compound, Holder, PayloadBytes, PayloadId, Registrar, RegistrationContext,
    SoundSource, Tag, Text,
};
use mod_api::{HostTransaction, ResourceHandler};

use crate::pure::entity_events_v1::{self, LivingDamage};
use crate::pure::living_fall_v1::{self, LivingFall};
use crate::pure::living_entity_behavior::{EquipmentDropChanceContext, JumpPowerContext, LivingEntityBehaviors};
use crate::pure::recipe_api_v1;
use crate::pure::player_api::{self, PlayerOps};
use mod_api::ItemStack;
use crate::pure::base::{Identifier, Nbt, NbtCompound};
use crate::pure::block_entity_api_v1::{self, FluidStack, ItemSlot};
use crate::pure::neighbour_api_v1::{self, NeighbourOps, NeighbourSlot, NeighbourTank};
use crate::pure::entity_api_v1::{self, EntityOps};
use crate::pure::dispense_api_v1::{self, DispenseBehavior};
use crate::pure::fishing_api_v1::{self, Fishing, Grapple};
use crate::pure::fov_api_v1::{self, FovSlot, FovStack};
use crate::pure::highlight_api_v1;
use crate::pure::fluid_storage_api_v1::{BlockEntityStore, FluidStorage};
use crate::pure::item_storage_api_v1::ItemStorage;
use crate::pure::block_entity_renderer_api_v1::{self, BlockEntityCanvas, ItemDisplayContext, ModelPart, ModelPolygon, ModelVertex, PartPose};
use crate::pure::screen_handler_api_v1::{self, ScreenCanvas};
use crate::pure::player_api::{EffectInstance, FoodStatus};
use crate::pure::world_api_v1::{self, BlockState, WorldOps};
use crate::pure::book_api_v1::{self, BookOps, BookView};
use crate::pure::projectile_api_v1;
use crate::pure::{projectile_events_v1, projectile_events_v1::ProjectileImpact};
use crate::pure::block_api_v1;
use crate::pure::command_api_v2;
use crate::pure::config_api::{self, ConfigKind, ModConfig};
use crate::pure::settings_api::{self};
use crate::pure::{events_interaction_v0, hanging_api_v1, hanging_api_v1::HangingRegistry, hud_api_v1, item_api_v1, lifecycle_events_v1, living_entity_drops, loot_api_v2, mob_split_api, networking_api_v1, resource_loader_v0};

fn resolve_dynamic_screen_slots(
    block: &str,
    data: &[i32],
    stacks: &[Option<ItemStack>],
) -> Option<Vec<Option<[f32; 2]>>> {
    let items = stacks
        .iter()
        .map(|stack| match stack {
            Some(stack) => slot_of(stack).map(Some),
            None => Some(None),
        })
        .collect::<Option<Vec<_>>>()?;
    // The refresh runs for every open mod menu (the resolver is set unconditionally), so this
    // is also where the client's view of the menu's state is kept for the draw and scroll
    // callbacks: the items a side panel reads, the data a scroll reads.
    screen_handler_api_v1::note_menu_state(block, data, &items);
    screen_handler_api_v1::dynamic_slots(block, data, &items)
}

/// What a mod's `hooks()` returns: the launcher's entry point type. A mod that registers everything through PlutoLib's events returns
/// [`no_hooks`], so its source never names a Horizon type.
pub type ModHooks = Box<dyn mod_api::Hooks>;

#[derive(Default)]
struct NoHooks;
#[mod_api::sunrise_mod]
impl mod_api::Hooks for NoHooks {}

/// Hooks that do nothing, for a mod whose behaviour is all registered through PlutoLib events.
pub fn no_hooks() -> ModHooks {
    Box::new(NoHooks)
}

/// PlutoLib's player operations over Horizon's `Host`, open only while a callback that carries a player runs.
/// A pointer to the host that is turned into a reference only for the length of one call, so the player scope and the world scope can both
/// hold it without two live `&mut`.
fn component_tag<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

/// The stack's item id as text; an item the registry cannot name reads as air.
fn stack_item_name(stack: &ItemStack) -> String {
    mod_api::__private::item_key_id(stack.item()).unwrap_or("minecraft:air").to_owned()
}

pub(crate) fn read_stack(stack: &ItemStack) -> player_api::StackData {
    let custom_data = match component_tag(stack, "minecraft:custom_data") {
        Some(Tag::Compound(compound)) => compound_from_tag(compound),
        _ => NbtCompound::new(),
    };
    let max_damage = match component_tag(stack, "minecraft:max_damage") {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    };
    player_api::StackData { item: stack_item_name(stack), count: stack.count(), damage: stack.damage(), max_damage, custom_data, custom_model_data: read_custom_model_data(stack), enchantments: read_enchantments(stack).unwrap_or_default() }
}

/// The stack's own `minecraft:custom_model_data` component as PlutoLib's `CustomModelData`, None when it has none.
fn read_custom_model_data(stack: &ItemStack) -> Option<player_api::CustomModelData> {
    match component_tag(stack, "minecraft:custom_model_data") {
        Some(Tag::Compound(compound)) => Some(player_api::CustomModelData::from_nbt(&compound_from_tag(compound))),
        _ => None,
    }
}

/// The stack's own `minecraft:profile` component (a player head's owner), None when it has none.
fn read_profile(stack: &ItemStack) -> Option<NbtCompound> {
    match component_tag(stack, "minecraft:profile") {
        Some(Tag::Compound(compound)) => Some(compound_from_tag(compound)),
        _ => None,
    }
}

/// The component value for `data`: None (remove the component) when there is none or it is empty.
fn custom_model_data_tag(data: &Option<player_api::CustomModelData>) -> Option<Tag> {
    data.as_ref().filter(|data| !data.is_empty()).map(|data| Tag::Compound(compound_to_tag(&data.to_nbt())))
}


/// A pointer to the server host that is turned into a reference only for the length of one
/// call, so the player scope and the world scope can both hold it without two live `&mut`.
#[derive(Clone, Copy)]
pub(crate) struct ServerHandle(*mut dyn mod_api::ServerHost);

impl ServerHandle {
    pub(crate) fn new(host: &mut dyn mod_api::ServerHost) -> Self {
        Self(unsafe { core::mem::transmute::<&mut dyn mod_api::ServerHost, *mut dyn mod_api::ServerHost>(host) })
    }

    pub(crate) fn get(&mut self) -> &mut dyn mod_api::ServerHost {
        unsafe { &mut *self.0 }
    }
}

/// The client host, held the same way for the client-side scopes.
#[derive(Clone, Copy)]
pub(crate) struct ClientHandle(*mut dyn mod_api::ClientHost);

impl ClientHandle {
    pub(crate) fn new(host: &mut dyn mod_api::ClientHost) -> Self {
        Self(unsafe { core::mem::transmute::<&mut dyn mod_api::ClientHost, *mut dyn mod_api::ClientHost>(host) })
    }

    pub(crate) fn get(&mut self) -> &mut dyn mod_api::ClientHost {
        unsafe { &mut *self.0 }
    }
}

/// Runs `f` with the player scope, the world scope and the book scope all open over the host.
pub(crate) fn scoped<R>(host: &mut dyn mod_api::ServerHost, f: impl FnOnce() -> R) -> R {
    let mut handle = ServerHandle::new(host);
    player_api::with_ops(&mut HostOps(handle), || {
        world_api_v1::with_world(&mut HostWorld(handle), || book_api_v1::with_books(&mut HostBookOps(handle), f))
    })
}

/// Runs `f` with the player scope open over the client host. The client scope's one
/// live verb is the payload send to the server (see ClientOps); it is what lets a
/// client receiver answer the payload it just got.
pub(crate) fn client_scoped<R>(host: &mut dyn mod_api::ClientHost, f: impl FnOnce() -> R) -> R {
    let mut handle = ClientHandle::new(host);
    player_api::with_ops(&mut ClientOps(handle), f)
}

/// Runs `f` with the reach a block entity callback is promised: everything
/// [`scoped`] opens, plus the ticking dimension and the neighbour scope —
/// the reach the woven use and place passes opened around the pure
/// dispatch (a faucet's use hook finds the tank behind it through the
/// neighbour scope, or it finds nothing). Used by the block entity Part's
/// use and place dispatches in `parts`, which arrive as Part calls rather
/// than as the hook entries `scoped` serves.
pub(crate) fn scoped_be<R>(host: &mut dyn mod_api::ServerHost, f: impl FnOnce() -> R) -> R {
    let dimension = host.dimension().to_owned();
    let ticking = dimension.clone();
    let handle = ServerHandle::new(host);
    world_api_v1::with_ticking_dimension(&ticking, || {
        player_api::with_ops(&mut HostOps(handle), || {
            world_api_v1::with_world(&mut HostWorld(handle), || {
                neighbour_api_v1::with_neighbours(&mut HostNeighbours { host: handle, dimension }, || {
                    book_api_v1::with_books(&mut HostBookOps(handle), f)
                })
            })
        })
    })
}

fn intern_sound(id:&str)->&'static str {
    static INTERN:std::sync::Mutex<Vec<&'static str>>=std::sync::Mutex::new(Vec::new());
    let mut table=INTERN.lock().unwrap();
    if let Some(found)=table.iter().find(|known|**known==id) { return found; }
    let leaked:&'static str=Box::leak(id.to_string().into_boxed_str());
    table.push(leaked);
    leaked
}

pub(crate) fn native_slot(slot: Option<ItemSlot>) -> Option<ItemStack> {
    slot.filter(|slot| slot.count > 0).and_then(|slot| {
        let key = mod_api::__private::item_key(&slot.item.to_string())?;
        let mut stack = ItemStack::new(key, slot.count)?;
        write_slot(&mut stack, &slot);
        Some(stack)
    })
}

struct HostOps(ServerHandle);

struct HostWorld(ServerHandle);


impl HostOps {
    fn host(&mut self) -> &mut dyn mod_api::ServerHost {
        self.0.get()
    }
}

/// The player scope on the client: its one live verb is the payload send to the
/// connected server, through the client host's payload area. The server-player
/// verbs have no client meaning — a client holds no server player to tell, give
/// to or read — so they answer the same inert values HostOps answers for a
/// player who is not online.
struct ClientOps(ClientHandle);

impl ClientOps {
    fn host(&mut self) -> &mut dyn mod_api::ClientHost {
        self.0.get()
    }
}

impl PlayerOps for ClientOps {
    fn net_send_to_server(&mut self, channel: &str, data: &[u8]) -> Result<(), String> {
        let host = self.host();
        host.send_payload_to_server(&PayloadId(channel.to_owned()), PayloadBytes(data.to_vec()))
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn tell(&mut self, _player: u128, _line: &str) -> bool {
        false
    }

    fn give(&mut self, _player: u128, _item: &str, count: u32) -> u32 {
        count
    }

    fn attachment_get(&mut self, _player: u128, _id: &str) -> Option<String> {
        None
    }

    fn attachment_set(&mut self, _player: u128, _id: &str, _json: &str) -> bool {
        false
    }

    fn count_item(&mut self, _player: u128, _item: &str) -> u32 {
        0
    }

    fn take_item(&mut self, _player: u128, _item: &str, _count: u32) -> u32 {
        0
    }

    fn empty_slots(&mut self, _player: u128) -> u32 {
        0
    }

    fn language(&mut self, _player: u128) -> Option<String> {
        None
    }

    fn add_effect(&mut self, _player: u128, _effect: &EffectInstance) -> bool {
        false
    }

    fn remove_effect(&mut self, _player: u128, _id: &str) -> bool {
        false
    }

    fn effects(&mut self, _player: u128) -> Option<Vec<EffectInstance>> {
        None
    }

    fn food(&mut self, _player: u128) -> Option<FoodStatus> {
        None
    }
}

/// The JSON attachment map a holder carries under one of the multiplexed keys: consumer
/// attachment id to its JSON text, as one JSON object.
fn attachment_map(host: &mut dyn mod_api::ServerHost, holder: Holder, sync: bool) -> Option<serde_json::Map<String, serde_json::Value>> {
    let key = json_key(sync)?;
    let text = key.get_existing(host, holder, |value| value.cloned()).ok()??;
    if text.is_empty() {
        return Some(serde_json::Map::new());
    }
    match serde_json::from_str(&text) {
        Ok(serde_json::Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// The sync policy each attachment id was first accessed under. The pure
/// contract gives one id one policy — using both synced and unsynced
/// handles refuses access — but the bridge keeps the two stores apart,
/// so without this record the same id could live in both stores under
/// different policies and neither access would ever refuse.
static ATTACHMENT_POLICIES: std::sync::Mutex<Option<std::collections::BTreeMap<String, bool>>> = std::sync::Mutex::new(None);

fn attachment_policy_allows(id: &str, sync: bool) -> bool {
    let Ok(mut guard) = ATTACHMENT_POLICIES.lock() else { return false };
    let policies = guard.get_or_insert_with(Default::default);
    match policies.get(id) {
        Some(&declared) => declared == sync,
        None => {
            policies.insert(id.to_owned(), sync);
            true
        }
    }
}

fn attachment_read(host: &mut dyn mod_api::ServerHost, holder: Holder, id: &str, sync: bool) -> Option<String> {
    if !attachment_policy_allows(id, sync) {
        return None;
    }
    let map = attachment_map(host, holder, sync)?;
    match map.get(id) {
        Some(serde_json::Value::String(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn attachment_write(host: &mut dyn mod_api::ServerHost, holder: Holder, id: &str, json: &str, sync: bool) -> bool {
    if !attachment_policy_allows(id, sync) {
        return false;
    }
    let Some(key) = json_key(sync) else { return false };
    let Some(mut map) = attachment_map(host, holder, sync) else { return false };
    map.insert(id.to_owned(), serde_json::Value::String(json.to_owned()));
    let text = serde_json::Value::Object(map).to_string();
    key.set(host, holder, text).is_ok()
}

/// The carried numbering's equipment slots as mod_api equipment slots:
/// feet 100, legs 101, chest 102, head 103, offhand -106 (see
/// [`player_api::PlayerOps::set_stack`]). Any other number is not equipment.
fn carried_equipment(slot: i32) -> Option<mod_api::EquipmentSlot> {
    match slot {
        100 => Some(mod_api::EquipmentSlot::Feet),
        101 => Some(mod_api::EquipmentSlot::Legs),
        102 => Some(mod_api::EquipmentSlot::Chest),
        103 => Some(mod_api::EquipmentSlot::Head),
        -106 => Some(mod_api::EquipmentSlot::OffHand),
        _ => None,
    }
}

impl PlayerOps for HostOps {
    fn net_send_to_player(&mut self, player: u128, channel: &str, data: &[u8]) -> Result<(), String> {
        let host = self.host();
        let target = host.player(player).ok_or_else(|| "no such player".to_owned())?;
        target.send_payload(host, &PayloadId(channel.to_owned()), PayloadBytes(data.to_vec()))
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn tell(&mut self, player: u128, line: &str) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        target.tell(host, Text::literal(line.to_owned())).unwrap_or(false)
    }

    fn give(&mut self, player: u128, item: &str, count: u32) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return count };
        let Some(key) = mod_api::__private::item_key(item) else { return count };
        let Some(stack) = ItemStack::new(key, count) else { return count };
        match target.give_stack(host, stack) {
            Ok(Some(rest)) => rest.count(),
            Ok(None) => 0,
            Err(_) => count,
        }
    }

    fn give_stack(&mut self, player: u128, stack: player_api::StackData) -> Option<player_api::StackData> {
        let host = self.host();
        let target = host.player(player)?;
        let key = mod_api::__private::item_key(&stack.item)?;
        let mut native = ItemStack::new(key, stack.count.max(1))?;
        let mut slot = ItemSlot::new(Identifier::parse(&stack.item).ok()?, stack.count);
        slot.damage = stack.damage;
        slot.max_damage = stack.max_damage;
        slot.custom_data = stack.custom_data.clone();
        slot.custom_model_data = stack.custom_model_data.clone();
        slot.enchantments = Some(stack.enchantments.clone());
        write_slot(&mut native, &slot);
        match target.give_stack(host, native) {
            Ok(Some(rest)) => Some(read_stack(&rest)),
            Ok(None) => None,
            Err(_) => Some(stack),
        }
    }

    fn stack(&mut self, player: u128, slot: i32) -> Option<player_api::StackData> {
        if !(0..36).contains(&slot) {
            return None;
        }
        let host = self.host();
        let target = host.player(player)?;
        target
            .with_inventory(host, |view| {
                view.get(slot as u32).and_then(|held| held.project()).filter(|stack| stack.count() > 0).map(|stack| read_stack(&stack))
            })
            .flatten()
    }

    fn update_stack(&mut self, player: u128, slot: i32, expected_item: &str, new: &player_api::StackData) -> bool {
        // The write replaces the stack wholesale once the item check passes:
        // a StackData carries count, damage and custom data together, and the
        // native conversion writes exactly those, as give_stack's does. A new
        // count of 0 clears the slot.
        let native = match new.count {
            0 => None,
            _ => match native_stack(new) {
                Some(native) => Some(native),
                None => return false,
            },
        };
        if (0..36).contains(&slot) {
            let host = self.host();
            let Some(target) = host.player(player) else { return false };
            let current = target.with_inventory(host, |view| view.get(slot as u32).and_then(|held| held.project())).flatten();
            let Some(current) = current else { return false };
            if current.count() == 0 || stack_item_name(&current) != expected_item {
                return false;
            }
            return target.set_inventory_slot(host, slot as u32, native).is_ok();
        }
        let Some(equipment) = carried_equipment(slot) else { return false };
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        let current = living.with_equipment(host, equipment, |view| view.project()).flatten();
        let Some(current) = current else { return false };
        if current.count() == 0 || stack_item_name(&current) != expected_item {
            return false;
        }
        matches!(living.set_equipment(host, equipment, native), Ok(true))
    }

    fn set_stack(&mut self, player: u128, slot: i32, stack: Option<&player_api::StackData>) -> bool {
        // A count of 0 clears, as the carried read's empty slot does.
        let native = match stack {
            Some(data) if data.count > 0 => match native_stack(data) {
                Some(native) => Some(native),
                None => return false,
            },
            _ => None,
        };
        if (0..36).contains(&slot) {
            let host = self.host();
            let Some(target) = host.player(player) else { return false };
            // The main slots go through the host's inventory write. That write
            // carries no expected stack at this pin, so the checked write the
            // contract names collapses to the write itself: it refuses, and
            // writes nothing, when the player's state is unavailable (inside
            // the player's own turn, or a stale handle), which is the refusal
            // the canonical checked write made.
            return target.set_inventory_slot(host, slot as u32, native).is_ok();
        }
        // The equipment slots: the equipment write (LivingEntity.setItemSlot)
        // creates a stack in an empty slot and clears with None.
        let Some(equipment) = carried_equipment(slot) else { return false };
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        matches!(living.set_equipment(host, equipment, native), Ok(true))
    }

    fn stack_named(&mut self, player: u128, slot: i32) -> Option<player_api::StackData> {
        if (0..36).contains(&slot) {
            return self.stack(player, slot);
        }
        let equipment = carried_equipment(slot)?;
        let host = self.host();
        let target = host.player(player)?;
        let living = host.living(target.entity())?;
        living.with_equipment(host, equipment, |view| view.project()).flatten().filter(|stack| stack.count() > 0).map(|stack| read_stack(&stack))
    }

    fn open_item_menu(&mut self, player: u128, menu: &str, title: &str, items: Vec<Option<crate::pure::block_entity_api_v1::ItemSlot>>, extra: Vec<u8>) -> Option<i32> {
        let host = self.host();
        let target = host.player(player)?;
        let key = {
            let host_ref: &dyn mod_api::Host = host;
            mod_api::__private::menu_keys().into_iter()
                .find(|key| key.id(host_ref).is_some_and(|name| name.as_str() == menu))?
        };
        let mut open = mod_api::ModMenuOpen::new(key, Text::literal(title.to_owned()));
        open.extra = extra;
        // The open call itself carries no contents; the seed moves into the
        // live menu from the player_container_open hook (parts::player_container_open).
        crate::parts::note_item_menu_seed(player, items);
        let reference = target.open_mod_menu(host, open).ok()??;
        reference.container_id(host)
    }

    fn attachment_get(&mut self, player: u128, id: &str) -> Option<String> {
        self.attachment_get_with_policy(player, id, false)
    }

    fn attachment_set(&mut self, player: u128, id: &str, json: &str) -> bool {
        self.attachment_set_with_policy(player, id, json, false)
    }

    fn attachment_get_with_policy(&mut self, player: u128, id: &str, sync: bool) -> Option<String> {
        attachment_read(self.host(), Holder::Player(player), id, sync)
    }

    fn attachment_set_with_policy(&mut self, player: u128, id: &str, json: &str, sync: bool) -> bool {
        attachment_write(self.host(), Holder::Player(player), id, json, sync)
    }

    fn entity_attachment_get(&mut self, entity: u32, _dimension: &str, id: &str, sync: bool) -> Option<String> {
        // The attachment store the host lends is already the level in context, so the old
        // dimension check has nothing left to compare against.
        attachment_read(self.host(), Holder::Entity(entity), id, sync)
    }


    fn entity_attachment_set(&mut self, entity: u32, _dimension: &str, id: &str, json: &str, sync: bool) -> bool {
        attachment_write(self.host(), Holder::Entity(entity), id, json, sync)
    }

    fn count_item(&mut self, player: u128, item: &str) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return 0 };
        target.with_inventory(host, |view| {
            view.iter().filter(|(_, stack)| mod_api::__private::item_key_id(stack.item()) == Some(item)).map(|(_, stack)| stack.count()).sum()
        }).unwrap_or(0)
    }

    fn take_item(&mut self, player: u128, item: &str, count: u32) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return 0 };
        let occupied: Vec<(u32, ItemStack)> = target.with_inventory(host, |view| {
            view.iter().filter(|(_, stack)| mod_api::__private::item_key_id(stack.item()) == Some(item)).filter_map(|(slot, stack)| stack.project().map(|owned| (slot, owned))).collect()
        }).unwrap_or_default();
        let mut left = count;
        for (slot, stack) in occupied {
            if left == 0 {
                break;
            }
            let taken = left.min(stack.count());
            left -= taken;
            let rest = stack.count() - taken;
            let replacement = if rest == 0 {
                None
            } else {
                let mut shrunk = stack.clone();
                let _ = shrunk.set_count(rest);
                Some(shrunk)
            };
            if target.set_inventory_slot(host, slot, replacement).is_err() {
                left += taken;
                break;
            }
        }
        count - left
    }

    fn count_in_tag(&mut self, player: u128, tag: &str) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return 0 };
        let Some(tag_id) = mod_api::Identifier::parse_namespaced(tag) else { return 0 };
        let Some(tag) = mod_api::__private::tag_key(&tag_id) else { return 0 };
        let tag = tag.typed::<mod_api::ItemKey>();
        let tags = host.tags();
        // The main inventory only, as the contract names it: the view also
        // lends the worn slots past 35, which take_while cuts off.
        target.with_inventory(host, |view| {
            view.iter().take_while(|(slot, _)| *slot < 36).filter(|(_, stack)| tags.is_in_tag(stack.item(), tag).unwrap_or(false)).map(|(_, stack)| stack.count()).sum()
        }).unwrap_or(0)
    }

    fn take_in_tag(&mut self, player: u128, tag: &str, count: u32) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return 0 };
        let Some(tag_id) = mod_api::Identifier::parse_namespaced(tag) else { return 0 };
        let Some(tag) = mod_api::__private::tag_key(&tag_id) else { return 0 };
        let tag = tag.typed::<mod_api::ItemKey>();
        let tags = host.tags();
        let occupied: Vec<(u32, ItemStack)> = target.with_inventory(host, |view| {
            view.iter().take_while(|(slot, _)| *slot < 36).filter(|(_, stack)| tags.is_in_tag(stack.item(), tag).unwrap_or(false)).filter_map(|(slot, stack)| stack.project().map(|owned| (slot, owned))).collect()
        }).unwrap_or_default();
        let mut left = count;
        for (slot, stack) in occupied {
            if left == 0 {
                break;
            }
            let taken = left.min(stack.count());
            left -= taken;
            let rest = stack.count() - taken;
            let replacement = if rest == 0 {
                None
            } else {
                let mut shrunk = stack.clone();
                let _ = shrunk.set_count(rest);
                Some(shrunk)
            };
            if target.set_inventory_slot(host, slot, replacement).is_err() {
                left += taken;
                break;
            }
        }
        count - left
    }

    fn empty_slots(&mut self, player: u128) -> u32 {
        let host = self.host();
        let Some(target) = host.player(player) else { return 0 };
        target.with_inventory(host, |view| (0..43).filter(|slot| view.get(*slot).is_none()).count() as u32).unwrap_or(0)
    }

    fn language(&mut self, _player: u128) -> Option<String> {
        // No server-side locale read exists in mod_api; the client language lives on the
        // client host. See the L2 disposition table.
        None
    }

    fn add_effect(&mut self, player: u128, effect: &EffectInstance) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        let Some(key) = mod_api::__private::effect_key(&effect.id) else { return false };
        let active = mod_api::ActiveEffect::new(key, effect.duration, i32::from(effect.amplifier), effect.ambient, effect.particles, effect.show_icon);
        living.add_effect(host, &active)
    }

    fn remove_effect(&mut self, player: u128, id: &str) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        let Some(key) = mod_api::__private::effect_key(id) else { return false };
        living.remove_effect(host, key)
    }

    fn effects(&mut self, player: u128) -> Option<Vec<EffectInstance>> {
        let host = self.host();
        let target = host.player(player)?;
        let living = host.living(target.entity())?;
        let mut found = Vec::new();
        let _ = living.visit_effects(host, &mut |effect| {
            found.push(effect);
            core::ops::ControlFlow::Continue(())
        });
        Some(found.into_iter().map(|effect| EffectInstance {
            id: mod_api::__private::effect_key_id(effect.id).unwrap_or_default().to_owned(),
            amplifier: u8::try_from(effect.amplifier).unwrap_or(u8::MAX),
            duration: effect.duration,
            ambient: effect.ambient,
            particles: effect.visible,
            show_icon: effect.show_icon,
        }).collect())
    }

    fn food(&mut self, player: u128) -> Option<FoodStatus> {
        let host = self.host();
        let target = host.player(player)?;
        target.food(host).map(|food| FoodStatus { level: food.level, saturation: food.saturation, exhaustion: food.exhaustion })
    }

    fn add_food(&mut self, player: u128, nutrition: i32, saturation: f32) -> bool {
        let Some(before) = self.food(player) else { return false };
        let Some(after) = player_api::fed_food(before, nutrition, saturation) else { return false };
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        target.set_food_level(host, after.level)
            && target.set_saturation(host, after.saturation)
            && target.set_exhaustion(host, after.exhaustion)
    }

    fn selected_slot(&mut self, player: u128) -> Option<i32> {
        let host = self.host();
        let target = host.player(player)?;
        target.selected_slot(host).map(|slot| slot as i32)
    }

    fn is_item_on_cooldown(&mut self, player: u128, item: &str) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(key) = mod_api::__private::item_key(item) else { return false };
        let Some(stack) = ItemStack::new(key, 1) else { return false };
        // The group an item cools down in comes from a fresh stack, as the
        // game's own cooldown module resolves it (the item's use_cooldown
        // component, else the item's default group).
        let group = host.item_cooldown_group(&stack);
        target.has_item_cooldown(host, &group).unwrap_or(false)
    }

    fn start_item_cooldown(&mut self, player: u128, item: &str, ticks: i32) {
        let host = self.host();
        let Some(target) = host.player(player) else { return };
        let Some(key) = mod_api::__private::item_key(item) else { return };
        let Some(stack) = ItemStack::new(key, 1) else { return };
        let group = host.item_cooldown_group(&stack);
        let _ = target.set_item_cooldown(host, &group, ticks);
    }

    fn release_use(&mut self, player: u128) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        living.release_using_item(host)
    }

    fn stop_use(&mut self, _player: u128) -> bool {
        // No mod_api surface ends a use without running its release: LivingRef
        // offers release_using_item (release_use above) but no stop_using_item,
        // at the pin or on upstream main. The game-side use-stop queue
        // (pluto_use_stop_access) exists and its flush applies a queued stop,
        // but the flush and the creature-tick injection that calls it are
        // quarantined out of the shipped manifest (sunrise-quarantine.toml),
        // so nothing would apply a request queued from here — answering true
        // would promise an end no seam lands. The bridge stays at the
        // default until the flush is woven. See the A3 record in STATUS.md
        // of the sunrise-connect-playerops lane and the wave-2 tranche-2
        // record.
        false
    }

    fn swing_hand(&mut self, player: u128, hand: events_interaction_v0::Hand) -> bool {
        let host = self.host();
        let Some(target) = host.player(player) else { return false };
        let Some(living) = host.living(target.entity()) else { return false };
        let hand = match hand {
            events_interaction_v0::Hand::Main => mod_api::Hand::Main,
            events_interaction_v0::Hand::Off => mod_api::Hand::Off,
        };
        // send_to_self: the arm moves on the player's own screen too, as the
        // contract's swing does; the backend answers whether a swing started.
        living.swing(host, hand, true)
    }

    fn broadcast_item_break(&mut self, player: u128, slot: entity_events_v1::StackSlot, stack: &player_api::StackData) -> bool {
        // No mod_api surface runs ServerPlayer.onEquippedItemBroken for a
        // stack the caller already broke: the game's player_equipment_broke is
        // reached only from its own wear paths, at the pin or on upstream
        // main. So the broadcast is queued in the shared crate
        // (pluto_api::player_requests), in plain data, and the game's
        // player-animate flush — woven and called from the break-completion
        // return and the player tick — plays it for the acting player
        // through that same handling, with the stack rebuilt from its key
        // (the handling reads only the stack's item: the statistic, the
        // break sound, the crumbs). See the A3 record in STATUS.md of the
        // sunrise-connect-playerops lane.
        let host = self.host();
        if host.player(player).is_none() {
            return false;
        }
        let slot = match slot {
            entity_events_v1::StackSlot::MainHand => pluto_api::player_requests::BreakSlot::MainHand,
            entity_events_v1::StackSlot::OffHand => pluto_api::player_requests::BreakSlot::OffHand,
            entity_events_v1::StackSlot::Head => pluto_api::player_requests::BreakSlot::Head,
            entity_events_v1::StackSlot::Chest => pluto_api::player_requests::BreakSlot::Chest,
            entity_events_v1::StackSlot::Legs => pluto_api::player_requests::BreakSlot::Legs,
            entity_events_v1::StackSlot::Feet => pluto_api::player_requests::BreakSlot::Feet,
        };
        pluto_api::player_requests::queue_item_break(player, slot, &stack.item, stack.count)
    }

    fn attribute_value(&mut self, player: u128, attribute: &str) -> Option<f64> {
        let host = self.host();
        let target = host.player(player)?;
        let living = host.living(target.entity())?;
        living.attribute_value(host, attribute)
    }
}

impl WorldOps for HostWorld {
    fn block_state(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos) -> Option<String> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        let state = level.block_state(host, pos)?;
        host.block_state_string(state)
    }

    fn set_block_state(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos, state: &str) -> bool {
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        let Some(state) = host.block_state_id(state) else { return false };
        level.set_block(host, pos, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS).unwrap_or(false)
    }

    fn play_sound(&mut self, dimension: &str, sound: &str, at: [f64; 3], volume: f32, pitch: f32) -> bool {
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch, None)
    }

    fn build_height(&mut self, dimension: &str) -> Option<[i32; 2]> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        level.height(host).map(|(min, max)| [min, max])
    }

    fn block_in_tag(&mut self, block: &str, tag: &str) -> bool {
        let host = self.0.get();
        let Some(block) = mod_api::__private::block_key(block) else { return false };
        let Some(tag_id) = mod_api::Identifier::parse_namespaced(tag) else { return false };
        let Some(tag) = mod_api::__private::tag_key(&tag_id) else { return false };
        host.tags().block_in_tag(block, tag.typed::<mod_api::BlockKey>()).unwrap_or(false)
    }

    fn light(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos) -> Option<(u8, u8)> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        let block = level.brightness(host, mod_api::LightLayer::Block, pos)?;
        let sky = level.brightness(host, mod_api::LightLayer::Sky, pos)?;
        Some((block.clamp(0, 15) as u8, sky.clamp(0, 15) as u8))
    }

    fn random_float(&mut self, dimension: &str) -> Option<f32> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        level.with_random(host, |random| random.next_float())
    }

    fn break_block(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos, drop: bool) -> bool {
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        // The game's own destroy path (`Level.destroyBlock`), drops rolled without a
        // tool; `collect` false spawns the drops in the level, as the contract's drops
        // are the level's own. Ok(None) is the host's "nothing broke".
        matches!(level.destroy_block(host, pos, drop, None, None, false), Ok(Some(_)))
    }

    fn set_block_state_queued(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos, state: &str) -> bool {
        // This bridge queues no block actions — a break lands at once through
        // destroy_block above — so a queued write is an immediate write here, and
        // still lands after any break asked for earlier in the same callback, which
        // is the ordering this method exists to guarantee.
        self.set_block_state(dimension, pos, state)
    }

    fn block_entity_data(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos) -> Option<NbtCompound> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        let entity = host.block_entity(level, pos)?;
        entity.data(host).map(|compound| compound_from_tag(&compound))
    }

    fn merge_block_entity_data(&mut self, dimension: &str, pos: block_entity_api_v1::BlockPos, data: &NbtCompound) -> bool {
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        let Some(entity) = host.block_entity(level, pos) else { return false };
        entity.merge_data(host, compound_to_tag(data)).unwrap_or(false)
    }

    fn summon_entity(&mut self, dimension: &str, kind: &str, pos: [f64; 3], nbt: &NbtCompound) -> Option<u32> {
        let host = self.0.get();
        let level = host.level(dimension)?;
        let entity = level.summon(host, kind, pos, compound_to_tag(nbt)).ok()??;
        Some(entity.id())
    }

    fn explode(&mut self, dimension: &str, center: [f64; 3], radius: f32, fire: bool, interaction: world_api_v1::ExplosionInteraction) -> bool {
        // A centre or radius the game would refuse is refused here instead of sent
        // (the canonical adapter's bounds, kept identical).
        if !center.iter().all(|value| value.is_finite() && value.abs() <= 30_000_000.0) || !radius.is_finite() || radius <= 0.0 || radius > 32.0 {
            return false;
        }
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        let interaction = match interaction {
            world_api_v1::ExplosionInteraction::Keep => mod_api::ExplosionInteraction::None,
            world_api_v1::ExplosionInteraction::Block => mod_api::ExplosionInteraction::Block,
            world_api_v1::ExplosionInteraction::Tnt => mod_api::ExplosionInteraction::Tnt,
        };
        level.explode(host, None, center, radius, fire, interaction, mod_api::ExplosionSettings::default()).is_ok()
    }

    fn send_particles(&mut self, dimension: &str, particle: &str, data: &crate::pure::particle_api_v1::ParticleData, at: [f64; 3], spread: [f64; 3], speed: f64, count: i32) -> bool {
        let host = self.0.get();
        let Some(level) = host.level(dimension) else { return false };
        let Some(id) = mod_api::Identifier::parse_namespaced(particle) else { return false };
        let Some(key) = mod_api::__private::particle_key(&id) else { return false };
        // The spawn's own data has no channel in the host call (its `state` argument is
        // a block state's sprite, which neither Plain nor a fluid stack is), so a fluid
        // spawn is sent by name like any other, as the canonical adapter sends it.
        let _ = data;
        let options = mod_api::ParticleOptions::simple(key);
        level.send_particles(host, &options, None, at, spread, speed, count)
    }

    // Deliberately left at the trait defaults — no mod_api surface serves them at
    // pin ba1f24e4ad41 (see the REDUCED-LEDGER addendum for A9):
    // - schedule_block_tick: scheduling exists only on the LevelWriteHost handed to
    //   Part dispatches; LevelRef::block_tick runs a block's tick now, with no delay.
    // - use_block: no use re-dispatch (useItemOn/useWithoutItem) on LevelRef/ServerHost.
    // - brush_block / brush_fallback_sound: no brush surface in mod_api at all; the
    //   game-side brush queue is not callable from this crate and its flush is
    //   quarantined in the reduced build.
}

const PLUTO_MOD_ID: &str = "pluto_lib";

/// The book the reader is reading now, kept on the host side because the screen hooks that draw it and
/// turn its pages do not run inside a callback scope. Cleared when the book screen closes.
static BOOK_VIEW: std::sync::Mutex<Option<BookView>> = std::sync::Mutex::new(None);

/// PlutoLib's book reach over Horizon's mod screen: opening asks the game to open PlutoLib's own screen
/// over the world, and the screen hooks below draw the current page into it. Opening is a client act —
/// off the client thread the host answers false and nothing opens.
struct HostBookOps(ServerHandle);

impl BookOps for HostBookOps {
    // Sunrise has no host-opened mod screen: a book screen is a client ScreenPart the mod
    // registers itself (L6). Until that part exists the book reach answers unavailable, and
    // the pure book registry keeps the data. See the L2 disposition table.
    fn open_book(&mut self, _book: &Identifier) -> bool {
        false
    }

    fn close_book(&mut self) -> bool {
        false
    }

    fn open_book_id(&mut self) -> Option<Identifier> {
        None
    }
}

/// Whether the screen showing is PlutoLib's own mod screen.
fn open_book_view() -> Option<(book_api_v1::Book, BookView)> {
    let view = BOOK_VIEW.lock().ok()?.clone()?;
    let book = book_api_v1::BookRegistry::get(&view.book)?;
    Some((book, view))
}

fn set_book_view(view: BookView) {
    if let Ok(mut held) = BOOK_VIEW.lock() {
        *held = Some(view);
    }
}

/// The host's face for a PlutoLib one (the same six, in the same order).
fn host_face(face: block_api_v1::Direction) -> mod_api::Direction {
    mod_api::Direction::ALL[face as usize]
}

/// A PlutoLib face for the host's one (the same six, in the same order).
pub(crate) fn pure_face(face: mod_api::Direction) -> block_api_v1::Direction {
    block_api_v1::Direction::ALL[face as usize]
}

fn fluid_stack_of(fluid: &str, amount: i32) -> Option<FluidStack> {
    let fluid = Identifier::parse(fluid).ok()?;
    u32::try_from(amount).ok().filter(|&amount| amount > 0).map(|amount| FluidStack { fluid, amount, tag: None })
}

/// How much of `offered` the block entity at `pos` takes by its own fluid rule (`BlockEntityType::fluid_filler`); `None` when its block
/// has none. With `execute` the filler's changes are kept (and sent to the clients), otherwise they are thrown away.
struct HostBlockEntities {
    host: ServerHandle,
    dimension: String,
}

impl HostBlockEntities {
    /// The level this store reads, as the host names it.
    fn level(&mut self) -> Option<mod_api::LevelRef> {
        self.host.get().level(&self.dimension)
    }

    /// The block id at `pos`, through the level's block-state read (the same read
    /// [`WorldOps::block_state`] makes), parsed by the pure state parser.
    fn block_id(&mut self, pos: [i32; 3]) -> Option<String> {
        let host = self.host.get();
        let level = host.level(&self.dimension)?;
        let state = level.block_state(host, pos)?;
        let text = host.block_state_string(state)?;
        BlockState::parse(&text).ok().map(|state| state.block.to_string())
    }

    /// The block entity at `pos`, vanilla or mod, as a host handle.
    fn entity(&mut self, pos: [i32; 3]) -> Option<mod_api::BlockEntityRef> {
        let level = self.level()?;
        self.host.get().block_entity(level, pos)
    }
}

impl BlockEntityStore for HostBlockEntities {
    fn block_at(&mut self, pos: [i32; 3]) -> Option<String> {
        self.block_id(pos)
    }

    fn read(&mut self, pos: [i32; 3]) -> Option<(NbtCompound, Vec<Option<ItemSlot>>)> {
        let block = self.block_at(pos)?;
        let count = block_entity_api_v1::item_slots(&block).unwrap_or(0);
        let entity = self.entity(pos)?;
        let host = self.host.get();
        let data = compound_from_tag(&entity.data(host)?);
        let items = (0..count)
            .map(|slot| entity.item_slot(host, slot).ok().flatten().and_then(|stack| slot_of(&stack)))
            .collect();
        Some((data, items))
    }

    fn write(&mut self, pos: [i32; 3], data: NbtCompound, items: Vec<Option<ItemSlot>>) {
        let Some(entity) = self.entity(pos) else { return };
        let host = self.host.get();
        // replace_data loads the payload and already marks the entity changed and
        // queues the client update; the slots go through one transaction, as
        // set_item_slot requires, and the explicit sync mirrors the canonical store.
        let _ = entity.replace_data(host, compound_to_tag(&data));
        let stacks: Vec<Option<ItemStack>> = items.iter().map(|slot| native_slot(slot.clone())).collect();
        let _ = host.transaction(|host, tx| {
            for (index, stack) in stacks.iter().enumerate() {
                let _ = entity.set_item_slot(host, tx, index as u32, stack.clone());
            }
            Ok::<(), ()>(())
        });
        let _ = entity.sync(host);
    }
}

/// A held fluid of a capability tank as a pure stack: the fluid's registry name (or its
/// retained unresolved name), the amount, and its components as the stack's tag, absent
/// when it carries none.
fn pure_fluid_stack(resource: &mod_api::FluidResource, amount: u32) -> Option<FluidStack> {
    if amount == 0 {
        return None;
    }
    let native = resource.to_stack(amount);
    let fluid = match &native.fluid {
        mod_api::FluidIdentity::Resolved(key) => mod_api::__private::fluid_id(*key)?.to_owned(),
        mod_api::FluidIdentity::Unresolved(name) => name.id().as_str().to_owned(),
        _ => return None,
    };
    let fluid = Identifier::parse(&fluid).ok()?;
    let tag = native.components.as_ref().map(|components| compound_from_tag(components.as_nbt())).filter(|tag| !tag.is_empty());
    Some(FluidStack { fluid, amount, tag })
}

/// A pure fluid stack as the host's: its fluid identity by name, and its tag as the
/// stack's component patch.
fn native_fluid_stack(stack: &FluidStack) -> Option<mod_api::FluidStack> {
    let identity = mod_api::FluidIdentity::of_name(&stack.fluid.to_string())?;
    let components = stack
        .tag
        .as_ref()
        .filter(|tag| !tag.is_empty())
        .map(|tag| Box::new(mod_api::Components::from(compound_to_tag(tag))));
    Some(mod_api::FluidStack { fluid: identity, amount: stack.amount, components })
}

/// The containers, tanks and block states beside a ticking block entity, over the host.
struct HostNeighbours {
    host: ServerHandle,
    dimension: String,
}

impl HostNeighbours {
    /// The block entity store of the level in place, for the fluid queries answered through a block's own hooks.
    fn store(&mut self) -> HostBlockEntities {
        HostBlockEntities { host: self.host, dimension: self.dimension.clone() }
    }

    /// The block id at `pos`, through the store's block-state read.
    fn block_id(&mut self, pos: [i32; 3]) -> Option<String> {
        self.store().block_id(pos)
    }

    /// Whether the block at `pos` holds its fluid storage in its saved data, read through its type's hooks: those
    /// queries are answered through [`FluidStorage`] over the store, because the host's own tank calls cannot serve
    /// them (see `block_entity_api_v1::fluid_served_from_data`).
    fn served_from_data(&mut self, pos: [i32; 3]) -> bool {
        self.block_id(pos).is_some_and(|block| block_entity_api_v1::fluid_served_from_data(&block))
    }

    /// Whether the block at `pos` holds its item storage in its saved data, answered through its type's hooks (an item
    /// forward, a sided access or a transfer rule): those queries are answered through [`ItemStorage`] over the store,
    /// because the host's own container calls open every slot every way and cannot serve them (see
    /// `block_entity_api_v1::item_served_from_data`).
    fn item_served_from_data(&mut self, pos: [i32; 3]) -> bool {
        self.block_id(pos).is_some_and(|block| block_entity_api_v1::item_served_from_data(&block))
    }

    /// The ITEMS handler the block at `pos` answers `face` with: the game's own provider
    /// serves a vanilla container (a chest enumerates exactly like a mod-declared one),
    /// and a mod's declared container answers through its own provider.
    fn items_handler(&mut self, pos: [i32; 3], face: block_api_v1::Direction) -> Option<mod_api::Capability<dyn mod_api::ResourceHandler<mod_api::ItemResource>>> {
        let host = self.host.get();
        let level = host.level(&self.dimension)?;
        level.capability(host, &mod_api::ITEMS, pos, Some(host_face(face)))
    }

    /// The FLUIDS handler the block at `pos` answers `face` with (a mod block's declared
    /// tanks, a cauldron).
    fn fluids_handler(&mut self, pos: [i32; 3], face: block_api_v1::Direction) -> Option<mod_api::Capability<dyn mod_api::ResourceHandler<mod_api::FluidResource>>> {
        let host = self.host.get();
        let level = host.level(&self.dimension)?;
        level.capability(host, &mod_api::FLUIDS, pos, Some(host_face(face)))
    }
}

impl NeighbourOps for HostNeighbours {
    fn item_slots(&mut self, pos: [i32; 3], face: block_api_v1::Direction) -> Option<Vec<NeighbourSlot>> {
        if self.item_served_from_data(pos) {
            return ItemStorage::new(&mut self.store()).slots(pos, face);
        }
        let handler = self.items_handler(pos, face)?;
        let host = self.host.get();
        let mut slots = Vec::new();
        for index in 0..handler.size(host) {
            let mut stack = None;
            if let Some(resource) = handler.resource(host, index) {
                let amount = handler.amount(host, index);
                stack = resource.to_stack(amount).and_then(|held| slot_of(&held));
            }
            slots.push(NeighbourSlot { slot: index, stack: stack.clone(), can_take: stack.is_some() });
        }
        Some(slots)
    }

    fn extract_item(&mut self, pos: [i32; 3], face: block_api_v1::Direction, slot: usize, count: u32) -> Option<ItemSlot> {
        if self.item_served_from_data(pos) {
            return ItemStorage::new(&mut self.store()).extract(pos, face, slot, count);
        }
        let host = self.host.get();
        let level = host.level(&self.dimension)?;
        let place = mod_api::ItemPlace::BlockEntity { level, pos, side: Some(host_face(face)), slot };
        let resource = place.resource(host)?;
        let outcome = host.transaction(|host, tx| place.extract(host, tx, &resource, count).map_err(|_| ()));
        let moved = outcome.ok()?;
        if moved == 0 {
            return None;
        }
        resource.to_stack(moved).and_then(|stack| slot_of(&stack))
    }

    fn insert_item(&mut self, pos: [i32; 3], face: block_api_v1::Direction, stack: ItemSlot) -> Option<ItemSlot> {
        if self.item_served_from_data(pos) {
            return ItemStorage::new(&mut self.store()).insert(pos, face, stack);
        }
        // No container answers at all: the whole stack comes back.
        if self.items_handler(pos, face).is_none() {
            return Some(stack);
        }
        let Some(native) = native_slot(Some(stack.clone())) else { return Some(stack) };
        let host = self.host.get();
        let Some(level) = host.level(&self.dimension) else { return Some(stack) };
        let resource = mod_api::ItemResource::of(&native);
        let place = mod_api::ItemPlace::BlockEntity { level, pos, side: Some(host_face(face)), slot: 0 };
        // The place's own insert spreads what does not fit in its slot to the
        // container's other slots, as the game's item places do.
        let outcome = host.transaction(|host, tx| place.insert(host, tx, &resource, stack.count).map_err(|_| ()));
        let moved = outcome.unwrap_or(0);
        if moved == 0 {
            return Some(stack);
        }
        if moved >= stack.count {
            return None;
        }
        let mut rest = stack;
        rest.count -= moved;
        Some(rest)
    }

    fn fluid_tanks(&mut self, pos: [i32; 3], face: block_api_v1::Direction) -> Option<Vec<NeighbourTank>> {
        if self.served_from_data(pos) {
            return FluidStorage::new(&mut self.store()).tanks(pos);
        }
        let handler = self.fluids_handler(pos, face)?;
        let host = self.host.get();
        let mut tanks = Vec::new();
        for index in 0..handler.size(host) {
            let amount = handler.amount(host, index);
            let fluid = handler.resource(host, index).and_then(|resource| pure_fluid_stack(&resource, amount));
            tanks.push(NeighbourTank { fluid, capacity: handler.capacity(host, index, None) });
        }
        Some(tanks)
    }

    fn drain_fluid(&mut self, pos: [i32; 3], face: block_api_v1::Direction, amount: u32) -> Option<FluidStack> {
        if self.served_from_data(pos) {
            return FluidStorage::new(&mut self.store()).drain(pos, None, amount, true);
        }
        let handler = self.fluids_handler(pos, face)?;
        let host = self.host.get();
        for index in 0..handler.size(host) {
            let Some(resource) = handler.resource(host, index) else { continue };
            if handler.amount(host, index) == 0 {
                continue;
            }
            let outcome = host.transaction(|host, tx| handler.extract_at(host, tx, index, &resource, amount).map_err(|_| ()));
            let moved = outcome.unwrap_or(0);
            if moved > 0 {
                return pure_fluid_stack(&resource, moved);
            }
        }
        None
    }

    fn fill_fluid(&mut self, pos: [i32; 3], face: block_api_v1::Direction, stack: &FluidStack, execute: bool) -> u32 {
        // A block with its own fluid rule decides itself, over its saved data: the
        // fill runs on the store's read copies, and only an executed fill that took
        // some is written back (the canonical filler path).
        if let Some(block) = self.block_id(pos) {
            if block_entity_api_v1::has_fluid_filler(&block) {
                let mut store = self.store();
                let Some((mut data, mut items)) = store.read(pos) else { return 0 };
                let taken = block_entity_api_v1::BlockEntityTypeRegistry::fill_fluid(&block, pos, &mut data, &mut items, stack.clone(), Some(face), execute).unwrap_or(0);
                if execute && taken > 0 {
                    store.write(pos, data, items);
                }
                return taken;
            }
        }
        if self.served_from_data(pos) {
            return FluidStorage::new(&mut self.store()).fill(pos, stack, execute);
        }
        let Some(handler) = self.fluids_handler(pos, face) else { return 0 };
        let host = self.host.get();
        let Some(native) = native_fluid_stack(stack) else { return 0 };
        let resource = mod_api::FluidResource::of(&native);
        if execute {
            let outcome = host.transaction(|host, tx| handler.insert(host, tx, &resource, stack.amount).map_err(|_| ()));
            return outcome.unwrap_or(0);
        }
        // A simulation only reports the room: the tanks that are empty or already
        // hold this fluid, up to what was offered. Nothing is written.
        let mut room = 0u32;
        for index in 0..handler.size(host) {
            let accepts = match handler.resource(host, index) {
                None => true,
                Some(held) => held.matches(&native),
            };
            if accepts {
                room = room.saturating_add(handler.capacity(host, index, Some(&resource)).saturating_sub(handler.amount(host, index)));
            }
        }
        room.min(stack.amount)
    }

    fn block_state(&mut self, pos: [i32; 3]) -> Option<String> {
        let host = self.host.get();
        let level = host.level(&self.dimension)?;
        let state = level.block_state(host, pos)?;
        host.block_state_string(state)
    }
}

/// Whether an effect id names fire resistance (the host lists a mob's effects with or without the namespace).
fn is_fire_resistance(effect: &str) -> bool {
    effect == "minecraft:fire_resistance" || effect == "fire_resistance"
}

/// The entities of the level in place, for a ticker: item entities with their stacks, and living entities with the
/// facts a caller's own rules decide with (fire immunity, invulnerability, fire resistance).
struct HostEntities {
    host: ServerHandle,
    dimension: String,
}

impl HostEntities {
    /// The numeric id to queue a push for, when the entity can be named: the host's entity call names
    /// it, or it is a player the player list names (the entity call does not name every player; see
    /// `position_of`). The push is queued either way, and the game's own resolution at its rider
    /// synchronisation has the last word.
fn push_target(&mut self, id: u64) -> Option<u32> {
        // The host's entity naming the Horizon bridge used has no mod_api counterpart; the
        // queue carries the numeric id and the game-side rider synchronisation resolves it.
        u32::try_from(id).ok()
    }
}

struct PendingBreak { pos: [i32; 3], dimension: String, state: Option<BlockState>, player: player_api::ServerPlayer, equipment: Vec<(String, player_api::StackData)>, face: Option<block_api_v1::Direction>, yaw: f32, pitch: f32, creative: bool, may_build: bool, offhand_place_on: Vec<String>, offhand_place_predicates: Vec<events_interaction_v0::AdventurePlacePredicate>, mined_block_entity: Option<NbtCompound> }
static PENDING_BREAKS: std::sync::Mutex<Vec<PendingBreak>> = std::sync::Mutex::new(Vec::new());

/// The face each player last started digging, by uuid: the break hook itself is not told the face, but the dig's start is
/// (`left_click_block`), and a break belongs to the dig the player last started.
static LAST_DIG_FACE: std::sync::Mutex<std::collections::BTreeMap<u128, block_api_v1::Direction>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The last redstone strength reported to each block entity that hears signal changes, by dimension and position: a
/// change is what is reported, and the first sight of a block entity counts as one.
static LAST_SIGNAL: std::sync::Mutex<std::collections::BTreeMap<(String, [i32; 3]), u8>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Whether the redstone strength reaching the block entity at `pos` in `dimension` changed since it was last
/// reported, recording the new strength: the first sight of a block entity counts as a change, so a hook can
/// settle its state, and a poisoned record reports the change rather than swallowing it.
pub(crate) fn signal_changed(dimension: String, pos: [i32; 3], strength: u8) -> bool {
    let key = (dimension, pos);
    match LAST_SIGNAL.lock() {
        Ok(mut last) if last.get(&key) != Some(&strength) => { last.insert(key, strength); true }
        Ok(_) => false,
        Err(_) => true,
    }
}

/// The acting player, their dimension and main-hand stack, and the block at `pos`, as the block break events report them.
fn adventure_place_entries(stack: &ItemStack) -> Vec<String> {
    let Some(tag) = component_tag(stack, "minecraft:can_place_on") else { return Vec::new() };
    let Some(nbt) = nbt_from_tag(tag) else { return Vec::new() };
    let mut entries = Vec::new();
    match &nbt {
        Nbt::Compound(component) => {
            if let Some(Nbt::List(predicates)) = component.get("blocks") {
                for predicate in predicates { adventure_place_entry(predicate, &mut entries); }
            }
        }
        Nbt::List(predicates) => { for predicate in predicates { adventure_place_entry(predicate, &mut entries); } }
        Nbt::String(spec) => entries.push(spec.clone()),
        _ => {}
    }
    entries
}

/// One block predicate of a place tag, as its text entries (see `adventure_place_entries`): a compound names its
/// blocks (one id or a list) and may narrow them with a state test, whose entries ride as the suffix.
fn adventure_place_entry(predicate: &Nbt, entries: &mut Vec<String>) {
    match predicate {
        Nbt::String(spec) => entries.push(spec.clone()),
        Nbt::Compound(predicate) => {
            if predicate.get("nbt").is_some() { return; }
            let suffix = match predicate.get("state") {
                Some(Nbt::Compound(state)) if !state.is_empty() => {
                    let mut pairs = Vec::new();
                    for (key, value) in state.iter() {
                        let Nbt::String(value) = value else { return };
                        pairs.push(format!("{key}={value}"));
                    }
                    format!("[{}]", pairs.join(","))
                }
                _ => String::new(),
            };
            match predicate.get("blocks") {
                Some(Nbt::String(spec)) => entries.push(format!("{spec}{suffix}")),
                Some(Nbt::List(specs)) => { for spec in specs { if let Nbt::String(spec) = spec { entries.push(format!("{spec}{suffix}")); } } }
                _ => {}
            }
        }
        _ => {}
    }
}

/// The break the game's break-completion seam reports (see `pluto_break_complete_access`): the break at
/// `completed.pos` in `completed.dimension` went through and the block is gone. Runs its `AFTER` now, inside
/// the break, while the breaking player is still the acting one — before the removal is sent to the players
/// around. A pending break the seam does not name stays queued for the next tick, as before.
fn nbt_from_tag(tag: &Tag) -> Option<Nbt> {
    Some(match tag {
        Tag::End => return None,
        Tag::Byte(v) => Nbt::Byte(*v),
        Tag::Short(v) => Nbt::Short(*v),
        Tag::Int(v) => Nbt::Int(*v),
        Tag::Long(v) => Nbt::Long(*v),
        Tag::Float(bits) => Nbt::Float(f32::from_bits(*bits)),
        Tag::Double(bits) => Nbt::Double(f64::from_bits(*bits)),
        Tag::ByteArray(v) => Nbt::ByteArray(v.clone()),
        Tag::String(s) => Nbt::String(s.to_string_lossy()),
        Tag::List(items) => Nbt::List(items.iter().filter_map(nbt_from_tag).collect()),
        Tag::Compound(c) => Nbt::Compound(compound_from_tag(c)),
        Tag::IntArray(v) => Nbt::IntArray(v.clone()),
        Tag::LongArray(v) => Nbt::LongArray(v.clone()),
    })
}

pub(crate) fn tag_from_nbt(nbt: &Nbt) -> Tag {
    match nbt {
        Nbt::Byte(v) => Tag::Byte(*v),
        Nbt::Short(v) => Tag::Short(*v),
        Nbt::Int(v) => Tag::Int(*v),
        Nbt::Long(v) => Tag::Long(*v),
        Nbt::Float(v) => Tag::Float(v.to_bits()),
        Nbt::Double(v) => Tag::Double(v.to_bits()),
        Nbt::ByteArray(v) => Tag::ByteArray(v.clone()),
        Nbt::String(s) => Tag::String(s.as_str().into()),
        Nbt::List(items) => Tag::List(items.iter().map(tag_from_nbt).collect()),
        Nbt::Compound(c) => Tag::Compound(compound_to_tag(c)),
        Nbt::IntArray(v) => Tag::IntArray(v.clone()),
        Nbt::LongArray(v) => Tag::LongArray(v.clone()),
    }
}

/// Edits the custom data of the stack the acting player carries in `slot` (`Host::carried_stack` by the inventory's slot numbers: the selected
/// hotbar slot, 100 to 103 for armor, -106 for the off hand), when it is still of `item`; the whole stack goes back through the same
/// `slot_of` / `write_slot` pair the item-wear adapter uses, so every other component stays as the game had it.
pub(crate) fn compound_from_tag(compound: &Compound) -> NbtCompound {
    compound.iter().filter_map(|(key, tag)| Some((key.to_string_lossy(), nbt_from_tag(tag)?))).collect()
}

pub(crate) fn compound_to_tag(compound: &NbtCompound) -> Compound {
    compound.iter().map(|(key, nbt)| (key.as_str().into(), tag_from_nbt(nbt))).collect()
}

/// A custom data compound from its JSON form, for transports that carry data as JSON (the item
/// behaviour transport). JSON has no byte or null: booleans read as 0/1 bytes and null as an
/// empty string; the queries this feeds inspect keys, structure and strings, which JSON keeps.
fn nbt_from_json(value: &serde_json::Value) -> NbtCompound {
    match value {
        serde_json::Value::Object(map) => map.iter().map(|(key, value)| (key.clone(), nbt_value_from_json(value))).collect(),
        _ => NbtCompound::new(),
    }
}

fn nbt_value_from_json(value: &serde_json::Value) -> Nbt {
    match value {
        serde_json::Value::Null => Nbt::String(String::new()),
        serde_json::Value::Bool(flag) => Nbt::Byte(i8::from(*flag)),
        serde_json::Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                if let Ok(int) = i32::try_from(int) { Nbt::Int(int) } else { Nbt::Long(int) }
            } else {
                Nbt::Double(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => Nbt::String(text.clone()),
        serde_json::Value::Array(values) => Nbt::List(values.iter().map(nbt_value_from_json).collect()),
        serde_json::Value::Object(_) => Nbt::Compound(nbt_from_json(value)),
    }
}

/// A stack as an item slot: item, count, damage, max damage and custom data; None for an item id PlutoLib cannot name.
/// The face of `hit`'s block the view enters it through, as a unit offset: the hit
/// point lies on that face's plane, so it is the face whose plane is nearest the
/// point. A point tied between faces (an edge or a corner) reads as the first of
/// them in west, east, down, up, north, south order.
pub(crate) fn slot_of(stack: &ItemStack) -> Option<ItemSlot> {
    let data = read_stack(stack);
    let mut slot = ItemSlot::new(crate::pure::base::Identifier::parse(&data.item).ok()?, data.count);
    slot.damage = data.damage;
    slot.max_damage = data.max_damage;
    slot.custom_data = data.custom_data;
    slot.tool = read_tool(stack);
    slot.attribute_modifiers = read_attribute_modifiers(stack);
    slot.enchantments = read_enchantments(stack);
    slot.custom_model_data = data.custom_model_data;
    slot.profile = read_profile(stack);
    slot.map_id = match component_tag(stack, "minecraft:map_id") {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    };
    slot.capture(stack.clone());
    Some(slot)
}

/// A custom data compound in its JSON form, for transports that carry data as JSON (the loot
/// function's stack keeps its components as JSON). The mirror of `nbt_from_json`: bytes and
/// booleans have no JSON form of their own, so a byte rides as its number.
fn json_from_compound(compound: &NbtCompound) -> serde_json::Value {
    serde_json::Value::Object(compound.iter().map(|(key, value)| (key.clone(), json_value_from_nbt(value))).collect())
}

fn json_value_from_nbt(nbt: &Nbt) -> serde_json::Value {
    match nbt {
        Nbt::Byte(value) => serde_json::Value::from(*value),
        Nbt::Short(value) => serde_json::Value::from(*value),
        Nbt::Int(value) => serde_json::Value::from(*value),
        Nbt::Long(value) => serde_json::Value::from(*value),
        Nbt::Float(value) => serde_json::Number::from_f64(f64::from(*value)).map_or(serde_json::Value::Null, serde_json::Value::Number),
        Nbt::Double(value) => serde_json::Number::from_f64(*value).map_or(serde_json::Value::Null, serde_json::Value::Number),
        Nbt::ByteArray(values) => serde_json::Value::Array(values.iter().map(|value| serde_json::Value::from(*value)).collect()),
        Nbt::String(value) => serde_json::Value::from(value.clone()),
        Nbt::List(values) => serde_json::Value::Array(values.iter().map(json_value_from_nbt).collect()),
        Nbt::Compound(compound) => json_from_compound(compound),
        Nbt::IntArray(values) => serde_json::Value::Array(values.iter().map(|value| serde_json::Value::from(*value)).collect()),
        Nbt::LongArray(values) => serde_json::Value::Array(values.iter().map(|value| serde_json::Value::from(*value)).collect()),
    }
}

/// A loot roll's stack as an item slot: item, count, damage, enchantments and the
/// `minecraft:custom_data` component (the one a loot function of a mod's own kind reads and
/// writes); None for an item id PlutoLib cannot name.
fn write_slot(stack: &mut ItemStack, slot: &ItemSlot) {
    let item = slot.item.to_string();
    let captured = slot.captured::<ItemStack>().filter(|old| stack_item_name(old) == item).cloned();
    let built = captured.or_else(|| mod_api::__private::item_key(&item).and_then(|key| ItemStack::new(key, slot.count.max(1))));
    let Some(built) = built else { return };
    *stack = built;
    if slot.count > 0 && stack.count() != slot.count {
        let _ = stack.set_count(slot.count);
    }
    if stack.damage() != slot.damage {
        if slot.damage == 0 {
            stack.clear_damage();
        } else {
            stack.set_damage(slot.damage);
        }
    }
    let before = read_stack(stack);
    let mut patch = Compound::new();
    let mut set_component = |patch: &mut Compound, id: &str, value: Option<Tag>| match value {
        Some(tag) => {
            patch.insert(id.into(), tag);
        }
        None => {
            let removal = format!("!{id}");
            patch.insert(removal.as_str().into(), Tag::Compound(Compound::new()));
        }
    };
    if slot.max_damage != before.max_damage {
        set_component(&mut patch, "minecraft:max_damage", slot.max_damage.filter(|m| *m > 0).map(Tag::Int));
    }
    if slot.custom_data != before.custom_data {
        set_component(&mut patch, "minecraft:custom_data", (!slot.custom_data.is_empty()).then(|| Tag::Compound(compound_to_tag(&slot.custom_data))));
    }
    // The stack's own tool component; the native encoder/decoder and mining rules read it from here.
    if slot.tool != read_tool(stack) {
        set_component(&mut patch, "minecraft:tool", slot.tool.as_ref().map(|tool| Tag::Compound(compound_to_tag(tool))));
    }
    // The stack's own attribute modifiers: the host applies them to a player holding or wearing the stack.
    if slot.attribute_modifiers != read_attribute_modifiers(stack) {
        set_component(&mut patch, "minecraft:attribute_modifiers", slot.attribute_modifiers.as_ref()
            .map(|list| Tag::List(list.iter().map(|modifier| Tag::Compound(compound_to_tag(modifier))).collect())));
    }
    // The stack's own enchantments: the host applies them (fortune, silk touch, respiration...) to the holder or wearer.
    if slot.enchantments != read_enchantments(stack) {
        let component = enchantments_component(stack);
        set_component(&mut patch, component, slot.enchantments.as_ref().map(|levels| {
            let compound: NbtCompound = levels.iter().map(|(id, level)| (id.clone(), Nbt::Int(*level))).collect();
            Tag::Compound(compound_to_tag(&compound))
        }));
    }
    // The stack's own model selection: the item definition's `select`/`range_dispatch`/`condition` read it from here.
    if slot.custom_model_data != read_custom_model_data(stack) {
        set_component(&mut patch, "minecraft:custom_model_data", custom_model_data_tag(&slot.custom_model_data));
    }
    // The stack's own profile: a player head's owner, whose skin the head shows.
    if slot.profile != read_profile(stack) {
        set_component(&mut patch, "minecraft:profile", slot.profile.as_ref().map(|profile| Tag::Compound(compound_to_tag(profile))));
    }
    // The stack's own map id: a filled map's identity, which the map tick and the map face read.
    let before_map = match component_tag(stack, "minecraft:map_id") {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    };
    if slot.map_id != before_map {
        set_component(&mut patch, "minecraft:map_id", slot.map_id.map(Tag::Int));
    }
    if !patch.is_empty() {
        let _ = stack.apply_components(&patch);
    }
}

/// The component a stack's enchantments live in: vanilla keeps an enchanted book's in
/// `minecraft:stored_enchantments` (EnchantedBookItem reads and writes that one), everything
/// else's in `minecraft:enchantments`. A slot's enchantments are the stack's, whichever it is.
fn enchantments_component(stack: &ItemStack) -> &'static str {
    if stack_item_name(stack) == "minecraft:enchanted_book" { "minecraft:stored_enchantments" } else { "minecraft:enchantments" }
}

/// The stack's own enchantments component as enchantment id to level, None when it has none of its own.
fn read_enchantments(stack: &ItemStack) -> Option<std::collections::BTreeMap<String, i32>> {
    match component_tag(stack, enchantments_component(stack)) {
        Some(Tag::Compound(levels)) => Some(compound_from_tag(levels).into_iter().filter_map(|(id, level)| match level { Nbt::Int(level) => Some((id, level)), _ => None }).collect()),
        _ => None,
    }
}

/// The stack's own `minecraft:attribute_modifiers` component as public NBT, None when it has none of its own.
fn read_attribute_modifiers(stack: &ItemStack) -> Option<Vec<NbtCompound>> {
    match component_tag(stack, "minecraft:attribute_modifiers") {
        Some(Tag::List(items)) => Some(items.iter().filter_map(|item| match item { Tag::Compound(compound) => Some(compound_from_tag(compound)), _ => None }).collect()),
        _ => None,
    }
}

/// The stack's own `minecraft:tool` component as public NBT, None when it has none of its own.
fn read_tool(stack: &ItemStack) -> Option<NbtCompound> {
    match component_tag(stack, "minecraft:tool") {
        Some(Tag::Compound(compound)) => Some(compound_from_tag(compound)),
        _ => None,
    }
}

/// Runs `f` on public data/slots and writes back changes, retaining each moved slot's source components.
/// True if `f` did something (its own answer).
fn layer_to_native(layer: &block_entity_renderer_api_v1::LayerDefinition) -> mod_api::LayerDefinition {
    use mod_api::{CubeDeformation, CubeListBuilder, MeshDefinition, PartId};
    fn append(mesh: &mut MeshDefinition, parent: PartId, parts: &[(String, block_entity_renderer_api_v1::PartDefinition)]) {
        for (name, part) in parts {
            let mut cubes = CubeListBuilder::create();
            for cube in &part.cubes {
                let [x, y, z] = cube.deformation;
                cubes = cubes.tex_offs(cube.texture_offset[0], cube.texture_offset[1])
                    .set_mirror(cube.mirror)
                    .add_box_with(cube.origin, cube.dimensions, CubeDeformation::xyz(x, y, z));
            }
            let child = mesh.add_or_replace_child(parent, name, cubes, pose_to_native(part.pose));
            append(mesh, child, &part.children);
        }
    }
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    append(&mut mesh, root, &layer.parts);
    mod_api::LayerDefinition::create(mesh, layer.texture_size[0], layer.texture_size[1])
}

fn pose_from_native(pose: mod_api::PartPose) -> PartPose {
    PartPose { translation: [pose.x, pose.y, pose.z], rotation: [pose.x_rot, pose.y_rot, pose.z_rot],
        scale: [pose.x_scale, pose.y_scale, pose.z_scale] }
}
fn pose_to_native(pose: PartPose) -> mod_api::PartPose {
    let mut native = mod_api::PartPose::offset_and_rotation(pose.translation[0], pose.translation[1], pose.translation[2], pose.rotation[0], pose.rotation[1], pose.rotation[2]);
    native.x_scale = pose.scale[0];
    native.y_scale = pose.scale[1];
    native.z_scale = pose.scale[2];
    native
}
fn model_from_native(part: &mod_api::ModelPart) -> ModelPart {
    let polygons = part.polygons.iter().map(|polygon| ModelPolygon {
        vertices: polygon.vertices.map(|v| ModelVertex { pos: v.pos, uv: [v.u, v.v] }),
        normal: polygon.normal,
    }).collect();
    let children = part.children().map(|(name, child)| (name.to_owned(), model_from_native(child))).collect();
    let mut model = ModelPart::new(polygons, children, pose_from_native(part.initial_pose()));
    model.pose = pose_from_native(part.store_pose());
    model.visible = part.visible;
    model.skip_draw = part.skip_draw;
    model
}
/// A worn stack as the item renderer's merged components describe it: the same fields the item colour provider hands a mod.
fn model_to_native(part: &ModelPart) -> mod_api::ModelPart {
    let polygons = part.polygons.iter().map(|polygon| mod_api::ModelPolygon::new(
        polygon.vertices.map(|v| mod_api::ModelVertex::new(v.pos, v.uv[0], v.uv[1])),
        polygon.normal,
    )).collect();
    let children = part.children.iter().map(|(name, child)| (name.clone(), model_to_native(child))).collect();
    let mut model = mod_api::ModelPart::new(polygons, children, pose_to_native(part.initial_pose));
    model.load_pose(pose_to_native(part.pose));
    model.visible = part.visible;
    model.skip_draw = part.skip_draw;
    model
}

/// What a block entity renderer draws on: the game's draw state for this block entity.
fn direction(face: u8) -> block_api_v1::Direction {
    block_api_v1::Direction::ALL[usize::from(face).min(5)]
}

static LOGGED_IN: std::sync::Mutex<Vec<(u128, String)>> = std::sync::Mutex::new(Vec::new());

fn remember_player(uuid: u128, name: &str, joined: bool) {
    let Ok(mut players) = LOGGED_IN.lock() else { return };
    players.retain(|(known, _)| *known != uuid);
    if joined { players.push((uuid, name.to_string())); }
}

/// The only player logged in (a single-player world's), None when there are none or several.
fn sole_player() -> Option<(u128, String)> {
    let players = LOGGED_IN.lock().ok()?;
    if players.len() == 1 { players.first().cloned() } else { None }
}

/// The two issued keys for PlutoLib's JSON attachments, filled by [`register`].
///
/// Horizon let the bridge mint an `AttachmentType` per consumer id at run time; Sunrise
/// attachments are declared once in `register`. So PlutoLib declares exactly two attachments —
/// `pluto_lib:json` and `pluto_lib:json_synced` — whose value is one JSON object text holding
/// every consumer attachment by id (the multiplex keeps the public per-id API unchanged).
static JSON_KEYS: std::sync::OnceLock<(AttachmentKey<String>, AttachmentKey<String>)> = std::sync::OnceLock::new();

fn json_codec() -> AttachmentCodec<String> {
    AttachmentCodec {
        encode: |json: &String, _cx: &CodecContext| {
            Ok(Some([("json".into(), Tag::String(json.as_str().into()))].into()))
        },
        decode: |data: &Compound, _cx: &CodecContext| match data.get(&"json".into()) {
            Some(Tag::String(s)) => Ok(s.to_string_lossy()),
            _ => Err(AttachmentError::Decode),
        },
    }
}

/// The sync twin of [`json_codec`]: SDK 814d486a gives synced attachments
/// their own codec type, whose encode also receives the `initial` snapshot
/// flag. The JSON payload is identical either way, so the flag is ignored.
fn json_sync_codec() -> AttachmentSyncCodec<String> {
    AttachmentSyncCodec {
        encode: |json: &String, _cx: &CodecContext, _initial: bool| {
            Ok(Some([("json".into(), Tag::String(json.as_str().into()))].into()))
        },
        decode: |data: &Compound, _cx: &CodecContext| match data.get(&"json".into()) {
            Some(Tag::String(s)) => Ok(s.to_string_lossy()),
            _ => Err(AttachmentError::Decode),
        },
    }
}

/// The `Hooks::register` body: declare the JSON attachments and keep their issued keys.
pub(crate) fn register(registrar: &mut dyn Registrar, _cx: &RegistrationContext) {
    // SERVER_STOPPED's dispatcher: the woven server-stopped module reads
    // it from the shared API crate when a server run returns, and only a
    // successful return dispatches. Installed here, before any server
    // starts; the first install wins.
    pluto_api::lifecycle::set_server_stopped(lifecycle_events_v1::server_stopped);
    let plain = AttachmentDescriptor::<String>::new("pluto_lib:json", String::new).serialize(json_codec());
    let synced = AttachmentDescriptor::<String>::new("pluto_lib:json_synced", String::new).serialize(json_codec()).sync(json_sync_codec());
    if let (Ok(plain), Ok(synced)) = (registrar.register_attachment_type(plain), registrar.register_attachment_type(synced)) {
        let _ = JSON_KEYS.set((plain, synced));
    }
    // The block-entity, menu, block and skull Parts and declarations of
    // whatever the pure registries hold. This hook is the only drain:
    // consumers fill the pure registries from their own `register` hooks
    // and never declare anything themselves, and their manifests declare
    // this package's dependency with `order = "before"`, so their hooks
    // run before this one in registration dispatch.
    crate::parts::register_parts(registrar);
    // PlutoLib's own declared settings, config screen and config files.
    // Unlike the Parts above — generic dispatchers this package owns — a
    // setting, screen, config or menu Part is registered under the mod
    // whose registrar is lent, so this call drains only "pluto_lib"; a
    // consumer drains its own the same way from its own register hook
    // (see register_declared).
    register_declared(registrar, "pluto_lib");
}

/// The issued key for the JSON attachment of the given sync class, once registered.
pub(crate) fn json_key(sync: bool) -> Option<&'static AttachmentKey<String>> {
    JSON_KEYS.get().map(|(plain, synced)| if sync { synced } else { plain })
}

// ---- Declared settings, config screens and config files (pure: settings_api, config_api) ----
//
// A consumer fills the pure registries from its own register hook like any
// other PlutoLib registry, then calls `pluto_lib::register_declared(registrar,
// "<its mod id>")` with the registrar the game lent THAT hook, and forwards
// the `setting_changed` hook to `pluto_lib::setting_changed`. The registrar
// step cannot ride this package's own register hook: the game binds every
// setting, screen and config to the mod whose registrar registered it (the
// owner in the returned `SettingKey`, the page the Mods screen draws, the
// `<mod id>-<kind>.toml` file name), so registering a consumer's settings
// from here would put them on PlutoLib's page under PlutoLib's name.

/// The host keys issued for the settings registered through [`register_declared`],
/// by (mod id, key): the bridge's half of each pure `Setting` handle.
static SETTING_KEYS: std::sync::Mutex<Vec<(String, String, mod_api::SettingKey)>> = std::sync::Mutex::new(Vec::new());

/// Writes the bridge published to the game itself, waiting for the game's own
/// change notice to come back: the notice for one of these updates the pure
/// mirror silently instead of firing `SettingsEvents::CHANGED` a second time
/// (the pure `Settings::set` already fired it when the mod wrote).
static PUBLISHED: std::sync::Mutex<Vec<(String, String, mod_api::SettingValue)>> = std::sync::Mutex::new(Vec::new());

fn host_setting_value(value: settings_api::SettingValue) -> mod_api::SettingValue {
    match value {
        settings_api::SettingValue::Toggle(on) => mod_api::SettingValue::Toggle(on),
        settings_api::SettingValue::Choice(index) => mod_api::SettingValue::Choice(index),
        settings_api::SettingValue::Range(v) => mod_api::SettingValue::Range(v),
        settings_api::SettingValue::Color(rgb) => mod_api::SettingValue::Color(rgb),
    }
}

fn pure_setting_value(mod_id: &str, key: &str, value: mod_api::SettingValue) -> settings_api::SettingValue {
    match value {
        mod_api::SettingValue::Toggle(on) => settings_api::SettingValue::Toggle(on),
        mod_api::SettingValue::Choice(index) => settings_api::SettingValue::Choice(index),
        mod_api::SettingValue::Range(v) => settings_api::SettingValue::Range(v),
        mod_api::SettingValue::Color(rgb) => settings_api::SettingValue::Color(rgb),
        // The host's value enum is non-exhaustive; a kind this version does
        // not know reads as the setting's declared default.
        _ => settings_api::default_value_of(mod_id, key).unwrap_or(settings_api::SettingValue::Toggle(false)),
    }
}

fn host_setting_spec(spec: &settings_api::SettingSpec) -> mod_api::SettingSpec {
    let host = match &spec.kind {
        settings_api::SettingKind::Toggle { default } => mod_api::SettingSpec::toggle(spec.key.clone(), spec.label.clone(), *default),
        settings_api::SettingKind::Choice { options, default } => mod_api::SettingSpec::choice(spec.key.clone(), spec.label.clone(), options.clone(), *default),
        settings_api::SettingKind::Range { min, max, step, default } => mod_api::SettingSpec::range(spec.key.clone(), spec.label.clone(), *min, *max, *step, *default),
        settings_api::SettingKind::Color { default } => mod_api::SettingSpec::color(spec.key.clone(), spec.label.clone(), *default),
    };
    match &spec.tooltip {
        Some(tooltip) => host.tooltip(tooltip.clone()),
        None => host,
    }
}

fn setting_key(mod_id: &str, key: &str) -> Option<mod_api::SettingKey> {
    SETTING_KEYS.lock().ok()?.iter().find(|(owner, name, _)| owner == mod_id && name == key).map(|(_, _, key)| *key)
}

/// Registers one mod's declared settings, config screen and config files with
/// the game, and attaches the Parts of the menus it declares, through that
/// mod's own registrar. A consumer calls this from its register hook, after
/// filling the pure registries; PlutoLib's own register hook calls it for
/// `"pluto_lib"`. A spec the game refuses (its `check` failed, or the key is
/// registered already) is skipped: the setting then reads as its default and
/// never appears on the mod's page.
pub fn register_declared(registrar: &mut dyn Registrar, mod_id: &str) {
    // The menu Parts are owner-bound like the settings below: the game
    // routes a menu's button and close hooks to the mod whose package
    // declares the menu type, so the Part must be attached through that
    // mod's registrar or those hooks never reach it. The menu screen
    // factories are looked up by type alone and stay in `register_parts`.
    crate::parts::register_menu_parts(registrar, mod_id);
    for spec in settings_api::registered_for(mod_id) {
        if let Ok(key) = registrar.register_setting(host_setting_spec(&spec)) {
            if let Ok(mut keys) = SETTING_KEYS.lock() {
                keys.push((spec.mod_id.clone(), spec.key.clone(), key));
            }
        }
    }
    if let Some(factory) = settings_api::registered_screen_for(mod_id) {
        let owner = mod_id.to_owned();
        let host_factory: std::sync::Arc<dyn mod_api::ConfigScreenFactory> = std::sync::Arc::new(move |_host: &dyn mod_api::ClientHost| {
            factory(&settings_api::ConfigScreenContext { mod_id: owner.clone() })
        });
        let _ = registrar.register_config_screen(host_factory);
    }
    for spec in config_api::registered().into_iter().filter(|spec| spec.mod_id == mod_id) {
        let file = spec.file.clone().unwrap_or_else(|| default_config_file(&spec));
        let host_spec = mod_api::ConfigSpec::new(host_config_kind(spec.kind), spec.default_text.clone()).file(std::path::PathBuf::from(&file));
        let (owner, kind) = (spec.mod_id.clone(), spec.kind);
        let listener: std::sync::Arc<mod_api::ConfigListener> = std::sync::Arc::new(move |event, snapshot| {
            fire_config_event(&owner, kind, &file, event, snapshot);
            Ok(())
        });
        let _ = registrar.register_config(host_spec, Some(listener));
    }
}

/// The file a config lands in when the mod did not name one:
/// `config/<mod_id>-<kind>.toml`, the pure contract's name, set explicitly so
/// it does not depend on which mod's registrar carried the registration.
fn default_config_file(spec: &config_api::ConfigSpec) -> String {
    let suffix = match spec.kind {
        ConfigKind::Client => "client",
        ConfigKind::Common => "common",
        ConfigKind::Server => "server",
    };
    format!("{}-{}.toml", spec.mod_id, suffix)
}

fn host_config_kind(kind: ConfigKind) -> mod_api::ConfigKind {
    match kind {
        ConfigKind::Client => mod_api::ConfigKind::Client,
        ConfigKind::Common => mod_api::ConfigKind::Common,
        ConfigKind::Server => mod_api::ConfigKind::Server,
    }
}

/// One registered config's lifecycle, translated into the pure event of the
/// same moment. The listener is per registration, so the pure identity comes
/// from the registration itself, not from the snapshot's owner field.
fn fire_config_event(mod_id: &str, kind: ConfigKind, file: &str, event: mod_api::ConfigEvent<'_>, snapshot: &mod_api::ConfigSnapshot) {
    let config = ModConfig { mod_id: mod_id.to_owned(), kind, file: file.to_owned(), text: snapshot.text.clone() };
    match event {
        mod_api::ConfigEvent::Loading(_) => config_api::loading(config),
        mod_api::ConfigEvent::Reloading(_) => config_api::reloading(config),
        mod_api::ConfigEvent::Unloading(_) => config_api::unloading(config),
        // The host's lifecycle enum is non-exhaustive; a moment this version
        // does not know has no pure counterpart and is dropped.
        _ => {}
    }
}

/// The `setting_changed` hook body, and the forwarder a consumer's own
/// `setting_changed` hook calls (`pluto_lib::setting_changed`): the game
/// delivers a change only to the setting's owner, so the bridge hears a
/// consumer's changes through the consumer's hook. The new value lands in
/// the pure mirror and `SettingsEvents::CHANGED` fires — silently when the
/// change is the echo of a write this bridge published itself.
pub fn setting_changed(_host: &dyn mod_api::Host, event: &mut mod_api::SettingChangedEvent<'_>) {
    let echo = if let Ok(mut published) = PUBLISHED.lock() {
        match published.iter().position(|(owner, key, value)| owner == event.mod_id && key == event.key && *value == event.value) {
            Some(index) => {
                published.remove(index);
                true
            }
            None => false,
        }
    } else {
        false
    };
    settings_api::host_value(event.mod_id, event.key, pure_setting_value(event.mod_id, event.key, event.value), !echo);
}

/// Fills the pure mirror with the values this side's store already holds, for
/// every setting registered through [`register_declared`]. Seeding is silent
/// and only fills settings nobody has reported yet, so it runs when a
/// session starts and never overwrites a live value.
fn seed_settings(read: impl Fn(mod_api::SettingKey) -> Option<mod_api::SettingValue>) {
    let keys: Vec<(String, String, mod_api::SettingKey)> = SETTING_KEYS.lock().map(|keys| keys.clone()).unwrap_or_default();
    for (mod_id, key, host_key) in keys {
        if let Some(value) = read(host_key) {
            settings_api::host_value(&mod_id, &key, pure_setting_value(&mod_id, &key, value), false);
        }
    }
}

/// Publishes the writes mods queued through `Settings::set` to this side's
/// store. Each published write is remembered so its change notice, when the
/// game delivers it to the owner, reads as an echo (see [`setting_changed`]).
fn publish_pending(mut write: impl FnMut(mod_api::SettingKey, mod_api::SettingValue) -> bool) {
    for change in settings_api::take_pending_writes() {
        let Some(key) = setting_key(&change.mod_id, &change.key) else { continue };
        let value = host_setting_value(change.value);
        if let Ok(mut published) = PUBLISHED.lock() {
            published.push((change.mod_id.clone(), change.key.clone(), value));
        }
        if !write(key, value) {
            if let Ok(mut published) = PUBLISHED.lock() {
                published.retain(|(owner, name, _)| !(owner == &change.mod_id && name == &change.key));
            }
        }
    }
}

// ---- Hook bodies (called from the `#[sunrise_mod]` impl in lib.rs) ----

/// Actions a pure callback queued against a player (a shear's outcome, a loot
/// drop's rewards), applied through the host. Effect grants land directly;
/// the remaining kinds were handed to game-side module queues in the Horizon
/// bridge and are the module side's to pull under the inversion (L3/L6).
/// Whether the entity is a player, by its kind: several action contracts
/// split on it (a knockback reaches mobs only, an effect-duration set
/// reaches players only).
fn entity_is_player(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> bool {
    entity_kind_id(host, entity).is_some_and(|kind| kind.to_string() == "minecraft:player")
}

/// Applies one queued entity action to the party it names, through the
/// host's own verbs — the same calls the entity reach itself uses (hurt,
/// teleport, knockback, add_effect). `other` is the hit's other party,
/// for a knockback away from them. Two variants stay unapplied, with
/// their reasons recorded in the wave-2 tranche-2 notes: EditStackData
/// (a player's carried-stack write exists in the player reach, but the
/// mob half needs the living equipment write the host lends only inside
/// its own passes, and a half-applied contract would drop the mob half
/// silently) and MultiplyAttribute (its fold is stateful bookkeeping —
/// a ratio against the factor already folded in, kept apart from the
/// additions and unfolded as they come off — which no other part of this
/// bridge keeps yet).
fn apply_entity_action(host: &mut dyn mod_api::ServerHost, target: mod_api::EntityRef, other: Option<mod_api::EntityRef>, action: &entity_events_v1::EntityAction) {
    use entity_events_v1::EntityAction;
    match action {
        EntityAction::AddEffect { effect, duration, amplifier, .. } => {
            if let Some(living) = host.living(target) {
                if let Some(key) = mod_api::__private::effect_key(effect) {
                    let _ = living.add_effect(host, &mod_api::ActiveEffect::new(key, *duration, *amplifier, false, true, true));
                }
            }
        }
        EntityAction::Heal { amount, .. } => {
            if let Some(living) = host.living(target) {
                living.heal(host, *amount);
            }
        }
        EntityAction::Hurt { amount, damage_type, .. } => {
            // The contract's hurt has no attacker: the host's own hurt
            // call, with no direct or causing entity.
            let _ = target.hurt(host, damage_type, *amount, None, None);
        }
        EntityAction::Teleport { position, .. } => {
            let _ = target.teleport_to(host, *position, None);
        }
        EntityAction::Knockback { strength, direction, .. } => {
            // Mobs only: the host cannot push a player.
            if entity_is_player(host, target) {
                return;
            }
            let Some(living) = host.living(target) else { return };
            let (x, z) = match direction {
                entity_events_v1::KnockbackDirection::Vector { x, z } => (*x, *z),
                entity_events_v1::KnockbackDirection::AgainstFacing => {
                    let yaw = target.rotation(host).map(|rotation| f64::from(rotation[0]).to_radians()).unwrap_or(0.0);
                    (-yaw.sin(), yaw.cos())
                }
                entity_events_v1::KnockbackDirection::AwayFromOther => {
                    // The host's knockback pushes along the negated
                    // vector it is given, so the vector given is the one
                    // from the target toward the other party.
                    let Some(other) = other else { return };
                    let (Some(at), Some(from)) = (target.position(host), other.position(host)) else { return };
                    (from[0] - at[0], from[2] - at[2])
                }
            };
            living.knockback(host, *strength, [x, z]);
        }
        EntityAction::SetFire { seconds, .. } => {
            if target.fire_immune(host) == Some(true) {
                return;
            }
            let ticks = seconds.saturating_mul(20);
            if ticks > target.fire_ticks(host).unwrap_or(0) {
                target.set_remaining_fire_ticks(host, ticks);
            }
        }
        EntityAction::Freeze { ticks, .. } => {
            // Mobs only, and not the kinds the game makes freeze-immune.
            if entity_is_player(host, target) {
                return;
            }
            let Some(living) = host.living(target) else { return };
            if living.can_freeze(host) == Some(false) {
                return;
            }
            let frozen = 140.max(target.ticks_frozen(host).unwrap_or(0)).saturating_add(*ticks);
            target.set_ticks_frozen(host, frozen);
            target.clear_fire(host);
        }
        EntityAction::SetEffectDuration { effect, duration, .. } => {
            // Players only: the host takes the effect off and gives it
            // back at the new duration, keeping its level.
            if !entity_is_player(host, target) {
                return;
            }
            let Some(living) = host.living(target) else { return };
            let Some((_, amplifier, _)) = entity_effects(host, target).into_iter().find(|(id, _, _)| id == effect) else { return };
            let Some(key) = mod_api::__private::effect_key(effect) else { return };
            if living.remove_effect(host, key) {
                let _ = living.add_effect(host, &mod_api::ActiveEffect::new(key, *duration, amplifier, false, true, true));
            }
        }
        EntityAction::DropItem { stack, .. } => {
            if host.living(target).is_none() {
                return;
            }
            if let Some(native) = native_stack(stack) {
                let _ = target.spawn_at_location(host, native, 0.0);
            }
        }
        EntityAction::Summon { kind, .. } => {
            let (Some(level), Some(position)) = (target.level(host), target.position(host)) else { return };
            let _ = level.summon(host, kind, position, compound_to_tag(&NbtCompound::new()));
        }
        EntityAction::EditStackData { .. } | EntityAction::MultiplyAttribute { .. } => {}
    }
}

/// The party an entity action names (every variant carries it first).
fn action_target(action: &entity_events_v1::EntityAction) -> entity_events_v1::ActionTarget {
    use entity_events_v1::EntityAction;
    match action {
        EntityAction::SetFire { target, .. }
        | EntityAction::Heal { target, .. }
        | EntityAction::Freeze { target, .. }
        | EntityAction::Knockback { target, .. }
        | EntityAction::AddEffect { target, .. }
        | EntityAction::EditStackData { target, .. }
        | EntityAction::Hurt { target, .. }
        | EntityAction::Teleport { target, .. }
        | EntityAction::SetEffectDuration { target, .. }
        | EntityAction::MultiplyAttribute { target, .. }
        | EntityAction::DropItem { target, .. }
        | EntityAction::Summon { target, .. } => *target,
    }
}

/// Flushes the wearer-hit report's tick-side queues for the player whose
/// tick this is: the effects the callbacks put on the wearer, the counter
/// damage for the mobs that hurt them, and the actions for the hit's two
/// parties. The report resolves at the damage stage, whose context lends
/// reads only, so its outcomes wait for this tick — the flush point the
/// pure queues were written for ("queued for that player's next tick").
fn flush_wearer_queues(host: &mut dyn mod_api::ServerHost, wearer: i32) {
    let Some(wearer_id) = u32::try_from(wearer).ok() else { return };
    let Some(wearer_entity) = host.entity(wearer_id) else { return };
    for grant in entity_events_v1::take_self_effects(wearer) {
        if let Some(living) = host.living(wearer_entity) {
            if let Some(key) = mod_api::__private::effect_key(&grant.effect) {
                let _ = living.add_effect(host, &mod_api::ActiveEffect::new(key, grant.duration, grant.amplifier, false, true, true));
            }
        }
    }
    for (mob, damage) in entity_events_v1::take_counter_damage(wearer) {
        if let Some(entity) = u32::try_from(mob).ok().and_then(|id| host.entity(id)) {
            // The wearer's own counter hit: the wearer is its causing
            // entity, as a thorns hit names the wearer.
            let _ = entity.hurt(host, &damage.damage_type, damage.amount, None, Some(wearer_entity));
        }
    }
    for (mob, action) in entity_events_v1::take_wearer_actions(wearer) {
        apply_entity_actions(host, Some(wearer_id), u32::try_from(mob).unwrap_or(0), vec![action]);
    }
}

fn apply_player_actions(host: &mut dyn mod_api::ServerHost, uuid: u128, actions: Vec<entity_events_v1::EntityAction>) {
    // In the player contexts (a shear, a break, a catch, a drop pass) the
    // callbacks' actions name the player as the attacker — "what to do to
    // the player" is the contexts' own wording. A victim-targeted action
    // has no referent here and is skipped, as it was when only effects
    // landed (those landed on the player whatever they named; the
    // contexts promise attacker-targeted actions only).
    let Some(player) = host.player(uuid) else { return };
    let entity = player.entity();
    for action in &actions {
        if action_target(action) != entity_events_v1::ActionTarget::Attacker {
            continue;
        }
        apply_entity_action(host, entity, None, action);
    }
}

pub(crate) fn living_fall(event: &mut mod_api::LivingFallEvent<'_>) -> mod_api::Flow {
    if !living_fall_v1::fall_heard() {
        return mod_api::Flow::Continue;
    }
    let fall = living_fall_v1::LivingFall {
        entity: event.entity,
        kind: event.kind.to_owned(),
        distance: std::cell::Cell::new(event.distance),
        multiplier: std::cell::Cell::new(event.multiplier),
    };
    let allowed = living_fall_v1::fall(&fall);
    event.distance = fall.distance.get();
    event.multiplier = fall.multiplier.get();
    cancel_if(!allowed)
}

pub(crate) fn living_jump(event: &mut mod_api::LivingJumpEvent<'_>) {
    entity_events_v1::living_jump(&entity_events_v1::LivingJump { entity: event.entity as i32, kind: event.kind.to_owned() });
}

pub(crate) fn living_jump_power(event: &mut mod_api::LivingJumpPowerEvent<'_>) {
    let Ok(kind) = Identifier::parse(event.kind) else { return };
    let context = JumpPowerContext {
        entity: event.entity,
        entity_type: kind,
        // The hook carries no host, so a cube's size and the block factor
        // the inherited computation already folded into `power` cannot be
        // separated back out; a class answer replaces the whole power, as
        // the woven reach's did.
        slime_size: None,
        block_jump_factor: 1.0,
    };
    if let Some(power) = LivingEntityBehaviors::jump_power(&context) {
        event.power = power;
    }
}

/// The killing blow's Looting level for a drop-chance answer: the causing
/// entity's main hand, read live through the entity-by-id reader.
fn killer_looting(host: &dyn mod_api::Host, causing: i32) -> i32 {
    if causing <= 0 {
        return 0;
    }
    let Some(entity) = host.entity(causing as u32) else { return 0 };
    let Some(living) = host.living(entity) else { return 0 };
    living
        .with_hand_item(host, mod_api::Hand::Main, |view| view.project())
        .flatten()
        .map(|stack| read_stack(&stack).enchantment_level("minecraft:looting"))
        .unwrap_or(0)
}

pub(crate) fn get_equipment_drop_chance(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::GetEquipmentDropChanceEvent<'_>) {
    let Ok(kind) = Identifier::parse(event.kind) else { return };
    let slot = match event.slot {
        mod_api::EquipmentSlot::MainHand => "mainhand",
        mod_api::EquipmentSlot::OffHand => "offhand",
        mod_api::EquipmentSlot::Head => "head",
        mod_api::EquipmentSlot::Chest => "chest",
        mod_api::EquipmentSlot::Legs => "legs",
        mod_api::EquipmentSlot::Feet => "feet",
        mod_api::EquipmentSlot::Body => "body",
        mod_api::EquipmentSlot::Saddle => "saddle",
    };
    let context = EquipmentDropChanceContext {
        entity_type: kind,
        slot: slot.to_owned(),
        // A cube's size rides its entity data, which the death roll does not
        // lend; the woven module read it off the mob itself.
        slime_size: None,
        chance: event.original_chance,
        looting: killer_looting(host, event.source.causing),
    };
    if let Some(answer) = LivingEntityBehaviors::equipment_drop_chance(&context) {
        // The class answer replaces the recorded chance; the enchantment
        // share the event's `chance` already carries over the recorded one
        // (the attacker's Looting included) rides on top, which is the fold
        // the woven death-loot module applied by hand.
        event.chance = answer + (event.chance - event.original_chance);
    }
}

pub(crate) fn living_death(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingDeathEvent<'_>) -> mod_api::Flow {
    let damage = entity_events_v1::LivingDamage {
        entity: event.entity as i32,
        kind: event.kind.to_owned(),
        damage_type: event.source.damage_type.to_owned(),
        attacker: if event.source.causing == 0 { -1 } else { event.source.causing },
        direct: -1,
        amount: 0.0,
    };
    scoped(host, || entity_events_v1::after_death(&damage));
    mod_api::Flow::Continue
}

pub(crate) fn living_damage_pre(event: &mut mod_api::LivingDamagePreEvent<'_>) {
    // The killing blow's direct entity, remembered for the experience report
    // that follows in the same call.
    entity_events_v1::note_killing_direct(event.entity, event.source.direct);
    let damage = entity_events_v1::LivingDamage {
        entity: event.entity,
        kind: event.kind.to_owned(),
        damage_type: event.source.damage_type.to_owned(),
        attacker: event.source.causing,
        direct: event.source.direct,
        amount: event.container.new_damage(),
    };
    let amount = entity_events_v1::modify_damage(&damage);
    let _ = event.container.set_new_damage(amount);
}

/// The state of a hit's causing entity, as the hit context lends it: the
/// view names its kind, effects and health. The positional half of the
/// pure state (on ground, in water, burning) has no reader in the hit
/// context — the woven report read the mob itself, in the game — and
/// stays at its defaults.
fn causing_state(view: &mod_api::LivingView<'_>) -> entity_events_v1::EntityState {
    let effects: Vec<(String, i32, i32)> = view
        .effects()
        .unwrap_or_default()
        .into_iter()
        .map(|effect| (mod_api::__private::effect_key_id(effect.id).unwrap_or_default().to_owned(), effect.amplifier, effect.duration))
        .collect();
    entity_events_v1::EntityState {
        kind: view.kind().and_then(mod_api::__private::entity_type_key_id).map(|name| name.to_string()).unwrap_or_default(),
        effects: effects.iter().map(|(id, _, _)| id.clone()).collect(),
        effect_levels: effects.iter().map(|(id, amplifier, _)| (id.clone(), *amplifier)).collect(),
        health: view.health(),
        max_health: view.max_health(),
        ..Default::default()
    }
}

/// Names the entity behind a hit's causing entity for the damage events
/// of that hit: its type, the stacks in its hands, its attack attribute
/// and its state, read from the causing entity the hit context lends.
/// The woven bridge named them as the game opened the attack (its
/// knockback scope, which no longer exists); the incoming stage is where
/// this bridge first sees the hit whole, and the damage stages that read
/// the facts follow in the same call. Two woven reads have no hit-context
/// counterpart: the chest piece (the view lends hands, not equipment) and
/// the positional state above. A player's note carries its hands only,
/// as the pure contract shapes it.
fn note_attacker_facts(host: &dyn mod_api::HitHost, causing: i32) {
    if causing <= 0 {
        return;
    }
    let Some(view) = host.causing() else { return };
    let state = causing_state(&view);
    let kind_name = state.kind.clone();
    let main_hand = view.with_hand_item(mod_api::Hand::Main, |stack| stack.project()).flatten().map(|stack| read_stack(&stack));
    let off_hand = view.with_hand_item(mod_api::Hand::Off, |stack| stack.project()).flatten().map(|stack| read_stack(&stack));
    let attack_damage = if kind_name == "minecraft:player" {
        0.0
    } else {
        view.attribute_value("minecraft:attack_damage").map(|value| value as f32).unwrap_or(0.0)
    };
    entity_events_v1::note_attacker_facts(
        causing,
        entity_events_v1::AttackerFacts { kind: kind_name, main_hand, off_hand, chest: None, attack_damage, state },
    );
}

/// Names the hit's victim and its causing entity before the hit's own
/// stages read them. Both are read from the views the hit context lends:
/// the victim's health, and a mob's attack attribute (the ender dragon's
/// is not named, as the pure contract shapes it).
fn note_damage_facts(host: &dyn mod_api::HitHost, event: &mod_api::LivingIncomingDamageEvent<'_>) {
    if let Some(victim) = host.victim() {
        let attack_damage = if event.kind == "minecraft:ender_dragon" {
            None
        } else {
            victim.attribute_value("minecraft:attack_damage").map(|value| value as f32)
        };
        entity_events_v1::note_victim_facts(
            event.entity,
            entity_events_v1::VictimFacts { health: victim.health().unwrap_or(0.0), attack_damage },
        );
    }
    note_attacker_facts(host, event.source.causing);
}

/// Notes a hit on a player for the wearer report the incoming stage
/// resolves: the attacking mob as the hit context lends it, and the armor
/// the wearer was last reported wearing. The woven bridge's report was
/// gated on the mob standing within seven blocks of the player and fired
/// for hits that were never the player's; a report noted from the hit
/// itself names only hits that truly land on the wearer. The view names
/// no position, so the report carries none.
fn note_wearer_hit(host: &dyn mod_api::HitHost, event: &mod_api::LivingIncomingDamageEvent<'_>, damage: &LivingDamage) {
    if damage.attacker <= 0 {
        return;
    }
    let Some(view) = host.causing() else { return };
    let state = causing_state(&view);
    let hit = entity_events_v1::WearerHit {
        attacker: damage.attacker,
        kind: state.kind.clone(),
        damage_type: String::new(),
        amount: 0.0,
        direct: -1,
        attacker_state: state,
        attacker_position: None,
        armor: entity_events_v1::armor_of_the_only_wearer(),
        effects: std::cell::RefCell::new(Vec::new()),
        self_effects: std::cell::RefCell::new(Vec::new()),
        counter_damage: std::cell::RefCell::new(Vec::new()),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    entity_events_v1::note_wearer_hit(Some(event.entity), hit);
}

/// Effect grants a hit resolution computed for an entity, waiting for a
/// tick with a writable host: the hit context lends reads only, so the
/// grants cannot land where they are computed.
static PENDING_EFFECT_GRANTS: std::sync::Mutex<Vec<(i32, entity_events_v1::EffectGrant)>> = std::sync::Mutex::new(Vec::new());

fn queue_effect_grants(entity: i32, grants: Vec<entity_events_v1::EffectGrant>) {
    if entity <= 0 || grants.is_empty() {
        return;
    }
    if let Ok(mut queue) = PENDING_EFFECT_GRANTS.lock() {
        queue.extend(grants.into_iter().map(|grant| (entity, grant)));
    }
}

/// Entity actions a weapon hit's callbacks queued, waiting for the same
/// tick drain as the grants: the hit context lends reads only, so the
/// actions cannot land where they are computed (the pure contract has
/// them land before the hit's damage; at this pin they land at the next
/// entity tick instead, as the hit's grants already do).
static PENDING_HIT_ACTIONS: std::sync::Mutex<Vec<(i32, i32, entity_events_v1::EntityAction)>> = std::sync::Mutex::new(Vec::new());

fn queue_hit_actions(victim: i32, attacker: i32, actions: Vec<entity_events_v1::EntityAction>) {
    if actions.is_empty() {
        return;
    }
    if let Ok(mut queue) = PENDING_HIT_ACTIONS.lock() {
        queue.extend(actions.into_iter().map(|action| (victim, attacker, action)));
    }
}

/// Applies the queued weapon-hit actions, at an entity tick, through
/// apply_entity_actions. A party that left the world drops its actions,
/// as a grant's target drops its grants.
fn drain_hit_actions(host: &mut dyn mod_api::ServerHost) {
    let pending = match PENDING_HIT_ACTIONS.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(_) => return,
    };
    for (victim, attacker, action) in pending {
        apply_entity_actions(host, u32::try_from(victim).ok(), u32::try_from(attacker).unwrap_or(0), vec![action]);
    }
}

/// Applies the queued effect grants, at an entity tick: they land through
/// the server host at the first tick that runs after the hit, as the
/// woven queue drain landed them at the next player tick. A target that
/// left the world drops its grants, as the woven drain dropped them.
fn drain_effect_grants(host: &mut dyn mod_api::ServerHost) {
    let pending = match PENDING_EFFECT_GRANTS.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(_) => return,
    };
    for (entity, grant) in pending {
        let Some(target) = u32::try_from(entity).ok().and_then(|id| host.entity(id)) else { continue };
        let Some(living) = host.living(target) else { continue };
        if let Some(key) = mod_api::__private::effect_key(&grant.effect) {
            living.add_effect(host, &mod_api::ActiveEffect::new(key, grant.duration, grant.amplifier, false, true, true));
        }
    }
}

/// A player's weapon hit on a mob, as the incoming stage can state it:
/// the causing view is the attacker (their kind, their state, the weapon
/// in their main hand, their attack ticker by their uuid), the victim
/// view and the event's own victim facts state the target, and the
/// container's new damage is the damage dealt. What the stage cannot
/// state stays empty: the dimension (the hit context is a level host,
/// which names none) and the attacker's position (the view names none).
/// None when the hit is not a player's on a mob — a hit on a player is
/// the wearer report's, and a mob's hit is no weapon hit at all.
fn weapon_hit_report(host: &dyn mod_api::HitHost, event: &mod_api::LivingIncomingDamageEvent<'_>) -> Option<Vec<entity_events_v1::EffectGrant>> {
    if event.kind == "minecraft:player" || !entity_events_v1::weapon_hit_heard() {
        return None;
    }
    let causing = host.causing()?;
    let attacker_state = causing_state(&causing);
    if attacker_state.kind != "minecraft:player" {
        return None;
    }
    let weapon = event
        .causing_weapon
        .and_then(|view| view.project())
        .map(|stack| read_stack(&stack))
        .or_else(|| causing.with_hand_item(mod_api::Hand::Main, |stack| stack.project()).flatten().map(|stack| read_stack(&stack)));
    let attack_ticks = match causing.holder() {
        Some(mod_api::Holder::Player(uuid)) => entity_events_v1::attack_ticks(uuid),
        _ => entity_events_v1::ATTACK_TICKS_CHARGED,
    };
    let hit = entity_events_v1::WeaponHit {
        entity: event.entity,
        kind: event.kind.to_owned(),
        attacker: event.source.causing,
        dimension: String::new(),
        weapon,
        damage_dealt: event.container.new_damage(),
        attack_ticks,
        attacker_state: Some(attacker_state),
        target_state: host.victim().map(|view| causing_state(&view)),
        target_position: Some(event.victim.position),
        attacker_position: None,
        armor: entity_events_v1::armor_worn_by(event.source.causing),
        effects: std::cell::RefCell::new(Vec::new()),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let grants = entity_events_v1::weapon_hit(&hit);
    // The hit's actions queue for the next entity tick's drain, as its
    // grants do (the hit context lends reads only; see queue_hit_actions).
    let actions = entity_events_v1::take_weapon_actions(&hit);
    queue_hit_actions(hit.entity, hit.attacker, actions);
    Some(grants)
}

pub(crate) fn living_incoming_damage(host: &dyn mod_api::HitHost, event: &mut mod_api::LivingIncomingDamageEvent<'_>) -> mod_api::Flow {
    // The parties of the hit, named before the hit's own hooks run, so the
    // damage events of the hit can read them and clamp by them (the woven
    // bridge named them from reaches whose targets are gone: a head on the
    // game's hurt entry for the victim, its knockback scope for the
    // attacker and the wearer report).
    note_damage_facts(host, event);
    let damage = entity_events_v1::LivingDamage {
        entity: event.entity,
        kind: event.kind.to_owned(),
        damage_type: event.source.damage_type.to_owned(),
        attacker: event.source.causing,
        direct: event.source.direct,
        amount: event.container.new_damage(),
    };
    if event.kind == "minecraft:player" {
        note_wearer_hit(host, event, &damage);
    }
    // A player's weapon hit on a mob, reported at the same stage: the
    // causing view names the attacker and lends their weapon, and the
    // effects the callbacks put on the mob queue for the next entity
    // tick's drain, as the wearer resolution's grants do. The actions a
    // callback queues ride the same drain (the hit context lends reads
    // only, so neither lands where it is computed).
    if let Some(grants) = weapon_hit_report(host, event) {
        queue_effect_grants(event.entity, grants);
    }
    if !entity_events_v1::allow_damage(&damage) {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    // The hurt stage, as the damage arrives and before armor and enchantment
    // protection take their share.
    let amount = entity_events_v1::modify_hurt(&damage);
    let _ = event.container.set_new_damage(amount);
    // The wearer-hit report resolves here, as in the Horizon bridge. The
    // effect grants it computes for the attacker are queued for the next
    // entity tick's drain (the hit context lends no entity writes; the
    // woven drain was a game-side module queue whose flush reaches are
    // gone, and the queue now lives in this bridge). The report's own
    // tick-side queues (the wearer's effects, counter damage and actions)
    // flush at the wearer's next player tick (flush_wearer_queues, from
    // player_tick_post); see the L5a section of SUNRISE.md.
    let grants = entity_events_v1::resolve_wearer_hit(&damage);
    queue_effect_grants(damage.attacker, grants);
    mod_api::Flow::Continue
}

pub(crate) fn critical_hit(host: mod_api::HostSide, event: &mut mod_api::CriticalHitEvent<'_>) {
    let mod_api::HostSide::Server(host) = host else { return };
    // A player's melee hit on a living target: what the callbacks leave
    // of the critical and the multiplier is what the game goes on with.
    // The attacker is the acting player, whose state the host swaps in
    // on a player's own paths; a hit the game runs for no acting player
    // names -1 and the callbacks leave it alone. In water is the block
    // at the attacker's feet holding water, as the wearer state reads it.
    let (attacker, on_ground, in_water) = match host.players().acting_player() {
        Some(player) => {
            let entity = player.entity();
            let position = entity.position(host).unwrap_or([0.0; 3]);
            let feet = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
            let in_water = entity.level(host).is_some_and(|level| holds_water_at(host, level, feet));
            (entity.id() as i32, entity.on_ground(host).unwrap_or(false), in_water)
        }
        None => (-1, false, false),
    };
    let hit = entity_events_v1::CriticalHit {
        attacker_entity: attacker,
        attacker_on_ground: on_ground,
        attacker_in_water: in_water,
        target_kind: event.target_kind.to_owned(),
        vanilla_critical: event.vanilla_critical,
        critical: std::cell::Cell::new(event.critical),
        damage_multiplier: std::cell::Cell::new(event.damage_multiplier),
    };
    entity_events_v1::critical_hit(&hit);
    event.critical = hit.critical.get();
    event.damage_multiplier = hit.damage_multiplier.get();
}

/// Every stack `player` carries, each with its place: the hands, the
/// armor and the main inventory's non-empty slots, as the wider events
/// (an ammo request, an item's wear) report them.
pub(crate) fn carried_stacks(host: &mut dyn mod_api::ServerHost, player: u128) -> Vec<entity_events_v1::CarriedStack> {
    let mut carried = Vec::new();
    let Some(target) = host.player(player) else { return carried };
    if let Some(living) = host.living(target.entity()) {
        for (slot, equipment) in [
            (entity_events_v1::StackSlot::MainHand, mod_api::EquipmentSlot::MainHand),
            (entity_events_v1::StackSlot::OffHand, mod_api::EquipmentSlot::OffHand),
            (entity_events_v1::StackSlot::Feet, mod_api::EquipmentSlot::Feet),
            (entity_events_v1::StackSlot::Legs, mod_api::EquipmentSlot::Legs),
            (entity_events_v1::StackSlot::Chest, mod_api::EquipmentSlot::Chest),
            (entity_events_v1::StackSlot::Head, mod_api::EquipmentSlot::Head),
        ] {
            if let Some(stack) = living.with_equipment(host, equipment, |view| view.project()).flatten().and_then(|stack| slot_of(&stack)) {
                carried.push(entity_events_v1::CarriedStack { slot: entity_events_v1::CarriedSlot::Equipment(slot), stack });
            }
        }
    }
    let inventory = target
        .with_inventory(host, |view| view.iter().take_while(|(slot, _)| *slot < 36).filter_map(|(slot, stack)| stack.project().map(|owned| (slot, owned))).collect::<Vec<_>>())
        .unwrap_or_default();
    for (slot, stack) in inventory {
        if let Some(stack) = slot_of(&stack) {
            carried.push(entity_events_v1::CarriedStack { slot: entity_events_v1::CarriedSlot::Inventory(slot), stack });
        }
    }
    carried
}

/// Writes the whole new stacks a callback queued for the places a
/// player carries (an ammo callback consuming its source, a release
/// spending the thrown stack, a wear shared with another tool): a count
/// of 0 empties the place. A place the host can no longer write is
/// skipped, as the canonical bridge skipped it.
pub(crate) fn apply_carried_edits(host: &mut dyn mod_api::ServerHost, player: u128, edits: Vec<entity_events_v1::CarriedEdit>) {
    if edits.is_empty() {
        return;
    }
    let Some(target) = host.player(player) else { return };
    for edit in edits {
        let native = native_slot(Some(edit.stack));
        match edit.slot {
            entity_events_v1::CarriedSlot::Inventory(slot) => {
                let _ = target.set_inventory_slot(host, slot, native);
            }
            entity_events_v1::CarriedSlot::Equipment(slot) => {
                let equipment = match slot {
                    entity_events_v1::StackSlot::MainHand => mod_api::EquipmentSlot::MainHand,
                    entity_events_v1::StackSlot::OffHand => mod_api::EquipmentSlot::OffHand,
                    entity_events_v1::StackSlot::Feet => mod_api::EquipmentSlot::Feet,
                    entity_events_v1::StackSlot::Legs => mod_api::EquipmentSlot::Legs,
                    entity_events_v1::StackSlot::Chest => mod_api::EquipmentSlot::Chest,
                    entity_events_v1::StackSlot::Head => mod_api::EquipmentSlot::Head,
                };
                if let Some(living) = host.living(target.entity()) {
                    let _ = living.set_equipment(host, equipment, native);
                }
            }
        }
    }
}

pub(crate) fn living_get_projectile(host: mod_api::HostSide, event: &mut mod_api::LivingGetProjectileEvent<'_>) {
    let mod_api::HostSide::Server(host) = host else { return };
    if !projectile_events_v1::ammo_heard() {
        return;
    }
    // A living entity about to shoot asks what projectile it fires: the
    // game's own pick is `vanilla`; a callback that supplies one takes
    // over (the game fires it and shrinks nothing, so the callback
    // consumes its source through the edits, which land here), and a
    // supplied count of 0 is no projectile at all.
    let request = projectile_events_v1::AmmoRequest {
        player: event.player,
        name: event.name.to_owned(),
        entity: event.entity,
        kind: event.kind.to_owned(),
        weapon: read_stack(event.weapon),
        vanilla: event.projectile.as_ref().and_then(|stack| slot_of(stack)),
        carried: event.player.map(|uuid| carried_stacks(host, uuid)).unwrap_or_default(),
        supplied: std::cell::RefCell::new(None),
        edits: std::cell::RefCell::new(Vec::new()),
    };
    let dimension = event
        .player
        .and_then(|uuid| host.player(uuid))
        .and_then(|player| player.entity().level(host))
        .map(|level| level.dimension_id().to_owned())
        .unwrap_or_default();
    let (supplied, edits) = scoped_entities(host, &dimension, || projectile_events_v1::ammo(&request));
    if let Some(supplied) = supplied {
        *event.projectile = native_slot(Some(supplied));
    }
    if let Some(uuid) = event.player {
        apply_carried_edits(host, uuid, edits);
    }
}

/// The player a use-item hook names: the acting player, when the hook's
/// entity is theirs or names none. A use by anyone else (a mob's drawn
/// bow) has no player here: the pure use events are a player's only.
fn use_player(host: &mut dyn mod_api::ServerHost, entity: Option<i32>) -> Option<mod_api::PlayerRef> {
    let acting = host.players().acting_player()?;
    match entity {
        Some(id) if acting.entity().id() as i32 != id => None,
        _ => Some(acting),
    }
}

/// What a use of `stack` by `player` reports, whichever use hook asked:
/// the stack as data, where the player stands and looks, and the use's
/// full time — the stack's own use duration, else its item's registered
/// use time, else 0.
struct UseFacts {
    stack: player_api::StackData,
    player: player_api::ServerPlayer,
    dimension: String,
    position: [f64; 3],
    eye: [f64; 3],
    look: [f64; 3],
    creative: bool,
    total: u32,
}

fn use_facts(host: &dyn mod_api::Host, player: mod_api::PlayerRef, stack: &mod_api::ItemStack) -> UseFacts {
    let entity = player.entity();
    let position = entity.position(host).unwrap_or([0.0; 3]);
    let eye = entity.eye_position(host).unwrap_or_else(|| {
        let height = entity.eye_height(host).unwrap_or(0.0);
        [position[0], position[1] + height, position[2]]
    });
    let stack = read_stack(stack);
    let total = item_api_v1::stack_use_duration(&stack)
        .or_else(|| item_api_v1::ItemUseRegistry::get(&stack.item).map(|used| used.use_time))
        .unwrap_or(0);
    UseFacts {
        player: player_api::ServerPlayer { uuid: player.uuid(), name: player.name(host).unwrap_or_default().to_string() },
        dimension: entity.level(host).map(|level| level.dimension_id().to_owned()).unwrap_or_default(),
        position,
        eye,
        look: look_of(entity.rotation(host)),
        creative: player.is_creative(host).unwrap_or(false),
        total: total.max(0) as u32,
        stack,
    }
}

/// The stack in one of the player's hands, as a slot with its data.
fn hand_slot(host: &dyn mod_api::Host, player: mod_api::PlayerRef, hand: mod_api::Hand) -> Option<ItemSlot> {
    host.living(player.entity())?.with_hand_item(host, hand, |view| view.project()).flatten().and_then(|stack| slot_of(&stack))
}

pub(crate) fn living_entity_use_item_tick(host: mod_api::HostSide, event: &mut mod_api::LivingEntityUseItemTickEvent<'_>) -> mod_api::Flow {
    let mod_api::HostSide::Server(host) = host else { return mod_api::Flow::Continue };
    if !item_api_v1::use_tick_heard() {
        return mod_api::Flow::Continue;
    }
    let Some(player) = use_player(host, event.entity) else { return mod_api::Flow::Continue };
    let facts = use_facts(host, player, event.stack);
    // The hook's duration is the ticks left; the report's is the ticks
    // already run, the full time less what is left.
    let tick = item_api_v1::UseTick {
        stack: facts.stack,
        player: facts.player,
        dimension: facts.dimension.clone(),
        position: facts.position,
        eye: facts.eye,
        look: facts.look,
        creative: facts.creative,
        ticks_used: (i64::from(facts.total) - i64::from(event.duration)).max(0) as u32,
        duration: facts.total,
    };
    scoped_entities(host, &facts.dimension, || item_api_v1::using_tick(&tick));
    mod_api::Flow::Continue
}

pub(crate) fn living_entity_use_item_stop(host: mod_api::HostSide, event: &mut mod_api::LivingEntityUseItemStopEvent<'_>) -> mod_api::Flow {
    let mod_api::HostSide::Server(host) = host else { return mod_api::Flow::Continue };
    if !item_api_v1::release_heard() {
        return mod_api::Flow::Continue;
    }
    let Some(player) = use_player(host, event.entity) else { return mod_api::Flow::Continue };
    let facts = use_facts(host, player, event.stack);
    // The pure release is heard only for an item a use registration gave
    // a use time: the game asks nothing for items it uses itself.
    if !item_api_v1::has_stack_use(&facts.stack.item) && item_api_v1::ItemUseRegistry::get(&facts.stack.item).is_none() {
        return mod_api::Flow::Continue;
    }
    let release = item_api_v1::ReleaseUsing {
        stack: facts.stack,
        player: facts.player,
        dimension: facts.dimension.clone(),
        position: facts.position,
        eye: facts.eye,
        look: facts.look,
        creative: facts.creative,
        ticks_used: (i64::from(facts.total) - i64::from(event.duration)).max(0) as u32,
        main_hand: hand_slot(host, player, mod_api::Hand::Main),
        off_hand: hand_slot(host, player, mod_api::Hand::Off),
        used: std::cell::Cell::new(false),
        edits: std::cell::RefCell::new(Vec::new()),
    };
    let (used, edits) = scoped_entities(host, &facts.dimension, || item_api_v1::released(&release));
    apply_carried_edits(host, release.player.uuid, edits);
    // What the callbacks left of `used` — the release counting as a use
    // of the item, starting its cooldown — has no channel at this pin:
    // the stop hook's only write is its cancellation, and the host
    // surface has no cooldown start. The edits land; the cooldown does
    // not. Recorded with the wave-2 gaps.
    let _ = used;
    mod_api::Flow::Continue
}

pub(crate) fn living_experience_drop(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingExperienceDropEvent<'_>) -> mod_api::Flow {
    // The killer the death loot report in the same call named, and the killing
    // blow's direct entity (a projectile there names the stack it was launched
    // from), taken before the heard check so an unheard drop leaves no note.
    let noted_attacker = entity_events_v1::take_experience_attacker(event.entity as i32);
    let direct = entity_events_v1::take_killing_direct(event.entity as i32);
    let projectile_tool = direct.filter(|direct| *direct >= 0).and_then(|direct| u32::try_from(direct).ok()).and_then(entity_events_v1::take_projectile_tool);
    if !entity_events_v1::experience_drop_heard() {
        return mod_api::Flow::Continue;
    }
    // Sunrise names the attacking player on the event itself; the loot
    // report's note is the fallback for a report that names none. The dying
    // entity's own effects come through the entity-by-id reader (L3b).
    let effects: Vec<(String, i32)> = u32::try_from(event.entity)
        .ok()
        .and_then(|id| host.entity(id))
        .map(|entity| entity_effects(host, entity).into_iter().map(|(id, amplifier, _)| (id, amplifier)).collect())
        .unwrap_or_default();
    let attacker = event.attacking_player.or(noted_attacker);
    let player = attacker.and_then(|uuid| host.player(uuid).map(|player| (uuid, player.entity().id() as i32)));
    let looting_slot = attacker.and_then(entity_events_v1::take_looting_slot);
    let drop = entity_events_v1::ExperienceDrop {
        entity: event.entity as i32,
        kind: event.kind.to_owned(),
        player,
        effects,
        projectile_tool,
        looting_slot,
        experience: std::cell::Cell::new(event.amount),
    };
    event.amount = scoped(host, || entity_events_v1::experience_drop(&drop));
    mod_api::Flow::Continue
}

pub(crate) fn player_attack_cooldown_reset(event: &mut mod_api::PlayerAttackCooldownResetEvent<'_>) {
    // The swing the host reports after the attack resolved: the attack ticker
    // resets, so the next hit reads its ticks from a fresh swing.
    entity_events_v1::reset_attack_ticks(event.player);
}

pub(crate) fn player_shear_entity(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerShearEntityEvent<'_>) -> mod_api::Flow {
    let player = event.player;
    // The held stack the event does not carry: the off hand is inventory slot
    // 40, the main hand the selected slot.
    let held = host.player(player).and_then(|player_ref| {
        let slot = if event.off_hand { Some(40u32) } else { player_ref.selected_slot(host).map(|slot| slot as u32) };
        slot.and_then(|slot| player_ref.with_inventory(host, |inventory| inventory.get(slot).and_then(|view| view.project())))
    }).flatten();
    let attempt = entity_events_v1::ShearAttempt {
        player,
        name: event.name.to_owned(),
        entity: event.entity_id,
        off_hand: event.off_hand,
        tool: held.as_ref().map(read_stack),
        cancel: std::cell::Cell::new(false),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let (allowed, actions) = scoped(host, || entity_events_v1::shear(&attempt));
    if !actions.is_empty() {
        apply_player_actions(host, player, actions);
    }
    cancel_if(!allowed)
}

// ---- The death-loot head claim: the `pluto-head-loot-gate` and
// ---- `pluto-living-drops-game` reaches, re-expressed over the pin's
// ---- `loot_drops` / `living_drops` hooks (sunrise#5941) ----

/// The killer a death names, as the head claim reads it: its entity id, its
/// type id and, for a creeper, whether it is charged. Read live through the
/// host while the death is processed; the woven form read the same facts off
/// the killer mob (its species and its charged flag).
#[derive(Clone)]
struct HeadSource {
    killer: u32,
    kind: String,
    powered: bool,
}

/// Killer entity ids whose one head is already claimed. The woven form kept
/// the spent flag on the killer mob itself; entity ids are not reused within
/// a level's lifetime, so a bridge-side pool keyed by id carries the same
/// once-only claim.
static HEAD_CLAIMS: std::sync::Mutex<std::collections::BTreeSet<u32>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The head source of a death, noted by `loot_drops` for the `living_drops`
/// call that follows it: by then an exploding killer may no longer resolve
/// through the host. The same note pattern as the experience report's
/// attacker, above.
static HEAD_SOURCES: std::sync::Mutex<std::collections::BTreeMap<u32, HeadSource>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn head_claimed(killer: u32) -> bool {
    HEAD_CLAIMS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&killer)
}

/// Claims the killer's head; true when this call is the one that claimed it.
fn claim_head(killer: u32) -> bool {
    HEAD_CLAIMS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(killer)
}

fn note_head_source(victim: u32, source: HeadSource) {
    HEAD_SOURCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(victim, source);
}

fn take_head_source(victim: u32) -> Option<HeadSource> {
    HEAD_SOURCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&victim)
}

/// The killer's head facts, read live: its type id through its kind key, and
/// a creeper's charged flag as the `powered` byte of its saved data (the pin
/// host writes that byte from the mob's charged flag when it saves the
/// entity). None when the entity no longer resolves.
fn head_source(host: &mut dyn mod_api::ServerHost, killer: u32) -> Option<HeadSource> {
    let entity = host.entity(killer)?;
    let kind = entity_kind_id(host, entity)?.to_string();
    let powered = kind == "minecraft:creeper"
        && entity.nbt(host).is_some_and(|nbt| matches!(compound_from_tag(&nbt).get("powered"), Some(Nbt::Byte(value)) if *value != 0));
    Some(HeadSource { killer, kind, powered })
}

/// Whether the killer may still drop its one head: a charged creeper whose
/// head is unclaimed. A killer that cannot be resolved reads as not eligible
/// only when a source was read at all; the callers keep the two apart.
fn head_eligible(source: &HeadSource) -> bool {
    source.powered && source.kind == "minecraft:creeper" && !head_claimed(source.killer)
}

pub(crate) fn loot_drops(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LootDropsEvent<'_, '_>) {
    let context = event.context;
    // The experience report that follows in the same call names no player in
    // the Horizon shape; the killer this context names is remembered for it.
    if let (Some((id, _)), Some(player)) = (context.entity, context.player) {
        entity_events_v1::note_experience_attacker(id as i32, player);
    }
    // The head claim (the woven `pluto-head-loot-gate` over the native skull
    // table): the killer this death names is read live and remembered for
    // the living-drops dispatch, a charged creeper whose head is not
    // available has its skull table emptied before any callback runs, and a
    // skull the native roll did produce claims the killer's head.
    let killer = context.damage_source.map(|source| source.causing).filter(|causing| *causing != 0).and_then(|causing| u32::try_from(causing).ok());
    let source = killer.and_then(|id| head_source(host, id));
    if let (Some((victim, _)), Some(source)) = (context.entity, &source) {
        note_head_source(victim, source.clone());
    }
    if context.table == "minecraft:charged_creeper/root" {
        if source.as_ref().is_some_and(|source| !head_eligible(source)) {
            event.drops.clear();
        } else if !event.drops.is_empty() {
            if let Some(source) = &source {
                claim_head(source.killer);
            }
        }
    }
    if !loot_api_v2::drops_heard() {
        return;
    }
    let stacks: Vec<mod_api::ItemStack> = event.drops.iter().collect();
    let Some(slots) = stacks.iter().map(slot_of).collect::<Option<Vec<ItemSlot>>>() else { return };
    let before = slots.clone();
    let drops = loot_api_v2::LootDrops {
        table: context.table.to_owned(),
        dimension: context.dimension.to_owned(),
        origin: context.origin,
        block: context.block.map(|(pos, _)| pos),
        entity: context.entity.map(|(id, kind)| (id, kind.to_owned())),
        // The entity facts the Horizon bridge read off the host (fire
        // immunity, invulnerability) have no reader from the context alone.
        entity_facts: None,
        player: context.player,
        tool: context.tool.map(read_stack),
        explosion: context.explosion,
        used: context.used,
        drops: std::cell::RefCell::new(slots),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let after = scoped(host, || loot_api_v2::modify_drops(&drops));
    let actions = drops.actions.take();
    if let (Some(player), false) = (drops.player, actions.is_empty()) {
        apply_player_actions(host, player, actions);
    }
    if after != before {
        event.drops.clear();
        for slot in after {
            if let Some(stack) = native_slot(Some(slot)) {
                let _ = event.drops.push(stack);
            }
        }
    }
}

/// The living-drop dispatch (the woven `pluto-living-drops-game` module's
/// callback point, over the pin's `living_drops` hook): the host has
/// collected the whole drop list and nothing has spawned yet, which is where
/// the woven module ran the pure callbacks. Appended stacks join the list as
/// drops of their own at the death position with the woven pickup delay;
/// the claim verbs read and spend the same head pool the loot gate uses.
pub(crate) fn living_drops(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingDropsEvent<'_>) -> mod_api::Flow {
    if event.cancelled || !living_entity_drops::has_callbacks().unwrap_or(false) {
        return mod_api::Flow::Continue;
    }
    let killer = (event.source.causing != 0).then(|| event.source.causing).and_then(|causing| u32::try_from(causing).ok());
    let noted = take_head_source(event.entity);
    let source = noted.filter(|noted| Some(noted.killer) == killer).or_else(|| killer.and_then(|id| head_source(host, id)));
    let position = host
        .entity(event.entity)
        .and_then(|entity| entity.position(host))
        .or_else(|| event.drops.first().map(|drop| drop.position))
        .unwrap_or([0.0; 3]);
    let info = living_entity_drops::LivingDropInfo {
        entity: entity_events_v1::EntityInfo { id: event.entity, kind: event.kind.to_owned(), dimension: host.dimension().to_owned() },
        position,
        damage_type: Some(event.source.damage_type.to_owned()),
        killer_type: source.as_ref().map(|source| source.kind.clone()),
    };
    struct Context<'a> {
        info: living_entity_drops::LivingDropInfo,
        source: Option<HeadSource>,
        drops: &'a mut Vec<mod_api::ItemDrop>,
    }
    impl living_entity_drops::LivingEntityDrops for Context<'_> {
        fn info(&self) -> &living_entity_drops::LivingDropInfo {
            &self.info
        }
        fn can_drop_head(&self) -> Result<bool, String> {
            Ok(self.source.as_ref().is_some_and(head_eligible))
        }
        fn claim_head_drop(&mut self) -> Result<bool, String> {
            match &self.source {
                Some(source) if head_eligible(source) => Ok(claim_head(source.killer)),
                _ => Ok(false),
            }
        }
        fn append_stack(&mut self, stack: player_api::StackData) -> Result<(), String> {
            if stack.count == 0 {
                return Err("death drop item unavailable or empty".into());
            }
            let Some(native) = native_stack(&stack) else { return Err("death drop item unavailable or empty".into()) };
            // The woven form published the stack through the game's own item
            // spawn, which draws its motion natively; an ItemDrop carries its
            // motion explicitly and the bridge has no native random loan at
            // this pin, so an appended drop starts still where it appears.
            self.drops.push(mod_api::ItemDrop::new(native, self.info.position, [0.0; 3], 10));
            Ok(())
        }
    }
    let mut context = Context { info, source, drops: event.drops };
    if let Err(error) = scoped(host, || living_entity_drops::dispatch(&mut context)) {
        eprintln!("PlutoLib: living drop callback failed after prior effects: {error}");
    }
    mod_api::Flow::Continue
}

pub(crate) fn menu_links(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuLinksEvent<'_>) {
    let Some(block) = block_entity_api_v1::block_of_menu(event.menu) else { return };
    if screen_handler_api_v1::has_menu_links(&block) {
        let dimension = host.dimension().to_owned();
        let handle = ServerHandle::new(host);
        let named = world_api_v1::with_world(&mut HostWorld(handle), || {
            neighbour_api_v1::with_neighbours(&mut HostNeighbours { host: handle, dimension }, || screen_handler_api_v1::menu_links(&block, event.pos))
        });
        if let Some(positions) = named {
            event.links.extend(positions);
            return;
        }
    }
    for offset in screen_handler_api_v1::neighbour_sources(&block) {
        event.links.push([event.pos[0] + offset[0], event.pos[1] + offset[1], event.pos[2] + offset[2]]);
    }
}

pub(crate) fn left_click_block(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> mod_api::Flow {
    // The break hook is not told the face; the dig's start is, and a break
    // belongs to the dig the player last started.
    if let Some(player) = host.players().acting_player() {
        let face = match event.face {
            [0, -1, 0] => Some(block_api_v1::Direction::Down),
            [0, 1, 0] => Some(block_api_v1::Direction::Up),
            [0, 0, -1] => Some(block_api_v1::Direction::North),
            [0, 0, 1] => Some(block_api_v1::Direction::South),
            [-1, 0, 0] => Some(block_api_v1::Direction::West),
            [1, 0, 0] => Some(block_api_v1::Direction::East),
            _ => None,
        };
        if let (Some(face), Ok(mut last)) = (face, LAST_DIG_FACE.lock()) {
            last.insert(player.uuid(), face);
        }
    }
    mod_api::Flow::Continue
}

// The break family. The canonical bridge enters a player destroy through
// its woven destroy entry; Sunrise carries the same moment as the
// break_block hook (pin-verified: crates/sunrise-mod-vocab/src/hooks/
// break_block.rs, engine entry native_break_block), so the seam ports
// there. The destroy's experience rides the same hook family's removal
// path: the canonical line samples it through its removal seam, and here
// block_drops (the api-carrier drops computation, fired for player breaks
// among others) takes that role. The AFTER half completes through
// player_destroyed_block, which fires inside the destroy carrying the
// removed block entity; the per-player tick flush is the backstop, the
// canonical design's own fallback when no completion point fires.

/// The acting player read once for a destroy: the breaker note and the
/// break context both describe this read (the canonical bridge reads the
/// acting record twice for the same values). The game mode has no
/// server-side read at this pin, so creative comes from the tick aim
/// memory and may_build keeps the contract default; the aim memory also
/// supplies the dimension and the look vector behind yaw / pitch.
struct ActingBreak {
    player: player_api::ServerPlayer,
    entity: i32,
    dimension: String,
    held: Option<player_api::StackData>,
    offhand: Option<ItemStack>,
    look: Option<[f64; 3]>,
    creative: bool,
}

fn carried_stack(host: &mut dyn mod_api::ServerHost, player: mod_api::PlayerRef, slot: Option<usize>) -> Option<ItemStack> {
    let slot = match slot {
        Some(slot) => slot,
        None => player.selected_slot(host)?,
    };
    player.with_inventory(host, |inventory| inventory.get(slot as u32).and_then(|view| view.project())).flatten()
}

fn acting_break(host: &mut dyn mod_api::ServerHost) -> Option<ActingBreak> {
    let acting = host.players().acting_player()?;
    let uuid = acting.uuid();
    let name = LOGGED_IN.lock().ok().and_then(|players| players.iter().find(|(known, _)| *known == uuid).map(|(_, name)| name.clone())).unwrap_or_default();
    let aim = entity_events_v1::aim_of(uuid);
    let dimension = match aim.as_ref().map(|aim| aim.dimension.clone()) {
        Some(dimension) if !dimension.is_empty() => dimension,
        _ => acting.entity().level(host).map(|level| level.dimension_id().to_owned()).unwrap_or_default(),
    };
    let held = carried_stack(host, acting, None).map(|stack| read_stack(&stack));
    let offhand = carried_stack(host, acting, Some(40));
    Some(ActingBreak {
        player: player_api::ServerPlayer { uuid, name },
        entity: acting.entity().id() as i32,
        dimension,
        held,
        offhand,
        look: aim.as_ref().map(|aim| aim.look),
        creative: aim.map(|aim| aim.creative).unwrap_or(false),
    })
}

/// The break context for a destroy, in the canonical bridge's field order.
/// The block entity is not readable before the destroy at this pin (the
/// break event carries none and no host read reaches it), so
/// mined_block_entity stays None here; the AFTER context receives the
/// real compound from the destroyed-block event.
fn break_context(pos: [i32; 3], state: Option<world_api_v1::BlockState>, acting: Option<ActingBreak>) -> events_interaction_v0::BlockBreakContext {
    let mut context = events_interaction_v0::BlockBreakContext::at(pos);
    context.state = state;
    if let Some(acting) = acting {
        context.dimension = acting.dimension;
        context.held = acting.held;
        context.equipment = entity_events_v1::equipment_of(acting.player.uuid);
        context.face = LAST_DIG_FACE.lock().ok().and_then(|last| last.get(&acting.player.uuid).copied());
        if let Some(look) = acting.look {
            context.yaw = ((-look[0]).atan2(look[2]) * 180.0 / std::f64::consts::PI) as f32;
            context.pitch = ((-look[1]).atan2((look[0] * look[0] + look[2] * look[2]).sqrt()) * 180.0 / std::f64::consts::PI) as f32;
        }
        context.creative = acting.creative;
        if let Some(offhand) = &acting.offhand {
            context.offhand_place_on = adventure_place_entries(offhand);
            context.offhand_place_predicates = component_tag(offhand, "minecraft:can_place_on").and_then(nbt_from_tag).map(|nbt| events_interaction_v0::adventure_place_predicates(&nbt)).unwrap_or_default();
        }
        context.player = Some(acting.player);
    }
    context
}

/// Run one queued break's AFTER callbacks. Mirrors the canonical bridge:
/// the held stack is read as it stands now, the way the game's own
/// after-break consumers see the post-break inventory.
fn run_pending_after(host: &mut dyn mod_api::ServerHost, entry: PendingBreak) {
    let uuid = entry.player.uuid;
    let held = host.player(uuid).and_then(|player| carried_stack(host, player, None)).map(|stack| read_stack(&stack));
    let context = events_interaction_v0::BlockBreakContext {
        pos: entry.pos,
        dimension: entry.dimension,
        state: entry.state,
        player: Some(entry.player),
        held,
        equipment: entry.equipment,
        actions: std::cell::RefCell::new(Vec::new()),
        face: entry.face,
        yaw: entry.yaw,
        pitch: entry.pitch,
        creative: entry.creative,
        may_build: entry.may_build,
        offhand_place_on: entry.offhand_place_on,
        offhand_place_predicates: entry.offhand_place_predicates,
        mined_block_entity: entry.mined_block_entity,
        extra_breaks: std::cell::RefCell::new(Vec::new()),
    };
    scoped(host, || events_interaction_v0::after_block_break(&context));
    let actions = context.actions.take();
    if !actions.is_empty() {
        apply_player_actions(host, uuid, actions);
    }
}

/// Complete one player's queued breaks whose block is verifiably gone:
/// the state is re-read, and a break whose block still reads as it did is
/// skipped (the destroy was vetoed after all, or never happened). The
/// canonical bridge's tick flush, unchanged.
fn flush_block_breaks(host: &mut dyn mod_api::ServerHost, uuid: u128) {
    let due: Vec<PendingBreak> = match PENDING_BREAKS.lock() {
        Ok(mut pending) => {
            let (due, rest) = std::mem::take(&mut *pending).into_iter().partition(|entry| entry.player.uuid == uuid);
            *pending = rest;
            due
        }
        Err(_) => return,
    };
    for entry in due {
        let now = host.level(&entry.dimension).and_then(|level| level.block_state(host, entry.pos)).and_then(|state| host.block_state_string(state)).and_then(|text| world_api_v1::BlockState::parse(&text).ok());
        if now.is_none() || now == entry.state {
            continue;
        }
        run_pending_after(host, entry);
    }
}

pub(crate) fn break_block(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> mod_api::Flow {
    // A game-cancelled destroy still queues behind earlier listeners; the
    // bridge never clears a refusal it did not make.
    let pre_cancelled = event.cancelled;
    let acting = acting_break(host);
    // The breaker note comes before everything, the way the canonical
    // bridge orders it: the removal path samples the note, and a note
    // taken here is what lets a later drops computation credit the break.
    if events_interaction_v0::block_experience_heard() {
        if let Some(acting) = &acting {
            events_interaction_v0::note_block_breaker(&acting.dimension, event.pos, events_interaction_v0::BlockBreaker { uuid: acting.player.uuid, name: acting.player.name.clone(), entity: acting.entity, held: acting.held.clone(), creative: acting.creative });
        }
    }
    if !events_interaction_v0::block_break_heard() {
        return mod_api::Flow::Continue;
    }
    let state = host.block_state_string(event.state).and_then(|text| world_api_v1::BlockState::parse(&text).ok());
    let context = break_context(event.pos, state, acting);
    if let Some(player) = &context.player {
        flush_block_breaks(host, player.uuid);
    }
    let allowed = scoped(host, || events_interaction_v0::before_block_break(&context));
    if !allowed {
        events_interaction_v0::clear_block_breaker(&context.dimension, event.pos);
    }
    let actions = context.actions.take();
    if let (Some(player), false) = (&context.player, actions.is_empty()) {
        apply_player_actions(host, player.uuid, actions);
    }
    if allowed {
        for extra in context.extra_breaks.take() {
            events_interaction_v0::queue_extra_break(&context.dimension, extra);
        }
    }
    // Queue the AFTER half only for a break the game will actually run:
    // a vetoed or already-refused destroy never completes, so its entry
    // could only complete against a later, unrelated break at the spot.
    let pending = match (allowed && !pre_cancelled, context.player) {
        (true, Some(player)) if events_interaction_v0::after_block_break_heard() => Some(PendingBreak { pos: event.pos, dimension: context.dimension.clone(), state: context.state, player, equipment: context.equipment.clone(), face: context.face, yaw: context.yaw, pitch: context.pitch, creative: context.creative, may_build: context.may_build, offhand_place_on: context.offhand_place_on.clone(), offhand_place_predicates: context.offhand_place_predicates.clone(), mined_block_entity: context.mined_block_entity.clone() }),
        _ => None,
    };
    if let (Some(pending), Ok(mut waiting)) = (pending, PENDING_BREAKS.lock()) {
        if waiting.len() >= 64 {
            waiting.remove(0);
        }
        waiting.push(pending);
    }
    if !allowed {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// The destroy completed: complete the queued breaks at the spot. The
/// event fires inside the destroy and carries the removed block entity,
/// which becomes the AFTER context's mined_block_entity — the one field
/// the BEFORE context cannot fill at this pin.
pub(crate) fn player_destroyed_block(host: mod_api::HostSide, event: &mut mod_api::PlayerDestroyedBlockEvent) {
    let mod_api::HostSide::Server(host) = host else { return };
    if !events_interaction_v0::after_block_break_heard() {
        return;
    }
    let acting = host.players().acting_player();
    let uuid = acting.map(|player| player.uuid());
    let dimension = acting.and_then(|player| player.entity().level(host)).map(|level| level.dimension_id().to_owned());
    let due: Vec<PendingBreak> = match PENDING_BREAKS.lock() {
        Ok(mut pending) => {
            let (due, rest) = std::mem::take(&mut *pending).into_iter().partition(|entry| entry.pos == event.pos && uuid.map_or(true, |uuid| entry.player.uuid == uuid) && dimension.as_ref().map_or(true, |dimension| entry.dimension == *dimension));
            *pending = rest;
            due
        }
        Err(_) => return,
    };
    for mut entry in due {
        if let Some(compound) = &event.block_entity {
            entry.mined_block_entity = Some(compound_from_tag(compound));
        }
        run_pending_after(host, entry);
    }
}

/// The removal-path experience sample. block_drops fires while the game
/// computes a destroyed block's drops — for player breaks among others —
/// and carries the experience the game settled on; the noted breaker for
/// the spot, taken here, is credited through the pure callback. The drops
/// themselves are never touched.
pub(crate) fn block_drops(_level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> mod_api::Flow {
    if !events_interaction_v0::block_experience_heard() {
        return mod_api::Flow::Continue;
    }
    let dimension = event.dimension.key().id();
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(breaker) = events_interaction_v0::take_block_breaker(dimension, pos) else {
        return mod_api::Flow::Continue;
    };
    if breaker.creative {
        return mod_api::Flow::Continue;
    }
    let context = events_interaction_v0::BlockExperienceContext { pos, dimension: dimension.to_owned(), player: Some(player_api::ServerPlayer { uuid: breaker.uuid, name: breaker.name.clone() }), player_entity: breaker.entity, held: breaker.held, experience: std::cell::Cell::new(event.experience) };
    event.experience = events_interaction_v0::block_experience(&context);
    mod_api::Flow::Continue
}

pub(crate) fn ingredient(event: &mut mod_api::IngredientEvent<'_>) -> Option<mod_api::IngredientDefinition> {
    let data = json_from_compound(&compound_from_tag(event.data));
    let items = recipe_api_v1::ingredient_items(event.kind, &data)?;
    let kind = event.kind.to_owned();
    // The Horizon pair (ingredient + ingredient_test) is one definition here:
    // the candidate items plus a test closing over the kind and its data. A
    // stack the pure test has no opinion on is accepted (it is on the list).
    Some(mod_api::IngredientDefinition::new(items, move |_context, stack| {
        let custom = match stack.stored_component("minecraft:custom_data") {
            Some(mod_api::Tag::Compound(compound)) => Some(Nbt::Compound(compound_from_tag(compound))),
            _ => None,
        };
        let view = recipe_api_v1::StackView { id: stack.item_id(), count: stack.count(), damage: stack.damage().unwrap_or(0), custom_data: custom.as_ref() };
        recipe_api_v1::ingredient_test(&kind, &data, &view).unwrap_or(true)
    }))
}

pub(crate) fn player_destroy_item(event: &mut mod_api::PlayerDestroyItemEvent<'_>) {
    if !player_api::item_break_heard() {
        return;
    }
    // The event names only the hand; armor breaks are not reported in this
    // shape. The player's name comes from the login table (the hook carries
    // no host to ask).
    let Some(slot) = (match event.hand {
        Some(mod_api::Hand::Main) => Some(entity_events_v1::StackSlot::MainHand),
        Some(mod_api::Hand::Off) => Some(entity_events_v1::StackSlot::OffHand),
        None => None,
    }) else {
        return;
    };
    let name = LOGGED_IN.lock().ok().and_then(|players| players.iter().find(|(uuid, _)| *uuid == event.player).map(|(_, name)| name.clone())).unwrap_or_default();
    let broken = player_api::ItemBreak {
        player: player_api::ServerPlayer { uuid: event.player, name },
        item: stack_item_name(event.original),
        slot,
    };
    player_api::item_break(&broken);
}

pub(crate) fn level_tick_pre(event: &mut mod_api::LevelTickPreEvent) {
    lifecycle_events_v1::world_tick(true, event.level.dimension_id());
    // The level's build range, which the Horizon body published here, is
    // published from `chunk_load` in Sunrise: this hook carries no host to
    // measure the level with.
}

pub(crate) fn level_tick_post(event: &mut mod_api::LevelTickPostEvent) {
    lifecycle_events_v1::world_tick(false, event.level.dimension_id());
    // The drop actions damage callbacks queued are handed to the game-side
    // damage-facts module, which pulls them under the inversion (L3/L6); the
    // queue is deliberately not drained here.
}

pub(crate) fn living_knockback(event: &mut mod_api::LivingKnockbackEvent<'_>) -> mod_api::Flow {
    let push = entity_events_v1::KnockbackModification {
        entity: event.entity,
        kind: event.kind.to_owned(),
        attacker: event.attacker,
        attacker_main: event.attacker_main.take().and_then(|view| view.project()).map(|stack| read_stack(&stack)),
        attacker_off: event.attacker_off.take().and_then(|view| view.project()).map(|stack| read_stack(&stack)),
        strength: std::cell::Cell::new(event.strength as f64),
        x: std::cell::Cell::new(event.x),
        z: std::cell::Cell::new(event.z),
        cancel: std::cell::Cell::new(false),
    };
    match entity_events_v1::modify_knockback(&push) {
        Some((strength, x, z)) => {
            event.strength = strength as f32;
            event.x = x;
            event.z = z;
            mod_api::Flow::Continue
        }
        None => mod_api::Flow::Cancel,
    }
}

pub(crate) fn player_fish(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerFishEvent<'_>) -> mod_api::Flow {
    if !events_interaction_v0::fishing_heard() {
        return mod_api::Flow::Continue;
    }
    // The event names no hand: the rod is the main hand's stack (the selected
    // slot), and the context reports the main hand.
    let rod = host.player(event.player).and_then(|player_ref| {
        let slot = player_ref.selected_slot(host)?;
        player_ref.with_inventory(host, |inventory| inventory.get(slot as u32).and_then(|view| view.project()))
    }).flatten();
    let context = events_interaction_v0::FishingContext {
        player: player_api::ServerPlayer { uuid: event.player, name: event.name.to_owned() },
        state: event.state,
        hand: events_interaction_v0::Hand::Main,
        rod: rod.as_ref().map(read_stack),
        cancel: std::cell::Cell::new(false),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    scoped(host, || events_interaction_v0::fishing(&context));
    let actions = context.actions.take();
    if !actions.is_empty() {
        apply_player_actions(host, event.player, actions);
    }
    cancel_if(context.cancel.get())
}

pub(crate) fn register_layer_definitions(event: &mut mod_api::RegisterLayerDefinitionsEvent<'_>) {
    match block_entity_renderer_api_v1::model_layer_definitions() {
        Ok(definitions) => {
            for (id, layer) in definitions {
                event.register(id, move || layer_to_native(&layer));
            }
        }
        Err(error) => eprintln!("pluto_lib: model layer collection rejected: {error}"),
    }
}

/// One command argument as the word the pure matcher expects: text kinds are
/// exact, numbers and booleans render as typed, a player renders as their
/// name and an entity as its id. Selector and position kinds have no single
/// word and render empty (the pure usages are word-shaped).
fn command_argument_text(host: &dyn mod_api::ServerHost, value: &mod_api::CommandArgumentValue) -> String {
    match value {
        mod_api::CommandArgumentValue::String(text) => text.clone(),
        mod_api::CommandArgumentValue::Integer(value) => value.to_string(),
        mod_api::CommandArgumentValue::Long(value) => value.to_string(),
        mod_api::CommandArgumentValue::Number(value) => value.to_string(),
        mod_api::CommandArgumentValue::Boolean(value) => value.to_string(),
        mod_api::CommandArgumentValue::Player(player) => player.name(host).unwrap_or_default().to_string(),
        mod_api::CommandArgumentValue::Entity(entity) => entity.id().to_string(),
        mod_api::CommandArgumentValue::Item(stack) => stack_item_name(stack),
        _ => String::new(),
    }
}

pub(crate) fn register_commands(event: &mut mod_api::RegisterCommandsEvent<'_>) {
    for (usage, level) in command_api_v2::collect() {
        let command = if level == 0 { mod_api::Command::new(&usage) } else { mod_api::Command::op(&usage, level) };
        event.commands.push(command.executes(|host, source, invocation| {
            // The pure handlers are player commands: their context is a
            // player, and their feedback runs through the player scope.
            let mod_api::CommandSource::Player { player, .. } = source else {
                return Err(Box::new(mod_api::Text::literal("pluto_lib: this command is for players")));
            };
            let mut words: Vec<String> = invocation.literals.clone();
            for argument in &invocation.arguments {
                words.push(command_argument_text(host, &argument.value));
            }
            let line = words.join(" ");
            let (uuid, name) = (player.uuid(), player.name(host).unwrap_or_default().to_string());
            if scoped(host, || command_api_v2::execute(uuid, name, &line)) {
                Ok(1)
            } else {
                Err(Box::new(mod_api::Text::literal("pluto_lib: unknown command")))
            }
        }));
    }
}

pub(crate) fn input_key(host: &mut dyn mod_api::ClientHost, event: &mut mod_api::InputKeyEvent<'_>) {
    if !player_api::key_heard() {
        return;
    }
    // The client host names the local player: the press is theirs, as the
    // Horizon body reported its acting player. A press with no local
    // player (a menu screen before a world loads) names none, a value the
    // pure shape also produces when nobody was acting.
    let player = host.local_player().map(|player| player_api::ServerPlayer { uuid: player.uuid(), name: player.name(host).unwrap_or_default().to_string() });
    let press = player_api::KeyPress { player, key: event.key.to_owned(), pressed: !matches!(event.action, mod_api::KeyAction::Release) };
    player_api::key_press(&press);
}

/// The local player's entity number and the stack they are using, if
/// any: (-1, None) when the client names no local player. The stack is
/// read from the hand in use, through the player's own inventory read
/// (the FOV transport's route); a use the reads cannot describe reads
/// as no use at all.
fn local_player_use(host: &dyn mod_api::ClientHost) -> (i32, Option<player_api::StackData>) {
    let Some(player) = host.local_player() else { return (-1, None) };
    let entity = player.entity().id() as i32;
    let using = (|| {
        let living = host.living(player.entity())?;
        let hand = living.used_item_hand(host)?;
        let slot = match hand {
            mod_api::Hand::Main => player.selected_slot(host).and_then(|slot| u32::try_from(slot).ok()),
            mod_api::Hand::Off => Some(40),
        }?;
        let stack = player.with_inventory(host, |view| view.get(slot).and_then(|view| view.project()))??;
        Some(read_stack(&stack))
    })();
    (entity, using)
}

pub(crate) fn movement_input_update(host: &dyn mod_api::ClientHost, event: &mut mod_api::MovementInputUpdateEvent<'_>) {
    // The local player's movement input, after the game read it and before it
    // applies it. The client host names the local player, and their living
    // read names the hand in use, so the input carries the entity and the
    // stack being used, as the Horizon body reported them. The used stack
    // is read from the hand actually in use (the FOV transport's reads):
    // where the pure shape speaks of the main hand it describes the
    // Horizon hook, which named no hand; this host names it.
    let (entity, using) = local_player_use(host);
    let input = entity_events_v1::MovementInput {
        entity,
        forward: std::cell::Cell::new(event.input.move_vector[1]),
        strafe: std::cell::Cell::new(event.input.move_vector[0]),
        jump: std::cell::Cell::new(event.input.key_presses.jump),
        sneak: std::cell::Cell::new(event.input.key_presses.sneak),
        using_item: using.is_some(),
        using,
    };
    entity_events_v1::movement_input(&input);
    event.input.move_vector[1] = input.forward.get();
    event.input.move_vector[0] = input.strafe.get();
    event.input.key_presses.jump = input.jump.get();
    event.input.key_presses.sneak = input.sneak.get();
}

pub(crate) fn compute_fov_modifier(host: &dyn mod_api::ClientHost, event: &mut mod_api::ComputeFovModifierEvent) {
    // The FOV transport: the pure callbacks read the camera player's own
    // state and equipment, as the canonical bridge read them from its
    // event's player facts. The abilities read answers only for the local
    // player on a client, which is the player this hook ordinarily names;
    // for any other player the facts cannot be stated and the game's
    // modifier stands.
    let Some(abilities) = event.player.abilities(host) else { return };
    let living = host.living(event.player.entity());
    // The movement speed attribute, as the game reports it; the
    // attribute's own base value when the read cannot be had.
    let movement_speed = living.and_then(|living| living.attribute_value(host, "minecraft:movement_speed")).unwrap_or(0.1);
    // The equipment the callbacks read, hands and armor alike: a slot
    // that holds no stack, or a stack PlutoLib cannot name, is absent
    // from the facts. On a client the inventory read answers for the
    // local player only, as the abilities read does.
    let mut held: Vec<(FovSlot, ItemSlot)> = Vec::new();
    event.player.with_inventory(host, |view| {
        let mut take = |slot: u32, fov_slot: FovSlot| {
            if let Some(stack) = view.get(slot).and_then(|view| view.project()).and_then(|stack| slot_of(&stack)) {
                held.push((fov_slot, stack));
            }
        };
        take(36, FovSlot::Feet);
        take(37, FovSlot::Legs);
        take(38, FovSlot::Chest);
        take(39, FovSlot::Head);
        take(40, FovSlot::OffHand);
        if let Some(selected) = event.player.selected_slot(host).and_then(|slot| u32::try_from(slot).ok()) {
            take(selected, FovSlot::MainHand);
        }
    });
    let stacks: Vec<FovStack<'_>> = held.iter().map(|(slot, stack)| FovStack { slot: *slot, stack }).collect();
    // How many ticks the item in use has been held: the host states the
    // ticks left of the use, so the count is the used stack's use
    // duration less that remainder. A use the host cannot describe
    // reads as no use at all.
    let using_ticks = living.and_then(|living| {
        let hand = living.used_item_hand(host)?;
        let remaining = living.item_use_remaining(host)?;
        let slot = match hand {
            mod_api::Hand::Main => event.player.selected_slot(host).and_then(|slot| u32::try_from(slot).ok()),
            mod_api::Hand::Off => Some(40),
        }?;
        let stack = event.player.with_inventory(host, |view| view.get(slot).and_then(|view| view.project()))??;
        let duration = mod_api::ItemResource::of(&stack).use_duration(host)?;
        Some(duration.saturating_sub(remaining))
    });
    let facts = fov_api_v1::FovFacts {
        base: event.raw,
        flying: abilities.flying,
        walking_speed: abilities.walk_speed,
        movement_speed,
        stacks: &stacks,
        using_ticks,
        keybind_zoom: fov_api_v1::keybind_zoom(),
    };
    if let Some(factor) = fov_api_v1::fov_multiplier(&facts) {
        event.modifier *= factor;
    }
}

pub(crate) fn client_player_logging_in(host: &mut dyn mod_api::ClientHost) {
    // The join callback runs under the client scope, so a consumer can send
    // its first payload from inside it (the other client host adapters are
    // still L6's).
    client_scoped(host, || networking_api_v1::client_joined());
    // A session starts: fill the settings mirror with the values the
    // client's store persisted, and publish any writes mods queued before
    // a host was lent.
    seed_settings(|key| host.setting(key).ok());
    publish_pending(|key, value| host.set_setting(key, value).is_ok());
}

/// A play packet from the server reached the client: a custom payload goes to
/// the pure client receivers. The dispatch runs under the client scope so a
/// receiver can answer with a send of its own; every other packet type is the
/// game's alone and is not PlutoLib's to route.
pub(crate) fn client_packet(host: &mut dyn mod_api::ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
    let Some(payload) = event.packet.custom_payload else { return; };
    let channel = payload.channel;
    let data = payload.data;
    client_scoped(host, || networking_api_v1::from_server(channel, data));
}

pub(crate) fn client_tick_post(host: &mut dyn mod_api::ClientHost, _event: &mut mod_api::ClientTickPostEvent) {
    // Publishes the writes mods queued through `Settings::set` on the
    // client side; the queue is empty on almost every tick.
    publish_pending(|key, value| host.set_setting(key, value).is_ok());
}

pub(crate) fn client_setup() {
    // The Horizon client-start body also refreshed the item prototypes from
    // the game's registry; that registry read has no mod_api counterpart.
    // The pure half — the resource reload listeners — runs here as on reload.
    resource_loader_v0::client_resources_reloaded();
}

/// The block whose menu a screen event names, when that menu is a mod menu
/// with a window: every container screen reports the id `inventory` and is
/// told apart by its menu alone.
fn menu_block(screen: &mod_api::ScreenView<'_>) -> Option<String> {
    if screen.id != "inventory" {
        return None;
    }
    block_entity_api_v1::block_of_menu(screen.menu?)
}

/// The pure handler key a screen event's menu dispatches under: the owning
/// block for a block entity's menu, and the menu id itself for an item menu
/// (the key `declared_menus` registers its factory and Part under). The
/// screen hooks gated on [`menu_block`] alone, so an item menu's window
/// never heard its key presses, typed characters or wheel rolls.
fn menu_handler_key(screen: &mod_api::ScreenView<'_>) -> Option<String> {
    if let Some(block) = menu_block(screen) {
        return Some(block);
    }
    if screen.id != "inventory" {
        return None;
    }
    let menu = screen.menu?;
    if screen_handler_api_v1::ScreenHandlerRegistry::get(menu).is_some() && block_entity_api_v1::block_of_menu(menu).is_none() {
        return Some(menu.to_owned());
    }
    None
}

/// Whether a screen is this mod's own book screen (the view itself names the
/// owning mod in Sunrise, where the Horizon body asked the host).
fn book_screen_is_ours(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.id == "mod" && screen.mod_screen == Some(PLUTO_MOD_ID)
}

/// A screen event's cursor position from its window's top left (the event's
/// `rect` is the container panel itself, so this is the same space the draw
/// callback draws in).
fn screen_at(screen: &mod_api::ScreenView<'_>) -> [f32; 2] {
    [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]]
}

pub(crate) fn screen_key_pressed_pre(event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
    // A mod menu with a text field hears key presses (backspace, enter, ...)
    // while open.
    if let Some(block) = menu_handler_key(event.screen) {
        return if screen_handler_api_v1::has_text_input(&block) && screen_handler_api_v1::key_pressed(&block, &event.key.to_ascii_lowercase()) {
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        };
    }
    if !book_screen_is_ours(event.screen) {
        return mod_api::Flow::Continue;
    }
    let Some((book, mut view)) = open_book_view() else { return mod_api::Flow::Continue };
    let key = event.key.to_ascii_lowercase();
    let turned = match key.as_str() {
        "arrowright" | "right" | "pagedown" | "space" => view.next_page(&book),
        "arrowleft" | "left" | "pageup" => view.prev_page(&book),
        "home" => {
            let moved = view.page != 0;
            view.page = 0;
            moved
        }
        "end" => {
            let last = book.page_count().saturating_sub(1);
            let moved = view.page != last;
            view.page = last;
            moved
        }
        _ => return mod_api::Flow::Continue,
    };
    if turned {
        set_book_view(view);
    }
    mod_api::Flow::Cancel
}

pub(crate) fn screen_char_typed_pre(event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
    // A mod menu with a text field hears the typed characters while it is open.
    if let Some(block) = menu_handler_key(event.screen) {
        return if screen_handler_api_v1::has_text_input(&block) && screen_handler_api_v1::char_typed(&block, event.c) {
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        };
    }
    mod_api::Flow::Continue
}

pub(crate) fn screen_mouse_button_pressed_pre(event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
    if event.button != 0 || !book_screen_is_ours(event.screen) {
        return mod_api::Flow::Continue;
    }
    let Some((book, mut view)) = open_book_view() else { return mod_api::Flow::Continue };
    let turned = match book_api_v1::book_click(&book, &view, event.screen.rect, event.screen.mouse) {
        book_api_v1::BookClick::NextPage => view.next_page(&book),
        book_api_v1::BookClick::PrevPage => view.prev_page(&book),
        book_api_v1::BookClick::Section(section) => view.goto_section(&book, section),
        book_api_v1::BookClick::Page(page) => {
            let moved = page < book.page_count() && view.page != page;
            if moved {
                view.page = page;
            }
            moved
        }
        book_api_v1::BookClick::None => return mod_api::Flow::Continue,
    };
    if turned {
        set_book_view(view);
    }
    mod_api::Flow::Cancel
}

pub(crate) fn screen_mouse_scrolled_pre(event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
    // A mod menu that hears the wheel gets the roll first, over its own
    // scrolling state.
    if let Some(block) = menu_handler_key(event.screen) {
        if screen_handler_api_v1::has_scroll(&block) && screen_handler_api_v1::scroll(&block, screen_at(event.screen), [event.scroll[0] as f32, event.scroll[1] as f32]) {
            return mod_api::Flow::Cancel;
        }
        return mod_api::Flow::Continue;
    }
    if !book_screen_is_ours(event.screen) {
        return mod_api::Flow::Continue;
    }
    let Some((book, mut view)) = open_book_view() else { return mod_api::Flow::Continue };
    // A negative vertical (the wheel rolled down) turns forward, a positive
    // one back.
    let turned = if event.scroll[1] < 0.0 {
        view.next_page(&book)
    } else if event.scroll[1] > 0.0 {
        view.prev_page(&book)
    } else {
        false
    };
    if turned {
        set_book_view(view);
    }
    mod_api::Flow::Cancel
}

pub(crate) fn screen_closing(event: &mut mod_api::ScreenClosingEvent<'_>) {
    // A closing container screen forgets the client's view of its menu's
    // state, so a later menu of the same block never draws with the earlier
    // one's items.
    if let Some(block) = menu_handler_key(event.screen) {
        screen_handler_api_v1::forget_menu_state(&block);
    }
    if event.screen.id != "mod" {
        return;
    }
    // The reader closed the book (Escape, or the game moved on): forget where
    // they were. While the screen closes the game may already report no mod
    // screen, so a held view with no other owner named is treated as ours.
    if event.screen.mod_screen.is_none() || event.screen.mod_screen == Some(PLUTO_MOD_ID) {
        if let Ok(mut view) = BOOK_VIEW.lock() {
            *view = None;
        }
    }
}

pub(crate) fn player_logged_in(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
    let (uuid, name) = (event.player, event.name.to_string());
    remember_player(uuid, &name, true);
    // A session starts on this side too: fill the settings mirror with the
    // values the server's store persisted.
    seed_settings(|key| host.setting(key).ok());
    scoped(host, || networking_api_v1::player_joined(uuid, name));
}

pub(crate) fn player_logged_out(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerLoggedOutEvent<'_>) {
    let (uuid, name) = (event.player, event.name.to_string());
    remember_player(uuid, &name, false);
    entity_events_v1::forget_armor(uuid);
    entity_events_v1::forget_aim(uuid);
    entity_events_v1::forget_attack_ticks(uuid);
    // The base values are saved with the player, so what the armor added is taken off before they go (best effort: the host may no longer reach them).
    let living = host.player(uuid).and_then(|player| host.living(player.entity()));
    if let Some(living) = living {
        for (attribute, held) in entity_events_v1::forget_attributes(uuid) {
            if let Some(base) = living.attribute_base(host, &attribute) {
                living.set_attribute_base(host, &attribute, base - held);
            }
        }
        // A folded multiply-total payload is unfolded after the additions are taken off: the additions sat on top of the folded base,
        // so what is left is the folded base itself, which divides back to the plain base.
        for (attribute, factor) in entity_events_v1::forget_multiply_factors(uuid) {
            if factor != 1.0 {
                if let Some(base) = living.attribute_base(host, &attribute) {
                    living.set_attribute_base(host, &attribute, base / factor);
                }
            }
        }
    }
    scoped(host, || networking_api_v1::player_left(uuid, name));
}

pub(crate) fn server_about_to_start(event: &mut mod_api::ServerAboutToStartEvent) {
    lifecycle_events_v1::server_starting(event.dedicated);
}

pub(crate) fn server_stopping(event: &mut mod_api::ServerStoppingEvent) {
    lifecycle_events_v1::server_stopping(event.dedicated);
}

pub(crate) fn server_tick(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
    if matches!(event.phase, mod_api::ServerTickPhase::ServerTickStart { .. }) {
        // Publishes the writes mods queued through `Settings::set` on the
        // server side; the queue is empty on almost every tick.
        publish_pending(|key, value| host.set_setting(key, value).is_ok());
    }
    scoped(host, || match event.phase {
        mod_api::ServerTickPhase::ServerTickStart { .. } => {
            crate::pure::i18n_api::poll_language();
            lifecycle_events_v1::server_tick(true)
        }
        mod_api::ServerTickPhase::ServerTickEnd { .. } => lifecycle_events_v1::server_tick(false),
        #[allow(unreachable_patterns)]
        _ => {}
    });
}

pub(crate) fn chunk_load(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::ChunkLoadEvent<'_>) {
    // The level-tick hook carries no host in Sunrise, so the level's build
    // range is published here, on a host-carrying hook of the same level, for
    // the readers that run outside a world callback.
    if let Some(level) = host.level(event.dimension) {
        if let Some((min, max)) = level.height(host) {
            world_api_v1::publish_level_height(event.dimension, [min, max]);
        }
    }
    lifecycle_events_v1::chunk_loaded(event.dimension, event.chunk, event.new);
}

pub(crate) fn chunk_unload(event: &mut mod_api::ChunkUnloadEvent<'_>) {
    lifecycle_events_v1::chunk_unloaded(event.dimension, event.chunk);
}

pub(crate) fn fluid_passage(host: &dyn mod_api::LevelHost, event: &mut mod_api::FluidPassageEvent<'_>) {
    // The game asks only after its own shape-based answer allowed the step, and `passes`
    // arrives true: a registered behaviour can only close the passage, never open a wall.
    // The entered block's behaviour answers; no predicate leaves the game's answer alone.
    if !event.passes {
        return;
    }
    let Some(to_state) = host.state_string(event.to_state).and_then(|text| world_api_v1::BlockState::parse(&text).ok()) else {
        return;
    };
    let Some(from_state) = host.state_string(event.from_state).and_then(|text| world_api_v1::BlockState::parse(&text).ok()) else {
        return;
    };
    let context = block_api_v1::FluidPassageContext {
        fluid: event.fluid,
        from: [event.from.x, event.from.y, event.from.z],
        from_state,
        direction: pure_face(event.direction),
        to: [event.to.x, event.to.y, event.to.z],
        to_state,
    };
    if block_api_v1::fluid_passage(&context) == Some(false) {
        event.passes = false;
    }
}

pub(crate) fn entity_join_level(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityJoinLevelEvent<'_>) -> mod_api::Flow {
    let id = event.subject.id();
    scoped(host, || entity_events_v1::entity_loaded(id, event.kind, event.dimension));
    mod_api::Flow::Continue
}

pub(crate) fn entity_leave_level(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityLeaveLevelEvent<'_>) {
    // The climb-access forget the Horizon bridge called here is a woven module's own state;
    // under the inverted bridge that module clears it itself (see the disposition table).
    scoped(host, || entity_events_v1::entity_unloaded(event.entity, event.kind, event.dimension));
}

pub(crate) fn attack_entity(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::AttackEntityEvent<'_>) -> mod_api::Flow {
    // The hook names the acting player only through the host's acting
    // player (the hook's own doc); the pure attack event starts with
    // that player's held stack, as its contract asks.
    let held = host
        .players()
        .acting_player()
        .and_then(|player| host.living(player.entity()))
        .and_then(|living| living.with_equipment(host, mod_api::EquipmentSlot::MainHand, |view| view.project()).flatten())
        .filter(|stack| stack.count() > 0)
        .map(|stack| read_stack(&stack));
    entity_events_v1::attack_started(event.entity, held);
    cancel_if(events_interaction_v0::attack_entity(event.entity, event.kind, event.pos))
}


pub(crate) fn right_click_block(event: &mut mod_api::RightClickBlockEvent<'_>) -> mod_api::Flow {
    cancel_if(events_interaction_v0::use_block(event.click.pos, event.click.hit.face))
}

/// The hook-flow answer for a handled interaction: cancel when a PlutoLib callback claimed it.
pub(crate) fn cancel_if(handled: bool) -> mod_api::Flow {
    if handled { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

pub(crate) fn loot_table_load(event: &mut mod_api::LootTableLoadEvent<'_>) {
    // The event carries the SDK's serde_json identity; the pure loot
    // registry works on this crate's own serde_json identity. SDK crate
    // identities are not interchangeable, so convert across the bridge
    // (same serde_json version; a JSON round-trip is lossless here).
    let own: serde_json::Value =
        serde_json::from_str(&event.table.to_string()).unwrap_or(serde_json::Value::Null);
    let edited = loot_api_v2::modify(event.id, own);
    if let Ok(sdk) =
        mod_api::serde_json::from_str::<mod_api::serde_json::Value>(&edited.to_string())
    {
        *event.table = sdk;
    }
}




pub(crate) fn client_resources_reloaded() {
    // The prototype refresh the Horizon bridge ran here read the host's resource registries;
    // in Sunrise that refresh belongs to the client reload listeners (add_client_reload_listeners).
    resource_loader_v0::client_resources_reloaded();
}



// ---- L3b: the entity-by-id reader, the entity scope, and the adapters ----
// ---- for the spawn / damage / interaction hooks that name entities by id ----

/// A pure stack as a native stack (the `give_stack` conversion, shared).
fn native_stack(data: &player_api::StackData) -> Option<ItemStack> {
    let key = mod_api::__private::item_key(&data.item)?;
    let mut native = ItemStack::new(key, data.count.max(1))?;
    let mut slot = ItemSlot::new(Identifier::parse(&data.item).ok()?, data.count);
    slot.damage = data.damage;
    slot.max_damage = data.max_damage;
    slot.custom_data = data.custom_data.clone();
    slot.custom_model_data = data.custom_model_data.clone();
    slot.enchantments = Some(data.enchantments.clone());
    write_slot(&mut native, &slot);
    Some(native)
}

/// The type id of an entity, through its kind key's canonical name.
fn entity_kind_id(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> Option<Identifier> {
    let key = entity.kind(host)?;
    let name = mod_api::__private::entity_type_key_id(key)?;
    Identifier::parse(name.as_str()).ok()
}

/// The effects a living entity carries, as (id, amplifier, ticks left): the
/// entity-by-id reader the experience drop and the projectile impact read
/// through (`Host::entity` resolves the id an event carries, in place).
pub(crate) fn entity_effects(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> Vec<(String, i32, i32)> {
    let Some(living) = host.living(entity) else { return Vec::new() };
    let mut found = Vec::new();
    let _ = living.visit_effects(host, &mut |effect| {
        found.push(effect);
        core::ops::ControlFlow::Continue(())
    });
    found
        .into_iter()
        .map(|effect| {
            (
                mod_api::__private::effect_key_id(effect.id).unwrap_or_default().to_owned(),
                effect.amplifier,
                effect.duration,
            )
        })
        .collect()
}

/// Runs `f` with the player, world, book and entity scopes all open over the
/// host: the entity scope is what the pure entity events (ticks, generic
/// interactions, impacts) read and write through while their callbacks run.
pub(crate) fn scoped_entities<R>(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    f: impl FnOnce() -> R,
) -> R {
    let mut handle = ServerHandle::new(&mut *host);
    scoped(&mut *host, || {
        entity_api_v1::with_entities(
            &mut HostEntities { host: handle, dimension: dimension.to_owned() },
            f,
        )
    })
}

impl EntityOps for HostEntities {
    fn entities_in(&mut self, min: [f64; 3], max: [f64; 3]) -> Vec<entity_api_v1::WorldEntity> {
        let host = self.host.get();
        let Some(level) = host.level(&self.dimension) else { return Vec::new() };
        let mut refs = Vec::new();
        let _ = level.visit_entities_in(host, min, max, &mut |entity| {
            refs.push(entity);
            core::ops::ControlFlow::Continue(())
        });
        let mut found = Vec::new();
        for entity in refs {
            let Some(kind) = entity_kind_id(host, entity) else { continue };
            if let Some(item) = host.item_entity(entity) {
                let stack = item.with_stack(host, |view| view.project()).flatten();
                found.push(entity_api_v1::WorldEntity {
                    id: u64::from(entity.id()),
                    kind,
                    item: stack.and_then(|stack| slot_of(&stack)),
                    living: None,
                });
                continue;
            }
            if host.living(entity).is_some() {
                let effects = entity_effects(host, entity);
                found.push(entity_api_v1::WorldEntity {
                    id: u64::from(entity.id()),
                    kind,
                    item: None,
                    living: Some(entity_api_v1::LivingFacts {
                        fire_immune: entity.fire_immune(host).unwrap_or(false),
                        invulnerable: entity.permanently_invulnerable(host).unwrap_or(false),
                        fire_resistant: effects.iter().any(|(id, _, _)| is_fire_resistance(id)),
                    }),
                });
            }
        }
        found
    }

    fn discard(&mut self, id: u64) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.discard(host)
    }

    fn set_item(&mut self, id: u64, stack: &ItemSlot) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        let Some(item) = host.item_entity(entity) else { return false };
        let data = player_api::StackData {
            item: stack.item.to_string(),
            count: stack.count,
            damage: stack.damage,
            max_damage: stack.max_damage,
            custom_data: stack.custom_data.clone(),
            custom_model_data: stack.custom_model_data.clone(),
            enchantments: stack.enchantments.clone().unwrap_or_default(),
        };
        let Some(native) = native_stack(&data) else { return false };
        item.set_stack(host, Some(native)).unwrap_or(false)
    }

    fn hurt(&mut self, id: u64, amount: f32, damage_type: &str) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.hurt(host, damage_type, amount, None, None).unwrap_or(false)
    }

    fn position_of(&mut self, id: u64) -> Option<[f64; 3]> {
        let host = self.host.get();
        host.entity(u32::try_from(id).ok()?).and_then(|entity| entity.position(host))
    }

    fn effects_of(&mut self, id: u64) -> Vec<(String, i32, i32)> {
        let host = self.host.get();
        let Some(entity) = u32::try_from(id).ok().and_then(|id| host.entity(id)) else { return Vec::new() };
        entity_effects(host, entity)
    }

    fn velocity_of(&mut self, id: u64) -> Option<[f64; 3]> {
        let host = self.host.get();
        host.entity(u32::try_from(id).ok()?).and_then(|entity| entity.delta_movement(host))
    }

    fn bounds_of(&mut self, id: u64) -> Option<[[f64; 3]; 2]> {
        let host = self.host.get();
        host.entity(u32::try_from(id).ok()?).and_then(|entity| entity.bounding_box(host))
    }

    fn bounding_box_of(&mut self, id: u64) -> Option<[[f64; 3]; 2]> {
        self.bounds_of(id)
    }

    fn set_velocity(&mut self, id: u64, velocity: [f64; 3]) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.set_delta_movement(host, velocity).is_ok()
    }

    fn teleport(&mut self, id: u64, pos: [f64; 3]) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.teleport_to(host, pos, None)
    }

    fn passengers_of(&mut self, vehicle: u64) -> Vec<u64> {
        let host = self.host.get();
        let Some(entity) = u32::try_from(vehicle).ok().and_then(|id| host.entity(id)) else { return Vec::new() };
        let mut found = Vec::new();
        let _ = entity.visit_passengers(host, &mut |passenger| {
            found.push(u64::from(passenger.id()));
            core::ops::ControlFlow::Continue(())
        });
        found
    }

    fn vehicle_of(&mut self, passenger: u64) -> Option<u64> {
        let host = self.host.get();
        host.entity(u32::try_from(passenger).ok()?)
            .and_then(|entity| entity.vehicle(host))
            .map(|vehicle| u64::from(vehicle.id()))
    }

    fn start_riding(&mut self, passenger: u64, vehicle: u64) -> bool {
        let host = self.host.get();
        let (Ok(passenger), Ok(vehicle)) = (u32::try_from(passenger), u32::try_from(vehicle)) else { return false };
        let (Some(passenger), Some(vehicle)) = (host.entity(passenger), host.entity(vehicle)) else { return false };
        passenger.start_riding(host, vehicle, false).is_ok()
    }

    fn stop_riding(&mut self, passenger: u64) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(passenger) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.stop_riding(host)
    }

    fn id_of_uuid(&mut self, uuid: u128) -> Option<u64> {
        let host = self.host.get();
        host.player(uuid).map(|player| u64::from(player.entity().id()))
    }

    fn kind_of(&mut self, id: u64) -> Option<Identifier> {
        let host = self.host.get();
        let entity = host.entity(u32::try_from(id).ok()?)?;
        entity_kind_id(host, entity)
    }

    fn knockback(&mut self, id: u64, strength: f64, x: f64, z: f64) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        let Some(living) = host.living(entity) else { return false };
        living.knockback(host, strength, [x, z])
    }

    fn push(&mut self, id: u64, delta: [f64; 3]) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        entity.push(host, delta).is_ok()
    }

    fn leave_ground(&mut self, id: u64) -> bool {
        // No host call lifts a player, starts a spin or ignites a creeper:
        // the request rides the shared crate's queue to the game's entity
        // drain, which applies it at the head of its rider
        // synchronisation through the game's own paths
        // (pluto-entity-push-access / pluto-entity-ignite-access). The
        // answer is the queue's: taken, not yet applied.
        let Some(entity) = self.push_target(id) else { return false };
        pluto_api::entity_requests::request_leave_ground(&self.dimension, entity)
    }

    fn spin_attack(&mut self, id: u64) -> bool {
        let Some(entity) = self.push_target(id) else { return false };
        pluto_api::entity_requests::request_spin_attack(&self.dimension, entity)
    }

    fn ignite_creeper(&mut self, id: u64) -> bool {
        let Some(entity) = self.push_target(id) else { return false };
        pluto_api::entity_requests::request_ignite_creeper(&self.dimension, entity)
    }

    fn add_effect(&mut self, id: u64, effect: &str, duration: i32, amplifier: u8) -> bool {
        let host = self.host.get();
        let Ok(id) = u32::try_from(id) else { return false };
        let Some(entity) = host.entity(id) else { return false };
        let Some(living) = host.living(entity) else { return false };
        let Some(key) = mod_api::__private::effect_key(effect) else { return false };
        living.add_effect(host, &mod_api::ActiveEffect::new(key, duration, i32::from(amplifier), false, true, true))
    }
}

/// The fancy armor stands' tick pass (the `pluto-hanging-stand-tick-head`
/// replacement, with its after-pass): a stand with a registered variant is
/// fire immune at the class level, so its fire ticks are cleared before its
/// tick and again after it, and the clear stand's invisibility follows its
/// equipment. Runs per stand from the entity tick events, which is the same
/// set the woven pass walked in the game's stand list.
fn fancy_stand_tick(host: &mut dyn mod_api::ServerHost, entity: u32, kind: &str, after: bool) {
    if kind != "minecraft:armor_stand" {
        return;
    }
    let Some(entity_ref) = host.entity(entity) else { return };
    let Some(nbt) = entity_ref.nbt(host) else { return };
    let nbt = compound_from_tag(&nbt);
    let variant = match nbt.get("Variant") {
        Some(Nbt::Int(value)) => *value,
        Some(Nbt::Byte(value)) => i32::from(*value),
        _ => return,
    };
    let Some(facts) = HangingRegistry::stand_for_variant(variant) else { return };
    let _ = entity_ref.clear_fire(host);
    if after {
        let equipped = host.living(entity_ref).is_some_and(|living| {
            mod_api::EquipmentSlot::ALL.iter().any(|slot| {
                living.with_equipment(host, *slot, |view| view.project()).is_some()
            })
        });
        let _ = entity_ref.set_invisible(host, facts.hidden(equipped));
    }
}

pub(crate) fn entity_tick_pre(host: mod_api::HostSide, event: &mut mod_api::EntityTickPreEvent<'_>) -> mod_api::Flow {
    let mod_api::HostSide::Server(host) = host else { return mod_api::Flow::Continue };
    fancy_stand_tick(host, event.entity, event.kind, false);
    if !entity_events_v1::entity_tick_heard() {
        return mod_api::Flow::Continue;
    }
    let info = entity_events_v1::EntityInfo { id: event.entity, kind: event.kind.to_owned(), dimension: event.dimension.to_owned() };
    let allowed = scoped_entities(host, event.dimension, || entity_events_v1::entity_tick_before(&info));
    if !allowed {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// Whether a mob at `feet` is on a climbable block, as the tick report
/// shapes it: a climbing kind (the spiders) reads its own climbing flag
/// instead of the block; kinds that never climb read false; any other
/// kind reads the block rule the player's report uses (the climbable
/// tag, or an open trapdoor over a ladder facing the same way), and a
/// gliding mob passing a block it can glide through never counts.
fn mob_on_climbable(host: &dyn mod_api::Host, level: mod_api::LevelRef, kind: &str, feet: [i32; 3], climbing: bool, gliding: bool) -> bool {
    if matches!(kind, "minecraft:spider" | "minecraft:cave_spider") {
        return climbing;
    }
    if matches!(kind, "minecraft:horse" | "minecraft:donkey" | "minecraft:mule" | "minecraft:skeleton_horse" | "minecraft:zombie_horse" | "minecraft:llama" | "minecraft:trader_llama" | "minecraft:camel" | "minecraft:camel_husk" | "minecraft:ghast" | "minecraft:phantom" | "minecraft:happy_ghast") {
        return false;
    }
    player_on_climbable(host, level, feet, gliding)
}

/// A mob's tick report for the entity the tick event names, or None when
/// it is not a living entity the host can reach. Every piece the mob
/// wears and holds is reported (a mob's attribute values are worked out
/// from this report alone), and its effects arrive in the (id,
/// amplifier, ticks left) order a tick report uses, as `entity_effects`
/// reads them.
fn build_mob_tick(host: &mut dyn mod_api::ServerHost, entity_id: u32, kind: &str, dimension: &str) -> Option<entity_events_v1::MobTick> {
    let entity = host.entity(entity_id)?;
    let living = host.living(entity)?;
    let position = entity.position(host).unwrap_or([0.0; 3]);
    let feet = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
    let mut armor = Vec::new();
    for (name, slot) in [("feet", mod_api::EquipmentSlot::Feet), ("legs", mod_api::EquipmentSlot::Legs), ("chest", mod_api::EquipmentSlot::Chest), ("head", mod_api::EquipmentSlot::Head)] {
        let Some(stack) = living.with_equipment(host, slot, |view| view.project()).flatten() else { continue };
        let data = read_stack(&stack);
        if data.count > 0 {
            armor.push((name.to_string(), data));
        }
    }
    let mut hands = Vec::new();
    for (name, hand) in [("mainhand", mod_api::Hand::Main), ("offhand", mod_api::Hand::Off)] {
        let Some(stack) = living.with_hand_item(host, hand, |view| view.project()).flatten() else { continue };
        let data = read_stack(&stack);
        if data.count > 0 {
            hands.push((name.to_string(), data));
        }
    }
    let climbing = living.is_climbing(host).unwrap_or(false);
    let gliding = entity.pose(host) == Some("FALL_FLYING");
    let on_climbable = entity.level(host).is_some_and(|level| mob_on_climbable(host, level, kind, feet, climbing, gliding));
    Some(entity_events_v1::MobTick {
        entity: entity_id as i32,
        kind: kind.to_owned(),
        dimension: dimension.to_owned(),
        position,
        velocity: entity.delta_movement(host).unwrap_or([0.0; 3]),
        on_ground: entity.on_ground(host).unwrap_or(false),
        in_water: entity.is_in_water(host).unwrap_or(false),
        on_climbable,
        climbing,
        gliding,
        armor,
        hands,
        effects: entity_effects(host, entity),
    })
}

pub(crate) fn entity_tick_post(host: mod_api::HostSide, event: &mut mod_api::EntityTickPostEvent<'_>) {
    let mod_api::HostSide::Server(host) = host else { return };
    drain_effect_grants(host);
    drain_hit_actions(host);
    fancy_stand_tick(host, event.entity, event.kind, true);
    // A mob's own tick report, from the same post-tick telling: the pure
    // family hears it only for mobs (a player's tick is its own event),
    // and only when a callback listens.
    if entity_events_v1::mob_tick_heard() && event.kind != "minecraft:player" {
        if let Some(tick) = build_mob_tick(host, event.entity, event.kind, event.dimension) {
            scoped_entities(host, event.dimension, || entity_events_v1::mob_tick(&tick));
        }
    }
    if !entity_events_v1::entity_tick_heard() {
        return;
    }
    let info = entity_events_v1::EntityInfo { id: event.entity, kind: event.kind.to_owned(), dimension: event.dimension.to_owned() };
    scoped_entities(host, event.dimension, || entity_events_v1::entity_tick_after(&info));
}

/// One property of a canonical block state string
/// (`minecraft:oak_stairs[facing=east,...]`), split the way the part canvas
/// splits it (parts::parse_state_text), for the one property asked for.
fn state_text_property(text: &str, name: &str) -> Option<String> {
    let (_, rest) = text.split_once('[')?;
    rest.trim_end_matches(']')
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

/// The state text the host reports for the block at `pos` in `level`.
fn state_text_at(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block_state(host, pos).and_then(|state| host.block_state_string(state))
}

/// The id of the block at `pos` in `level`; a block the registry cannot name
/// reads as the empty string, which no water or tag check matches.
fn block_id_at(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .and_then(|key| mod_api::__private::block_key_id(key))
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// Whether the block at `pos` holds water, as the tick reports read it: the
/// pure `holds_water` over the block's id and its `waterlogged` property.
fn holds_water_at(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    let waterlogged = state_text_at(host, level, pos)
        .and_then(|text| state_text_property(&text, "waterlogged"));
    entity_events_v1::holds_water(&block_id_at(host, level, pos), waterlogged.as_deref() == Some("true"))
}

/// Whether the named block is in the named block tag, through the host's tag
/// registry (the HostWorld::block_in_tag pattern).
fn block_name_in_tag(host: &dyn mod_api::Host, block: &str, tag: &str) -> bool {
    let Some(block) = mod_api::__private::block_key(block) else { return false };
    let Some(tag_id) = mod_api::Identifier::parse_namespaced(tag) else { return false };
    let Some(tag) = mod_api::__private::tag_key(&tag_id) else { return false };
    host.tags().block_in_tag(block, tag.typed::<mod_api::BlockKey>()).unwrap_or(false)
}

/// Whether a player standing at `feet` is on a climbable block: the canonical
/// `entity_on_climbable` with kind `minecraft:player` and climbing=false —
/// the block at their feet is in `#minecraft:climbable`, or an open trapdoor
/// over a ladder facing the same way; a gliding player passing a block it can
/// glide through never counts. (The spectator exclusion is the caller's: the
/// pure report says a spectator never counts.)
fn player_on_climbable(host: &dyn mod_api::Host, level: mod_api::LevelRef, feet: [i32; 3], gliding: bool) -> bool {
    let block = block_id_at(host, level, feet);
    if gliding && block_name_in_tag(host, &block, "minecraft:can_glide_through") {
        return false;
    }
    if block_name_in_tag(host, &block, "minecraft:climbable") {
        return true;
    }
    let below = [feet[0], feet[1] - 1, feet[2]];
    let feet_text = state_text_at(host, level, feet);
    let below_text = state_text_at(host, level, below);
    let property = |text: &Option<String>, name: &str| text.as_ref().and_then(|text| state_text_property(text, name));
    block.rsplit(':').next().is_some_and(|name| name.ends_with("trapdoor"))
        && property(&feet_text, "open").as_deref() == Some("true")
        && block_id_at(host, level, below) == "minecraft:ladder"
        && property(&feet_text, "facing") == property(&below_text, "facing")
}

/// The block light and sky light at `pos`, each clamped to the 0..=15 the
/// pure reports carry; a level that does not answer reads 0.
fn light_at(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: [i32; 3]) -> (u8, u8) {
    let block = level.brightness(host, mod_api::LightLayer::Block, pos).unwrap_or(0).clamp(0, 15) as u8;
    let sky = level.brightness(host, mod_api::LightLayer::Sky, pos).unwrap_or(0).clamp(0, 15) as u8;
    (block, sky)
}

/// The look direction for a (yaw, pitch) pair in degrees: the canonical
/// formula, a unit vector where a shot from the player would go.
fn look_of(rotation: Option<[f32; 2]>) -> [f64; 3] {
    let [yaw, pitch] = rotation.unwrap_or([0.0, 0.0]);
    let yaw = f64::from(yaw).to_radians();
    let pitch = f64::from(pitch).to_radians();
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The state of a ticking player, for the damage events of a hit on them:
/// the canonical `player_entity_state` recipe (its surroundings included)
/// over the reads the pin lends. `slots` is the tick's own equipment read —
/// (name, stack) for the six slots in mainhand, offhand, head, chest, legs,
/// feet order, None where the slot is empty. A read the game does not answer
/// stays at its `EntityState::default()` value, the `causing_state`
/// precedent for partial states.
fn ticking_player_state(
    host: &dyn mod_api::Host,
    entity: mod_api::EntityRef,
    living: Option<mod_api::LivingRef>,
    level: Option<mod_api::LevelRef>,
    position: [f64; 3],
    effects: &[(String, i32, i32)],
    slots: &[(&str, Option<player_api::StackData>)],
) -> entity_events_v1::EntityState {
    let worn_count = ["feet", "legs", "chest", "head"]
        .iter()
        .filter(|name| slots.iter().any(|(slot, stack)| slot == *name && stack.is_some()))
        .count();
    let mut state = entity_events_v1::EntityState {
        kind: "minecraft:player".to_owned(),
        sprinting: entity.is_sprinting(host).unwrap_or(false),
        on_ground: entity.on_ground(host).unwrap_or(false),
        effects: effects.iter().map(|(id, _, _)| id.clone()).collect(),
        effect_levels: effects.iter().map(|(id, amplifier, _)| (id.clone(), *amplifier)).collect(),
        health: living.and_then(|living| living.health(host)),
        max_health: living
            .and_then(|living| living.attribute_value(host, "minecraft:max_health"))
            .map(|value| value as f32),
        armor_coverage: Some(entity_events_v1::armor_coverage(worn_count)),
        crouching: entity.is_shift_key_down(host).unwrap_or(false),
        ..Default::default()
    };
    // The equipment slots that hold something, the hands and the armor alike.
    state.equipment = Some(
        slots
            .iter()
            .filter(|(_, stack)| stack.is_some())
            .map(|(name, _)| name.to_string())
            .collect(),
    );
    // The enchantments on everything held or worn, as presence only.
    let mut enchantments: Vec<String> = Vec::new();
    for (_, stack) in slots {
        if let Some(stack) = stack {
            for id in stack.enchantments.keys() {
                if !enchantments.contains(id) {
                    enchantments.push(id.clone());
                }
            }
        }
    }
    state.enchantments = enchantments;
    // The surroundings, as the canonical read_surroundings takes them, with
    // the pin's reads: the sky darken is the game's own `Level.getSkyDarken`
    // (the field's documented source), where the canonical line computed it
    // from weather levels the pin does not expose.
    let block = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
    if let Some(level) = level {
        let biome = level.biome_at(host, block);
        let (block_light, sky_light) = light_at(host, level, block);
        state.block_light = Some(block_light);
        state.sky_light = Some(sky_light);
        state.sky_darken = level.get_sky_darken(host).map(|value| value.clamp(0, 11) as u8).unwrap_or(0);
        let raining = level.is_raining_at(host, block).unwrap_or(false) || level.is_raining(host).unwrap_or(false);
        state.rain_exposed = entity_events_v1::rain_exposed(raining, sky_light, biome.as_deref(), block[1]);
        state.thundering = level.is_thundering(host).unwrap_or(false);
        state.biome_temperature = biome
            .as_deref()
            .and_then(entity_events_v1::biome_climate)
            .map(|(base, _)| entity_events_v1::temperature_at(base, block[1]));
        state.biome = biome;
        let eye_block = [block[0], (position[1] + 1.62).floor() as i32, block[2]];
        state.eyes_in_water = holds_water_at(host, level, eye_block);
        state.in_water = holds_water_at(host, level, block);
    }
    // The height of the feet, not of the block they stand in.
    state.y = Some(position[1]);
    state
}

/// A server player's completed tick (the `player_tick_post` hook): the pure
/// `player_tick` dispatch's firing point. Post is the completed tick — reads
/// see the tick's results, and the event's queued outputs land at its end —
/// so the dispatch fires here and `player_tick_pre` stays at the trait
/// default (the pure contract has no Pre-shaped counterpart). Server side
/// only: the pure event is documented server-only.
///
/// Mirrors the canonical sink: the memory records run on every post, wanted
/// or not; the effects are read before the gate; the dispatch runs inside
/// the player/world/book/entity scopes; its synchronous outputs — effect
/// removals and attribute additions — are applied here. The queued-
/// consequences family (`take_tick_actions` and the counter/wearer/
/// attacker/self-effect queues) is NOT drained: applying it is upstream
/// issue #5942's ask, and the bridge's only application path would silently
/// drop every non-AddEffect action queued. It stays exactly as it is today.
pub(crate) fn player_tick_post(host: mod_api::HostSide, event: &mut mod_api::PlayerTickPostEvent) {
    let mod_api::HostSide::Server(host) = host else { return };
    let player = event.player;
    let uuid = player.uuid();
    // The per-player break flush backstop rides the same hook (it arrived as
    // its own player_tick_post wiring with the break-context connection): a
    // queued break whose completion event never fired still completes once
    // its block verifiably reads changed.
    if events_interaction_v0::after_block_break_heard() {
        flush_block_breaks(host, uuid);
    }
    let entity = player.entity();
    let entity_id = entity.id() as i32;
    // The wearer-hit report's tick-side queues flush at the wearer's own
    // tick (see flush_wearer_queues): the effects, counter damage and
    // actions hits on this player queued since the last one.
    flush_wearer_queues(host, entity_id);
    let level = entity.level(host);
    let dimension = level.map(|level| level.dimension_id().to_owned()).unwrap_or_default();
    let position = entity.position(host).unwrap_or([0.0; 3]);
    let living = host.living(entity);

    // Every slot the player wears or holds, read once: the tick reports the
    // pieces carrying custom data; the memories below keep the rest. The
    // main hand is read plainly, not from the custom-data-filtered hands:
    // the attack ticker resets when the held item changes to a different
    // one, even when neither item carries custom data.
    let mut slots: Vec<(&str, Option<player_api::StackData>)> = Vec::new();
    if let Some(living) = living {
        for (name, slot) in [
            ("mainhand", mod_api::EquipmentSlot::MainHand),
            ("offhand", mod_api::EquipmentSlot::OffHand),
            ("head", mod_api::EquipmentSlot::Head),
            ("chest", mod_api::EquipmentSlot::Chest),
            ("legs", mod_api::EquipmentSlot::Legs),
            ("feet", mod_api::EquipmentSlot::Feet),
        ] {
            let stack = living
                .with_equipment(host, slot, |view| view.project())
                .flatten()
                .map(|stack| read_stack(&stack));
            slots.push((name, stack));
        }
    }
    let carried = |name: &str| {
        slots
            .iter()
            .find(|(slot, _)| *slot == name)
            .and_then(|(_, stack)| stack.clone())
            .filter(|data| !data.custom_data.is_empty())
    };
    let armor: Vec<(String, player_api::StackData)> = ["feet", "legs", "chest", "head"]
        .iter()
        .filter_map(|name| carried(name).map(|data| (name.to_string(), data)))
        .collect();
    let hands: Vec<(String, player_api::StackData)> = ["mainhand", "offhand"]
        .iter()
        .filter_map(|name| carried(name).map(|data| (name.to_string(), data)))
        .collect();
    let main_hand = slots
        .iter()
        .find(|(slot, _)| *slot == "mainhand")
        .and_then(|(_, stack)| stack.as_ref().map(|data| data.item.clone()))
        .unwrap_or_default();

    // The effects are read before the gate: the tick is heard while the
    // player carries a mob effect, even with no gear, so an effect's
    // per-tick behaviour runs.
    let effects = entity_effects(host, entity);

    // The memory records, on every post: the wearer state a hit on this
    // player reads, the armor the damage hooks find, the attack ticker,
    // the offhand, and the aim a keybind shot fires with — kept whether or
    // not the tick is wanted, so a helmet's fireball has something to aim
    // with even when no worn piece carries custom data.
    let wearer_state = (!armor.is_empty()).then(|| ticking_player_state(host, entity, living, level, position, &effects, &slots));
    entity_events_v1::remember_wearer_state(entity_id, wearer_state);
    entity_events_v1::remember_armor(uuid, entity_id, armor.clone());
    entity_events_v1::note_attack_tick(uuid, &main_hand);
    entity_events_v1::remember_offhand(uuid, entity_id, hands.iter().find(|(name, _)| name == "offhand").map(|(_, stack)| stack.clone()));
    let look = look_of(entity.rotation(host));
    let creative = player.is_creative(host).unwrap_or(false);
    entity_events_v1::remember_aim(uuid, entity_id, entity_events_v1::PlayerAim { dimension: dimension.clone(), position, look, creative });

    if !entity_events_v1::tick_wanted(uuid, !(armor.is_empty() && hands.is_empty()) || !effects.is_empty()) {
        return;
    }
    // The light where the player stands, sampled half a block up, the point
    // the original's walk modules read. The sky darken is the game's own
    // `Level.getSkyDarken` read (see ticking_player_state).
    let light_pos = [position[0].floor() as i32, (position[1] + 0.5).floor() as i32, position[2].floor() as i32];
    let feet = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
    let gliding = entity.pose(host) == Some("FALL_FLYING");
    let spectator = player.is_spectator(host).unwrap_or(false);
    let (block_light, sky_light, sky_darken, in_water, on_climbable) = match level {
        Some(level) => {
            let (block_light, sky_light) = light_at(host, level, light_pos);
            (
                block_light,
                sky_light,
                level.get_sky_darken(host).map(|value| value.clamp(0, 11) as u8).unwrap_or(0),
                holds_water_at(host, level, feet),
                !spectator && player_on_climbable(host, level, feet, gliding),
            )
        }
        None => (0, 0, 0, false, false),
    };
    let tick = entity_events_v1::PlayerTick {
        player: uuid,
        entity: entity_id,
        dimension: dimension.clone(),
        position,
        look,
        creative,
        on_ground: entity.on_ground(host).unwrap_or(false),
        sneaking: entity.is_shift_key_down(host).unwrap_or(false),
        gliding,
        spectator,
        in_water,
        on_climbable,
        armor,
        hands,
        block_light,
        sky_light,
        sky_darken,
        effects,
        remove_effects: std::cell::RefCell::new(Vec::new()),
        attribute_additions: std::cell::RefCell::new(Vec::new()),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let removed = scoped_entities(host, &dimension, || entity_events_v1::player_tick(&tick));
    let Some(living) = living else { return };
    for id in removed {
        if let Some(key) = mod_api::__private::effect_key(&id) {
            let _ = living.remove_effect(host, key);
        }
    }
    // The amounts the callbacks add to the player's attributes move the
    // base value by the change since the last tick; the removal half is
    // already wired in player_logged_out, so this completes the pair.
    let wanted = tick.attribute_additions.take();
    for (attribute, change, total) in entity_events_v1::attribute_changes(uuid, &wanted) {
        let Some(base) = living.attribute_base(host, &attribute) else { continue };
        if living.set_attribute_base(host, &attribute, base + change) {
            entity_events_v1::attribute_applied(uuid, &attribute, total);
        }
    }
}

pub(crate) fn entity_interact_specific(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::EntityInteractSpecificEvent<'_>,
) -> mod_api::Flow {
    if !events_interaction_v0::entity_interact_heard() {
        return mod_api::Flow::Continue;
    }
    let context = events_interaction_v0::InteractEntityContext {
        entity: event.entity,
        kind: event.kind.to_owned(),
        stack: event.stack.map(read_stack),
        player: None,
    };
    let dimension = u32::try_from(event.entity)
        .ok()
        .and_then(|id| host.entity(id))
        .and_then(|entity| entity.level(host))
        .map(|level| level.dimension_id().to_owned())
        .unwrap_or_default();
    let handled = scoped_entities(host, &dimension, || events_interaction_v0::entity_interact(&context));
    if handled {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

pub(crate) fn projectile_impact(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::ProjectileImpactEvent<'_>,
) -> mod_api::Flow {
    if !projectile_events_v1::heard() {
        return mod_api::Flow::Continue;
    }
    let projectile_ref = host.entity(event.projectile);
    let motion = projectile_ref.and_then(|entity| entity.delta_movement(host)).unwrap_or([0.0; 3]);
    let data = projectile_ref
        .and_then(|entity| entity.nbt(host))
        .map(|nbt| compound_from_tag(&nbt))
        .unwrap_or_default();
    let entity_effects = event
        .entity
        .and_then(|id| host.entity(id))
        .map(|entity| entity_effects(host, entity).into_iter().map(|(id, _, _)| id).collect())
        .unwrap_or_default();
    let impact = ProjectileImpact {
        dimension: event.dimension.to_owned(),
        projectile: event.projectile,
        kind: event.kind.to_owned(),
        owner: if event.owner == 0 { -1 } else { i64::from(event.owner) },
        entity: event.entity,
        entity_kind: event.entity_kind.to_owned(),
        entity_effects,
        block: event.block,
        face: event.face,
        at: event.at,
        motion,
        data,
        // The arrow's pierced list has no reader in mod_api (only its pierce
        // level does); the woven bridge read the live arrow's own list.
        piercing_ignored: Vec::new(),
        discard: std::cell::Cell::new(false),
        motion_after: std::cell::RefCell::new(None),
        ignore_entities: std::cell::RefCell::new(Vec::new()),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let allowed = scoped_entities(host, event.dimension, || projectile_events_v1::impact(&impact));
    if impact.discard.get() {
        if let Some(entity) = projectile_ref {
            let _ = entity.discard(host);
        }
    } else if let Some(motion) = impact.motion_after.borrow_mut().take() {
        if let Some(entity) = projectile_ref {
            let _ = entity.set_delta_movement(host, motion);
        }
    }
    // The ignore-list write-back has no call in mod_api either; the effect
    // grants land through the same application the player actions use.
    let actions = std::mem::take(&mut *impact.actions.borrow_mut());
    apply_entity_actions(host, event.entity, event.owner, actions);
    if !allowed {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// Entity actions a callback queued against a hit's parties: an effect grant
/// to a living party lands directly, as in `apply_player_actions`; the rest
/// were handed to game-side module queues in the woven bridge and are the
/// module side's to pull under the inversion (L3/L6).
fn apply_entity_actions(
    host: &mut dyn mod_api::ServerHost,
    victim: Option<u32>,
    attacker: u32,
    actions: Vec<entity_events_v1::EntityAction>,
) {
    for action in &actions {
        let target = match action_target(action) {
            entity_events_v1::ActionTarget::Victim => victim,
            entity_events_v1::ActionTarget::Attacker => (attacker != 0).then_some(attacker),
        };
        let Some(target) = target else { continue };
        let Some(entity) = host.entity(target) else { continue };
        let other = match action_target(action) {
            entity_events_v1::ActionTarget::Victim => (attacker != 0).then_some(attacker),
            entity_events_v1::ActionTarget::Attacker => victim,
        }
        .and_then(|id| host.entity(id));
        apply_entity_action(host, entity, other, action);
    }
}


// ---- L3b: the mob split adapter and the server reload adapter (A6) ----

/// One recorded child dressing from a split callback, applied to the game's
/// pending child after the pass: the pure child surface is write-only, so the
/// writes are collected during `inherit` and replayed one editor at a time
/// (the game's editors borrow the child list per call), as the woven bridge
/// recorded its Dress entries.
enum SplitDress {
    Equipment(mod_api::EquipmentSlot, Option<ItemStack>),
    Name(Option<mod_api::Text>),
    // Recorded but not applicable: PendingChildEditor has no no-ai or
    // invulnerability write (the woven bridge wrote the game's own fields).
    // The pure defaults are false, so only a callback asking for true differs.
    NoAi(bool),
    Invulnerable(bool),
}

struct SplitChild {
    index: usize,
    info: entity_events_v1::EntityInfo,
    dresses: std::rc::Rc<std::cell::RefCell<Vec<(usize, SplitDress)>>>,
}

impl mob_split_api::MobSplitChild for SplitChild {
    fn info(&self) -> entity_events_v1::EntityInfo {
        self.info.clone()
    }

    fn set_equipment(&mut self, slot: &str, stack: player_api::StackData) -> Result<(), String> {
        let slot = match slot {
            "mainhand" | "main_hand" => mod_api::EquipmentSlot::MainHand,
            "offhand" | "off_hand" => mod_api::EquipmentSlot::OffHand,
            "feet" => mod_api::EquipmentSlot::Feet,
            "legs" => mod_api::EquipmentSlot::Legs,
            "chest" => mod_api::EquipmentSlot::Chest,
            "head" => mod_api::EquipmentSlot::Head,
            "body" => mod_api::EquipmentSlot::Body,
            "saddle" => mod_api::EquipmentSlot::Saddle,
            other => return Err(format!("unknown equipment slot {other}")),
        };
        let native = native_stack(&stack).ok_or_else(|| format!("unbuildable split stack {}", stack.item))?;
        self.dresses.borrow_mut().push((self.index, SplitDress::Equipment(slot, Some(native))));
        Ok(())
    }

    fn set_custom_name(&mut self, name: Option<String>) -> Result<(), String> {
        self.dresses.borrow_mut().push((self.index, SplitDress::Name(name.map(mod_api::Text::literal))));
        Ok(())
    }

    fn set_no_ai(&mut self, no_ai: bool) -> Result<(), String> {
        self.dresses.borrow_mut().push((self.index, SplitDress::NoAi(no_ai)));
        Ok(())
    }

    fn set_invulnerable(&mut self, invulnerable: bool) -> Result<(), String> {
        self.dresses.borrow_mut().push((self.index, SplitDress::Invulnerable(invulnerable)));
        Ok(())
    }
}

/// The split's random source: the parent's own stream is lent only inside a
/// hit context in mod_api, so the adapter seeds a mod-owned legacy source
/// from one draw of the level's stream — the same distribution the woven
/// bridge drew from its clone of the parent mob's generator.
struct SplitRandom {
    source: mod_api::LegacyRandomSource,
}

impl mob_split_api::MobSplitRandom for SplitRandom {
    fn next_float(&mut self) -> f32 {
        mod_api::RandomSource::next_float(&mut self.source)
    }

    fn next_int(&mut self, bound: i32) -> Result<i32, String> {
        if bound <= 0 {
            return Err("random bound must be positive".into());
        }
        Ok(mod_api::RandomSource::next_int_bound(&mut self.source, bound))
    }
}

/// A text's plain characters: literal content and its children, in order.
/// Name tags in the game are literal components; anything richer reads as
/// its literal parts only.
fn text_plain(text: &mod_api::Text) -> String {
    let mut out = String::new();
    if let mod_api::text::TextContent::Literal(literal) = &text.content {
        out.push_str(literal);
    }
    for child in &text.children {
        out.push_str(&text_plain(child));
    }
    out
}

pub(crate) fn mob_split(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MobSplitEvent<'_>) -> mod_api::Flow {
    if !mob_split_api::MobSplitCallbacks::has_callbacks() {
        return mod_api::Flow::Continue;
    }
    let Some(parent_ref) = host.entity(event.parent) else { return mod_api::Flow::Continue };
    let context = mob_split_api::MobSplitContext {
        parent: entity_events_v1::EntityInfo { id: event.parent, kind: event.kind.to_owned(), dimension: event.dimension.to_owned() },
        position: parent_ref.position(host).unwrap_or([0.0; 3]),
        size: event.size,
        child_size: event.child_size,
    };
    let mut count = u32::try_from(event.children.len()).unwrap_or(0);
    let mut cancel = false;
    if let Err(error) = mob_split_api::MobSplitCallbacks::prepare(&context, &mut count, &mut cancel) {
        eprintln!("pluto-lib: mob split prepare failed: {error}");
        return mod_api::Flow::Continue;
    }
    if cancel {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    while event.children.len() > count as usize {
        let last = event.children.len() - 1;
        event.children.remove(last);
    }
    while event.children.len() < count as usize {
        let (Ok(kind), Ok(dimension)) = (mod_api::Identifier::parse(event.kind), mod_api::Identifier::parse(event.dimension)) else { break };
        let spec = mod_api::PendingMobSpec::new(kind, dimension, context.position, 0.0, false);
        match event.children.construct(host, spec) {
            Ok(child) => {
                if event.children.push(child).is_err() {
                    break;
                }
                if let Some(mut editor) = event.children.get_mut(event.children.len() - 1) {
                    let _ = editor.set_size(u32::try_from(event.child_size.max(0)).unwrap_or(0));
                }
            }
            Err(_) => break,
        }
    }
    let head = host.living(parent_ref).and_then(|living| {
        living.with_equipment(host, mod_api::EquipmentSlot::Head, |view| view.project()).flatten().map(|stack| read_stack(&stack))
    });
    let custom_name = parent_ref
        .custom_name(host)
        .ok()
        .flatten()
        .map(|name| text_plain(&name))
        .filter(|name| !name.is_empty());
    let no_ai = host.mob(parent_ref).and_then(|mob| mob.no_ai(host)).unwrap_or(false);
    let invulnerable = parent_ref.permanently_invulnerable(host).unwrap_or(false);
    let seed = host
        .level(event.dimension)
        .and_then(|level| level.with_random(host, |rng| mod_api::RandomSource::next_long(rng)))
        .unwrap_or(0);
    let mut random = SplitRandom { source: mod_api::LegacyRandomSource::new(seed) };
    let dresses = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut children: Vec<Box<dyn mob_split_api::MobSplitChild>> = (0..event.children.len())
        .map(|index| {
            Box::new(SplitChild {
                index,
                // A pending child has no entity id yet; the woven bridge named
                // the game's own id space, which mod_api does not expose here.
                info: entity_events_v1::EntityInfo { id: 0, kind: event.kind.to_owned(), dimension: event.dimension.to_owned() },
                dresses: dresses.clone(),
            }) as Box<dyn mob_split_api::MobSplitChild>
        })
        .collect();
    let mut inheritance = mob_split_api::MobSplitInheritance {
        context: &context,
        head,
        // mod_api reads no equipment drop chance (only the drop-chance hook
        // writes one), so the head's chance is vanilla's default, as the
        // woven bridge's fallback was.
        head_drop_chance: 0.085,
        custom_name,
        no_ai,
        invulnerable,
        random: &mut random,
        children: &mut children,
    };
    if let Err(error) = mob_split_api::MobSplitCallbacks::inherit(&mut inheritance) {
        eprintln!("pluto-lib: mob split inheritance failed: {error}");
        return mod_api::Flow::Continue;
    }
    for (index, dress) in dresses.borrow_mut().drain(..) {
        let Some(mut editor) = event.children.get_mut(index) else { continue };
        match dress {
            SplitDress::Equipment(slot, stack) => {
                let _ = editor.set_equipment(slot, stack);
            }
            SplitDress::Name(name) => {
                let _ = editor.set_custom_name(name);
            }
            SplitDress::NoAi(_) | SplitDress::Invulnerable(_) => {}
        }
    }
    mod_api::Flow::Continue
}

/// The captured JSON folders of one reload pass, shared by every listener of
/// the pass: all prepares finish before any apply runs, so by apply time the
/// capture holds every folder and a handler reading another folder through
/// the pure helper does not depend on listener order (the A6 design).
type ReloadCapture = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Vec<resource_loader_v0::JsonResourceStack>>>>;

struct PureReloadListener {
    id: String,
    directory: String,
    capture: ReloadCapture,
    last: bool,
}

impl mod_api::ServerReloadListener for PureReloadListener {
    fn prepare(
        &self,
        context: &mod_api::ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, mod_api::ReloadResourceError> {
        // The context is scoped to this listener's converter and its read
        // returns the winning pack layer, so each resource contributes the
        // one layer the pure decoder expects to find on top.
        let records: Vec<(String, Vec<Result<Vec<u8>, String>>)> = context
            .list()
            .map(|id| {
                let layer = context.read(id).map(|bytes| bytes.to_vec()).ok_or_else(|| "resource vanished during reload".to_string());
                (id.to_string(), vec![layer])
            })
            .collect();
        let refs: Vec<(&str, &[Result<Vec<u8>, String>])> =
            records.iter().map(|(id, layers)| (id.as_str(), layers.as_slice())).collect();
        let stacks = resource_loader_v0::decode_json_stacks(refs).map_err(|error| {
            mod_api::ReloadResourceError::new(
                mod_api::Identifier::parse(&self.id).unwrap_or_else(|_| mod_api::Identifier::parse("pluto_lib:reload").unwrap()),
                std::io::Error::other(error),
            )
        })?;
        if let Ok(mut capture) = self.capture.lock() {
            capture.insert(self.directory.clone(), stacks);
        }
        let capture = self.capture.clone();
        let id = self.id.clone();
        let directory = self.directory.clone();
        let last = self.last;
        Ok(Box::new(move || {
            let folders = capture.lock().map(|capture| capture.clone()).unwrap_or_default();
            let stacks = folders.get(&directory).cloned().unwrap_or_default();
            // The effective file of a resource is its top layer; a broken top
            // layer drops the resource (vanilla logs and skips it), no lower
            // layer silently replaces it.
            let files: Vec<(String, serde_json::Value)> = stacks
                .iter()
                .filter_map(|stack| match stack.layers.last() {
                    Some(Ok(value)) => Some((stack.id.to_string(), value.clone())),
                    _ => None,
                })
                .collect();
            // Registry enumeration has no source in the reload context, so
            // the registry half of the pure context stays empty (a lookup
            // answers "unavailable"); the folder half is complete.
            resource_loader_v0::with_reload_folders(Default::default(), folders, || {
                // The pure handlers run here, at apply time, so a handler
                // failure cannot preserve this listener's previous data the
                // way a prepare failure preserves every listener's — the one
                // two-phase difference from the woven bridge (A6).
                if let Err(error) = resource_loader_v0::apply_json_reload_listener(
                    resource_loader_v0::ResourceType::ServerData,
                    &id,
                    &directory,
                    &files,
                ) {
                    eprintln!("pluto-lib: reload listener {id} failed: {error}");
                }
                if last {
                    // No reload-finished hook exists; the simple listeners
                    // fire from the last registered listener's apply, which
                    // runs after the other applies in registration order.
                    resource_loader_v0::server_data_reloaded();
                }
            });
        }))
    }
}

pub(crate) fn add_server_reload_listeners(event: &mut mod_api::AddServerReloadListenersEvent<'_>) {
    let Ok(listeners) = resource_loader_v0::json_reload_listeners(resource_loader_v0::ResourceType::ServerData) else { return };
    if listeners.is_empty() {
        return;
    }
    let capture: ReloadCapture = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    let total = listeners.len();
    for (index, (id, directory)) in listeners.into_iter().enumerate() {
        let Some(native_id) = mod_api::Identifier::parse_namespaced(&id.to_string()) else { continue };
        let listener = PureReloadListener { id: id.to_string(), directory: directory.clone(), capture: capture.clone(), last: index + 1 == total };
        let Ok(converter) = mod_api::FileToIdConverter::json(&directory) else { continue };
        let _ = event.listeners.add_listener(native_id, converter, std::sync::Arc::new(listener));
    }
}
