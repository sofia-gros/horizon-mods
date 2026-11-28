# REDUCED-LEDGER — entries removed from the shipped manifest for v1.0.0

Owner decision (2026-11-27): PlutoLib v1.0.0 ships in **reduced form**.
The Sunrise package gate (`cargo sunrise-mod check` / `build` /
release) refuses a package whose weave plan has any failing entry,
with no tolerance mechanism (see `~/workspace/sunrise-plan-gate/
VERDICT.md`). At the pinned SDK **ba1f24e4ad41246b558230aa665539dc768b1287**
(game 26.3), 75 of the manifest's 379 entries fail the plan. Those
75 entries were removed from `mod/sunrise-mod.toml`; their verbatim
manifest text is held in `mod/sunrise-quarantine.toml` (the tree's
existing quarantine precedent), and their helper source files remain
in `mod/src/` untouched (the tool stages only listed helpers).

Effect: the 75 surfaces below stay callable through the PlutoLib API
and registrations succeed, but the woven application points are not
installed, so the behaviours are **inert** in v1.0.0. They return in
a later PlutoLib release as their gating upstream items land (the
floor-only dependency model lights consumers up unmodified). The
consumer-facing version of this list is
`~/workspace/sunrise-reduced-build/LIMITATIONS.md`.

Error classes: NR = `E_MIXIN_NOT_REPLACEABLE`, TM =
`E_MIXIN_TARGET_MISSING`, MD = `E_MIXIN_MODULE_DESTINATION`
(shortened in the table).

| id | kind | error | target / destination | gating upstream item |
|---|---|---|---|---|
| `advancement-item-predicate` | mixin | NR | `sunrise_client_lib::advancements::item` | sunrise#5952 — custom item predicate kinds for advancements (and loot) |
| `advancement-tags-clear` | mixin | NR | `sunrise_client_render::chunk_map::ChunkMap::clear` | sunrise#5932 — per-entity/per-level instance identity tokens (the per-instance state these rows clear has no move-stable identity at this pin) |
| `crafting-match-veto` | mixin | NR | `sunrise_client_lib::crafting::Recipes::assemble_if_matches` | sunrise#5946 — scan-level hook for crafting matches (veto, special-recipe providers, placement-definition veto) |
| `crafting-special` | mixin | NR | `sunrise_client_lib::crafting::Recipes::find_with` | sunrise#5946 — scan-level hook for crafting matches (veto, special-recipe providers, placement-definition veto) |
| `drops` | mixin | NR | `sunrise_items::items::Items::correct_for_drops` | sunrise#5945 — replaceable callers or hooks for item table functions (mining_speed / correct_for_drops / load_with) |
| `landing-state-clear` | mixin | NR | `sunrise_client_render::chunk_map::ChunkMap::clear` | sunrise#5932 — per-entity/per-level instance identity tokens (the per-instance state these rows clear has no move-stable identity at this pin) |
| `max-damage` | mixin | NR | `sunrise_client_lib::lan::guest::stack_to_network` | sunrise#5947 — guest stack network conversion extension points / decoded-baseline accessor for Wire |
| `movement-table` | mixin | NR | `sunrise_world::movement_properties::MovementProperties<'_>::bind` | sunrise#5934 — reach for MovementProperties::bind |
| `pluto-advancement-tags-clear` | mixin | NR | `sunrise_client_render::chunk_map::ChunkMap::clear` | sunrise#5932 — per-entity/per-level instance identity tokens (the per-instance state these rows clear has no move-stable identity at this pin) |
| `pluto-block-after-fall` | mixin | NR | `sunrise_client_lib::motion::<MotionWorld<'_,'_,'_> as EntityMoveWorld>::restitute` | sunrise#5074 — delivered upstream (PR #6073, living_travel_moved); returns at next re-pin + connection |
| `pluto-block-entity-revision` | mixin | NR | `sunrise_client_render::chunk::block_entity::ModBlockEntity::revision` | sunrise#5961 — invalidate a mod block entity kept geometry on client-only data change |
| `pluto-block-facts-publish` | mixin | NR | `sunrise_client::game::world_rest::load_world_rest` | sunrise#5963 — publish from Resources when world resources load (block-facts table) |
| `pluto-block-fall-damage` | mixin | NR | `sunrise_client_lib::landing::MotionWorld<'_,'_,'_>::mod_block_fall` | sunrise#5939 — entity-class query overrides (attack damage, fall calculation, cause-fall) |
| `pluto-block-inside-motion` | mixin | NR | `sunrise_client_lib::motion::MotionWorld<'_,'_,'_>::check_inside_blocks` | sunrise#5076 — entity_inside / inside-motion surface (open upstream; join comment posted) |
| `pluto-break-context-head` | mixin | TM | `sunrise_client::game::native_hooks::Game<'_>::native_destroy_block` | sunrise#5966 — block destroy event with context |
| `pluto-crafting-match-veto` | mixin | NR | `sunrise_client_lib::crafting::Recipes::assemble_if_matches` | sunrise#5946 — scan-level hook for crafting matches (veto, special-recipe providers, placement-definition veto) |
| `pluto-creative-rebuild` | mixin | NR | `sunrise_client_lib::creative::Creative::rebuild` | sunrise#5950 — creative tabs defined in code |
| `pluto-effect-icon-head` | mixin | TM | `sunrise_client::game::native_hooks::Game<'_>::native_hud` | no dedicated filing — HUD callback surface (GAPS section A2) |
| `pluto-entity-particle-kind` | mixin | NR | `sunrise_client_lib::mobs::cube::landing_splash` | sunrise#5937 — particle-add interception / item-particle factory registry |
| `pluto-entity-spawn-add` | mixin | NR | `sunrise_client::game::natural_spawning::Game<'_>::add_spawned` | sunrise#5933 — spawn completion primitives |
| `pluto-entity-spawn-conversion` | mixin | NR | `sunrise_client::game::creatures::Game<'_>::convert_to` | sunrise#5933 — spawn completion primitives |
| `pluto-entity-spawn-converted` | mixin | TM | `sunrise_client::game::creatures::Game<'_>::finalize_converted` | sunrise#5933 — spawn completion primitives |
| `pluto-entity-spawn-natural` | mixin | TM | `sunrise_client::game::natural_spawning::Game<'_>::finalize_spawned` | sunrise#5933 — spawn completion primitives |
| `pluto-entity-spawn-runtime` | mixin | TM | `sunrise_client::game::creatures::Game<'_>::spawn_mob_internal` | sunrise#5933 — spawn completion primitives |
| `pluto-hanging-frame-from-nbt` | mixin | TM | `sunrise_client::entity_nbt::hanging::item_frame_from_nbt` | no dedicated filing — host re-derivation: the target functions are absent from the pinned function index |
| `pluto-hanging-frame-hit` | mixin | TM | `sunrise_client::game::frames::Game<'_>::hit_frame` | no dedicated filing — host re-derivation: the target functions are absent from the pinned function index |
| `pluto-item-after-fall` | mixin | NR | `sunrise_client_lib::entities::ItemEntity::tick_move_before_block_effects` | sunrise#5074 — delivered upstream (PR #6073, living_travel_moved); returns at next re-pin + connection |
| `pluto-item-color-layers` | mixin | NR | `sunrise_client_lib::item_render::ItemRenderer::resolve_with_rule` | sunrise#5951 — per-stack item retexture (baked item layers) |
| `pluto-item-enchantability` | mixin | NR | `sunrise_items::enchant::Enchantments::enchantable_of` | sunrise#5945 — replaceable callers or hooks for item table functions (mining_speed / correct_for_drops / load_with) |
| `pluto-item-ender-mask` | mixin | NR | `sunrise_client_lib::mobs::enderman::stared_at` | sunrise#5948 — delivered upstream (PR #5982, gaze_disguise); returns at next re-pin + connection |
| `pluto-item-indestructible` | mixin | TM | `sunrise_client::entities::ItemEntity::environment_tick` | sunrise#5082 — implementation PR #5986 in review; returns when it merges and ships in an SDK + connection |
| `pluto-item-inside-motion` | mixin | NR | `sunrise_client::game::entity::Game<'_>::tick_item_with_block_contacts` | sunrise#5076 — entity_inside / inside-motion surface (open upstream; join comment posted) |
| `pluto-item-particle-factory` | mixin | TM | `sunrise_client::game::native_client_particles::Game<'_>::native_add_particle` | sunrise#5937 — particle-add interception / item-particle factory registry |
| `pluto-item-predicate` | mixin | NR | `sunrise_client_lib::advancements::item` | sunrise#5952 — custom item predicate kinds for advancements (and loot) |
| `pluto-item-prototypes` | mixin | NR | `sunrise_items::items::Items::load_with` | sunrise#5945 — replaceable callers or hooks for item table functions (mining_speed / correct_for_drops / load_with) |
| `pluto-living-attributes-amount` | mixin | NR | `sunrise_client_lib::mobs::finalize::modifier_amount` | sunrise#5938 — participation in the live attribute computation |
| `pluto-living-attributes-base` | mixin | NR | `sunrise_client_lib::mobs::finalize::set_base` | sunrise#5938 — participation in the live attribute computation |
| `pluto-living-attributes-compute` | mixin | NR | `sunrise_client_lib::mobs::finalize::compute` | sunrise#5938 — participation in the live attribute computation |
| `pluto-living-attributes-has` | mixin | NR | `sunrise_client_lib::mobs::finalize::has_modifier` | sunrise#5938 — participation in the live attribute computation |
| `pluto-living-attributes-remove` | mixin | NR | `sunrise_client_lib::mobs::finalize::remove_modifier` | sunrise#5938 — participation in the live attribute computation |
| `pluto-living-cause-fall` | mixin | NR | `sunrise_client_lib::mobs::living::Mob::cause_fall_damage_at` | sunrise#5939 — entity-class query overrides (attack damage, fall calculation, cause-fall) |
| `pluto-living-entity-attack` | mixin | NR | `sunrise_client_lib::mobs::cube::attack_damage` | sunrise#5939 — entity-class query overrides (attack damage, fall calculation, cause-fall) |
| `pluto-living-entity-fall` | mixin | NR | `sunrise_client_lib::mobs::living::Mob::cause_fall_damage_at` | sunrise#5939 — entity-class query overrides (attack damage, fall calculation, cause-fall) |
| `pluto-living-preview-flush` | mixin | TM | `sunrise_client::game::native_hooks::Game<'_>::native_screen_draw` | no dedicated filing — render-flush surface (ScreenRenderPostEvent sufficiency unverified at this pin) |
| `pluto-map-face-flush` | mixin | TM | `sunrise_client::game::native_hooks::Game<'_>::native_hud` | sunrise#5962 — draw a filled map face through the mod API GUI drawing surfaces |
| `pluto-mob-after-fall` | mixin | NR | `sunrise_client_lib::mobs::living::Mob::do_move` | sunrise#5074 — delivered upstream (PR #6073, living_travel_moved); returns at next re-pin + connection |
| `pluto-mob-effect-apply` | mixin | TM | `sunrise_client::game::native_hooks::Game<'_>::native_living_incoming_damage_v2` | sunrise#5942 — tick flush point for queued hit/inside consequences |
| `pluto-mob-effect-apply-tick` | mixin | NR | `sunrise_client::game::lan_attributes::Game<'_>::update_player_attributes` | sunrise#5942 — tick flush point for queued hit/inside consequences |
| `pluto-mob-fall-damage` | mixin | NR | `sunrise_client_lib::mobs::living::Mob::mod_block_fall` | sunrise#5939 — entity-class query overrides (attack damage, fall calculation, cause-fall) |
| `pluto-mob-inside-motion` | mixin | NR | `sunrise_client_lib::mobs::ai::effects_from_blocks` | sunrise#5076 — entity_inside / inside-motion surface (open upstream; join comment posted) |
| `pluto-path-node-type` | mixin | NR | `sunrise_client_lib::mobs::path::MobWorld<'_>::path_type_from_state` | sunrise#5943 — path-type classification for arbitrary block states |
| `pluto-player-visibility` | mixin | NR | `sunrise_client_lib::mobs::PlayerView::visibility_percent` | sunrise#5944 — delivered upstream (PR #5977, LivingRef::player); returns at next re-pin + connection |
| `pluto-reload-before-tables-reload` | mixin | TM | `sunrise_client::game::world_entry::Game<'_>::reload_world_tables` | sunrise#5949 — reload listeners (listener objects, registry source, two-phase apply, pre-tables phase) |
| `pluto-reload-registry` | mixin | TM | `sunrise_client::game::native_reload_listeners::Game<'_>::native_reload_listeners` | sunrise#5949 — reload listeners (listener objects, registry source, two-phase apply, pre-tables phase) |
| `pluto-retexture-layer` | mixin | NR | `sunrise_client_render::mesher::Mesher<'_>::face` | sunrise#5960 — Mesher::face replaceable / per-face seam |
| `pluto-structure-generation-start` | mixin | NR | `sunrise_world::worldgen::generator_decoration::Decoration::decorate` | sunrise#5959 — worldgen structure-start hooks |
| `pluto-structure-natural-start` | mixin | NR | `sunrise_world::worldgen::generator_structures::StructureState::build_starts` | sunrise#5959 — worldgen structure-start hooks |
| `pluto-structure-saved-piece` | mixin | NR | `sunrise_world::worldgen::generator_structures::StructureState::saved_pool_piece` | sunrise#5959 — worldgen structure-start hooks |
| `pluto-structure-sources` | mixin | NR | `sunrise_world::worldgen::generator_structures::StructureState::new` | sunrise#5959 — worldgen structure-start hooks |
| `pluto-structure-start` | mixin | NR | `sunrise_world::worldgen::generator_structures::StructureState::structure_start` | sunrise#5959 — worldgen structure-start hooks |
| `protection-arm` | mixin | NR | `sunrise_client_lib::health::<Environment<'_> as ArmorWorld>::server_level` | sunrise#5940 — damage-pipeline stage for armor protection |
| `protection-kernel` | mixin | NR | `sunrise_world::combat_rules::after_magic` | sunrise#5940 — damage-pipeline stage for armor protection |
| `protection-player-scope` | mixin | NR | `sunrise_client_lib::health::PlayerMotion::hurt_caused_by` | sunrise#5940 — damage-pipeline stage for armor protection |
| `protection-project` | mixin | NR | `sunrise_client_render::effects::StatusFlags::protection` | sunrise#5940 — damage-pipeline stage for armor protection |
| `recipe-placement-definition` | mixin | NR | `sunrise_client_lib::crafting::Recipes::placement` | sunrise#5946 — scan-level hook for crafting matches (veto, special-recipe providers, placement-definition veto) |
| `saved-book-clear` | mixin | NR | `sunrise_client_render::chunk_map::ChunkMap::clear` | sunrise#5932 — per-entity/per-level instance identity tokens (the per-instance state these rows clear has no move-stable identity at this pin) |
| `send-custom-data` | mixin | TM | `sunrise_client::lan::hub::Hub::stack` | no dedicated filing — network custom-data event surface (NetFromClient/ServerEvent sufficiency unverified at this pin) |
| `speed` | mixin | NR | `sunrise_items::items::Items::mining_speed` | sunrise#5945 — replaceable callers or hooks for item table functions (mining_speed / correct_for_drops / load_with) |
| `station-ingredient-parser` | mixin | NR | `sunrise_client_lib::stations::ingredient` | sunrise#5953 — station ingredient parsing (whole-value parser evaluation) |
| `tool-decode` | mixin | NR | `sunrise_client_lib::item_sync::from_network` | sunrise#5947 — guest stack network conversion extension points / decoded-baseline accessor for Wire |
| `tool-encode` | mixin | NR | `sunrise_client_lib::lan::guest::stack_to_network` | sunrise#5947 — guest stack network conversion extension points / decoded-baseline accessor for Wire |
| `wire-read` | module | MD | `crates/sunrise-items/src/item_data.rs` | sunrise#5947 — guest stack network conversion extension points / decoded-baseline accessor for Wire |

## Addendum 2026-11-28 — attachment-transient connected at the current pin

`pluto-attachment-transient` left this ledger without a re-pin. Its
staged destination (`crates/sunrise-world/src/attachments.rs`) no
longer exists at SDK ba1f24e4ad41 — the attachments system moved to
`sunrise-mod-runtime` — but the pin runtime surface serves the peek
contract directly: `Attachments::entry` yields the shared immutable
binding without decoding or inserting, and `AttachmentEntry::read`
validates policy internally and answers decoded values only. The
module is restored to the manifest against
`crates/sunrise-client/src/client_lib.rs` — a crate that can name the
runtime types (sunrise-world has no `sunrise-mod-runtime`
dependency) — with its body rewritten against
`sunrise_mod_runtime::attachments` and the transient guard
reproduced from the type's public fields (`codec` / `copy_on_death`
/ `sync_codec`). Its row and quarantine block are deleted. The
runtime attachments source is byte-identical between the pin and
upstream/main, so the connection matches upstream's current shape.
Residual: `Attachments::entry` first runs `check_namespace` over the
holder's preserved raw NBT, so a holder whose saved raw compound has
a non-compound entry under the queried namespace yields
`Err(InvalidNamespace)` where the old map read answered `None`; no
admitted transient type can itself create that state (transient
types are never saved), and the store's own decoded reads go through
the same path. Consumer rewiring (`pluto-contact-effects` reads its
queue through this peek) is that row's own work: its
`crate::attachments::` import, `world.attachments` field and
map-style calls are stale against the redesign independently.

## Addendum 2026-11-28 — loot pair connected at the current pin

`pluto-head-loot-gate` and `pluto-living-drops-game` (sunrise#5941)
left this ledger without a re-pin: the pin-route audit found the
routes already present at SDK ba1f24e4ad41 — the `loot_drops` v3 and
`living_drops` v2 hooks. The woven entries are NOT restored to the
manifest; the behaviours are connected in the mod_api bridge instead
(`mod/src/hooks.rs`: the head gate and claim pool in `loot_drops`, the
living-drop callback dispatch in `living_drops`; `mod/src/lib.rs`
Hooks method). Their rows and quarantine blocks are deleted; the
woven helper sources stay in `mod/src/` as the historical native
form. Residuals of the bridge form: the claim pool is keyed by killer
entity id with no per-wave reset for dead sources (the woven form's
native wave state has no mod_api counterpart at this pin), and drops
appended by living-drop callbacks start with zero velocity instead of
the game's drawn spawn motion (no native random loan at this pin);
pickup delay and position match the woven path.

## Return procedure

When an SDK ships whose surface covers a gating item: re-pin
(SUNRISE.md procedure), restore the entry's block from
`mod/sunrise-quarantine.toml` into `mod/sunrise-mod.toml`, wire the
native route per the connect-prep plan where one now exists, re-run
the plan (zero-new-failing-ids rule), and delete the row here.

## Gate-iteration addendum (2026-11-27, reduced-build lane)

The 304-entry reduced manifest still failed the tool's woven compile (the
guarded build had never been run on this tree). 188 further entries were
quarantined during gate iteration; their blocks are appended to
`mod/sunrise-quarantine.toml` under batch headers, and the same return
procedure applies. Batch reasons:

- **Gate round 2 (duplicate generations dropped; staging/mirror repairs)**
- **Gate rounds 3-4 (structure/tree worldgen family written against the Horizon host's flat worldgen; contact-sweep/motion restitution/dynamic screen slots backing absent; spawn-finalize family; living drops game side; current-book API never written; fnr private-macro wall on the two explosion mixins)**
- **Gate round 5 batch 4 (host-private or absent types and functions: menu Role/Slot/PLAYER, finalize attribute refresh, mod_content Overlay, recipe-book Known, analyse_shape, orphan-rule crafting impl, advancement parse)**
- **Gate round 6 batch 5 (body-level host drift found by the first woven compile: struct field drift, private Game methods in fnr copies, inherent impl Game blocks illegal in the patched crate, ChunkMap state accessors; plus the reference cascade)**
- **Gate round 7 batch 6 (method-call dependents of batch 5: projectile impact game, sleeves takeover, advancement tag index/predicate, seat-player)**
- **Gate round 8 batch 7 (fnr-copy and helper dependents: creative click/pages, item use start/finish, menu switch flushes, shear saddle, living drops head, item wear, inventory advancement components, dynamic screen slots data, fluid assemble, break-complete return)**
- **Gate round 9 (pluto-reload-before-tables-open: native_reload_listeners does not exist in Sunrise)**

| id | class | batch | gate |
|---|---|---|---|
| dynamic-screen-slots | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| inventory-export | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| stack-snapshot | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| native-creative-potion-facts | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| advancement-events | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| advancement-event-source | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| advancement-tag-state | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| advancement-tags | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| component-view | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| crafting-match | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-menu-actions-guest | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-living-attributes-reload | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-block-exp | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-entity-climb-record | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-entity-particle-host-event | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-armor-worn-layers | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-armor-stand-worn-layers | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| draw-buttons | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| recipe-placement-click | gate | Gate round 2 | woven compile at SDK ba1f24e4 |
| pluto-entity-spawn-game | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-spawn-placement-game | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-mob-inside | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-item-inside | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-contact-sweep | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-mob-landing | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-block-motion | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-contact-sound | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-context | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-generation | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-generation-placement | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-natural | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-piece | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-registered-piece | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-markers | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-level | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-command | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-tree-placement | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-tree-catalog | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-tree-level | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| dynamic-screen-slots-api | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| current-book | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-living-drops-game | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-spawn-placement-permit | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-entity-spawn-spawner | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-entity-spawn-spawner-add | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-entity-spawn-raid | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-entity-spawn-structure | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-structure-command-head | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| dynamic-screen-slots-update | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-explosion-return | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| equipment-explosion-replacement | gate | Gate rounds 3-4 | woven compile at SDK ba1f24e4 |
| pluto-menu-equipment | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-living-attribute-ops | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-living-attributes-join-module | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-item-placement-export | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-block-path | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-block-view-shapes | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-crafting-match | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| advancement-projection | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| advancement-projection-world | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| recipe-index-patch | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-menu-equipment-guest-load | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-menu-equipment-slot | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-living-attributes-join | gate | Gate round 5 batch 4 | woven compile at SDK ba1f24e4 |
| pluto-reload-registry-source | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-mob-split-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-entity-hurt-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-entity-access | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-entity-client-tick-module | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-entity-client-level | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-fall | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-level | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-sleeves-takeover-entity | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-contact-effects | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-inside | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-worldgen-level | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-retexture-module | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-living-drop-state-module | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-entity-push-access | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-entity-teleport-access | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-item-particles | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-item-colors | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-retexture-item | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-living-preview-api | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-living-preview | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-menu-switch-api | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-menu-switch | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-map-face-api | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-map-face | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-explosion-flush | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-brush-flush | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-use-stop-flush | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-component-view | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-stack-storage | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-advancement-events | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-advancement-tag-source | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-advancement-tags-sink | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-fishing-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-projectile-flight-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-map-tick | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-effect-icon | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-throw-sound-game | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| tooltip-policy | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| stack-storage | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| landing-state-api | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| cloud-factory | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| cloud-insertion | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| protection-player-api | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| motion-query | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| world-fluid | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| protection-native-tests | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| equipment-game-dispatch | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| block-feedback | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| protection-provider-facts | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| equipment-view | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| armor-wear-observation | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| recipe-book-invalidation | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| guide-text | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| recipe-book-preview | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| saved-book-capture | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| saved-book-world | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| recipe-placement | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| recipe-placement-attempt | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| station-ingredient | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-attachment-transient | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-contact-sound | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-mob-split-head | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-entity-client-level-replace | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-block-entity-client-level-unload | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-world-contact-begin | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-world-contact-flush | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-cooking-recipes-tick | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-sleeves-takeover-entity-return | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-contact-sound-flush | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-head-wave-reset | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-entity-drain | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-advancement-event-drain | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-place | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-interact | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-tick | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-analog | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-explosion-head | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-drops | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-frame-set-item | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-stand-place | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-stand-break | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-stand-dispense | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-hanging-stand-command | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-fishing-tick-head | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-projectile-spawn-head | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-projectile-flight-return | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-map-tick-head | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-map-tick-return | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-throw-sound | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| durability-tooltip | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| tooltip | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| items-b2-tooltip | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| world-fluid-use | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| advancement-event-drain | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| equipment-ordinary-replacement | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| armor-wear-observation-replacement | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| saved-book-before-open | gate | Gate round 6 batch 5 | woven compile at SDK ba1f24e4 |
| pluto-sleeves-takeover | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-advancement-tag-state | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-projectile-impact-game | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-sleeves-takeover-return | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-entity-seat-player | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-advancement-tag-predicate | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-advancement-tag-index | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-projectile-impact-head | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| advancement-tag-predicate | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| advancement-tag-index | gate | Gate round 7 batch 6 | woven compile at SDK ba1f24e4 |
| pluto-item-shear-saddle | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-item-use-start | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-item-use-finish | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-living-drops-head | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| dynamic-screen-slots-data-update | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-menu-switch-flush | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-menu-switch-guest-flush | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-item-wear | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-break-complete-return | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-inventory-advancement-components | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| prepare-pages | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| click-buttons | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| use | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| items-b2-use | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| inventory-advancement-components | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| fluid-render-before-assemble | gate | Gate round 8 batch 7 | woven compile at SDK ba1f24e4 |
| pluto-reload-before-tables-open | gate | Gate round 9 | woven compile at SDK ba1f24e4 |

Total quarantined during gate iteration: 191 entries. Shipped manifest: 116 entries (21 mixins + 95 modules).

## Addendum 2026-11-27 - package file-count relocation

The Sunrise native package format admits at most 511 source files
(smod crate manifest check: source_count > 511 is refused on both
archive and folder intake). The reduced package carried 530 source
files, so the launcher refused pluto_lib.smod at install/switch.
On 2026-11-27, 46 quarantined entries' source files were moved from
mod/src/ to mod/quarantine-src/ (the package walk only packs src/**,
so they are no longer counted); the paths in sunrise-quarantine.toml
were updated to match. No file contents changed and the shipped
manifest is untouched. Return procedure addition: when restoring a
relocated entry, move its file back from mod/quarantine-src/ to
mod/src/ together with the manifest entry. Shipped-package source
count after the move: 484.

## Addendum 2026-11-28 — HUD/screen family connected via the bridge

Two of the three rows grouped around sunrise#5962 are connected at
the same pin **ba1f24e4ad41** through the mod_api bridge rather than
by restoring the woven entries; the third row stays quarantined
because its contract check failed (below). The wiring lives in
`mod/src/parts.rs` / `mod/src/lib.rs`; the public API is unchanged.

`pluto-living-preview-flush` (with its support modules
`pluto-living-preview-api` / `pluto-living-preview`): the pure
`ScreenCanvas::living` call now queues the preview in the bridge,
and the queue is flushed at the end of the same menu draw through
the mod_api draw surface (`DrawContext::entity` with a `GuiEntity`
loaded from data). Only the armor stand is built (the only kind
with a host renderer, as the pure contract states); equipment is
placed by the item's equippable slot into the entity's `equipment`
compound, anything else into the left hand, and `ShowArms` /
`NoBasePlate` ride the same data compound. The quarantine entries
were removed from `mod/sunrise-quarantine.toml`.

`pluto-effect-icon-head` (with its support module
`pluto-effect-icon`): the woven publish-at-HUD-head snapshot is
unnecessary in the bridge — the mod_api effect record carries
`show_icon` natively, and the beneficial flag comes from the effect
category read. The real gap was that the pure HUD draw had no
caller at all: the bridge now runs `hud_api_v1::draw_hud` from the
`render_gui_post` hook with inputs read live from the local player
(inventory and equipment slots, spectator flag, main arm, active
effects), and queued living previews are also flushed at the end of
a screen draw (`screen_render_post`). The quarantine entries were
removed. `pluto-effect-icon-access` remains in the shipped manifest
but is dormant: its only writer was the removed snapshot module;
removing a manifested module is release-pass package surgery, not
part of this connection.

`pluto-map-face-flush` (with `pluto-map-face`): **contract check
failed at this pin; the row stays quarantined.** The pure contract
draws the filled map's rendered face at a position, but at this pin
the rendered map texture lives in the game's GUI atlas under
internal sprite names (`sunrise/map<slot>`) whose slot is assigned
by the game's own allocator and is not exposed through the mod_api,
so no stable name exists for the draw surface; and the colour data
behind the face is readable only on the server side
(`level_visit_map_data` — the client returns Unavailable), with no
client map-data read in the pin's host areas. Upstream main has no
map draw surface either (checked 2026-11-28); the gap stays with
the existing upstream ask #5962.

Residuals at this pin: the preview's on-screen size and centring
are the adapter's approximation (the pure contract fixes the rect
and yaw, not pixels); the HUD pass runs only when a consumer HUD
is registered. Upstream delta: on main, the gui_layer / screen
render hook events moved to a new target path
(`sunrise_client_gameplay::game::native_hooks::base::ClientGame`);
the hook contract itself is unchanged, and the pin shape is what
ships. Verification: `cargo +1.99.1 check --lib` clean and
`cargo +1.99.1 test --lib` in `mod/` — 374 passed, 0 failed
(baseline 373 + 1 new; agent-side, private target dir). The package
gate (`cargo sunrise-mod check` / weave-plan) is PC-side and was
not run for this change.

## Addendum 2026-11-28 — PlayerOps A3 remainder connected via the bridge

The mock audit's finding A3 (the half of PlayerOps still answering
trait defaults in the bridge's HostOps) is connected at the same pin
**ba1f24e4ad41** through mod_api, in `mod/src/hooks.rs` only; the
public API is unchanged. Connected: `stack` / `update_stack` /
`set_stack` / `stack_named` (the PlayerRef inventory view plus the
LivingRef equipment read/write), `count_in_tag` / `take_in_tag`
(`Tags::is_in_tag` over the main inventory), `is_item_on_cooldown` /
`start_item_cooldown` (the host's `item_cooldown_group` over a fresh
stack, then the PlayerRef cooldown calls), `release_use`
(`LivingRef::release_using_item`), `swing_hand` (`LivingRef::swing`
with send_to_self), and `attribute_value`
(`LivingRef::attribute_value`).

Two methods stay at their defaults — no mod_api surface serves them
at the pin or on upstream main, so they are upstream-gap material,
not bridge work: `stop_use` (LivingRef offers `release_using_item`
but no stop-without-release call; the game-side use-stop queue is
not callable from the bridge) and `broadcast_item_break`
(`player_equipment_broke` is reached only from the game's own wear
paths; no caller-supplied break broadcast exists).

Residual nuances at this pin: `set_stack`'s main slots use the
host's inventory write, which carries no expected stack, so the
contract's checked write collapses to that write's own refusal when
the player's state is unavailable; `swing_hand` answers whether a
swing started, where the canonical queue backend answered whether
it queued.

## Addendum 2026-11-28 — pluto-break-context-head connected via the bridge

The `pluto-break-context-head` row (sunrise#5966) is connected at the
same pin **ba1f24e4ad41** through the mod_api bridge rather than by
restoring the woven entry: the native target `native_destroy_block`
no longer exists (renamed upstream), and the destroy moment is
carried by the `break_block` hook (cancel contract with
`exp_to_drop`), with `block_drops` taking the removal-path
experience sample and `player_destroyed_block` completing the AFTER
half (it carries the removed block entity); the per-player tick
flush is the backstop. The wiring lives in `mod/src/hooks.rs` /
`mod/src/lib.rs`; the public API is unchanged, and
PlayerBlockBreakEvents BEFORE / AFTER plus the block-experience
callback now fire on Sunrise. The quarantine entry was removed from
`mod/sunrise-quarantine.toml`; the helper source stays in `mod/src/`
unused. The two snapshot support modules (`pluto-break-context`,
`pluto-break-context-access`) remain in the shipped manifest but are
dormant: their only consumer was the removed head, and the note they
record lives in the game crate, which the mod-crate bridge cannot
read.

Residuals at this pin: the BEFORE context's `mined_block_entity` is
None (no pre-destroy block-entity read reaches the bridge; the AFTER
context receives the real compound from `player_destroyed_block`);
`may_build` keeps the contract default (no server-side game-mode
read at this pin; `creative` comes from the tick aim memory); queued
extra breaks are recorded, but the drain has no break-capable level
seam at this pin; `living_destroy_block` cancels have no pure
consumer (PlayerBlockBreakEvents is player-only, as on the canonical
line), so that hook is not wired. Verification: `cargo +1.99.1
check --lib` clean and `cargo +1.99.1 test --lib` in `mod/` — 373
passed, 0 failed (agent-side, private target dir). The package gate
(`cargo sunrise-mod check`) is PC-side and was not run for this
change.

## Addendum 2026-11-29 — WorldOps A9 remainder connected via the bridge

The mock audit's finding A9 (the WorldOps methods still answering
trait defaults through the bridge's HostWorld) is connected at the
same pin **ba1f24e4ad41** through mod_api, in `mod/src/hooks.rs`
only; the public API is unchanged. Connected: `light`
(`LevelRef::brightness` for the Block and Sky layers),
`random_float` (`LevelRef::with_random`, the level's live
`Level.getRandom` stream), `break_block`
(`LevelRef::destroy_block`, drops spawned in the level),
`summon_entity` (`LevelRef::summon`, the new entity's network id),
`explode` (`LevelRef::explode` with default settings),
`send_particles` (`LevelRef::send_particles` by registered
particle key), `block_entity_data` (the block entity handle's
`data`, saved without identity/position metadata) and
`merge_block_entity_data` (the handle's `merge_data`, which loads,
marks changed and sends the block update). `set_block_state_queued`
is connected as an immediate write: this bridge queues no block
actions (a break lands at once), so the write still lands after any
break asked for earlier in the same callback, which is the ordering
the method exists to guarantee.

Four methods stay at their defaults — no mod_api surface serves
them at the pin, so they are upstream-gap material, not bridge
work: `schedule_block_tick` (scheduling exists only on the
LevelWriteHost handed to Part dispatches; `LevelRef::block_tick`
runs a block's tick now, with no delay or block name, and the pure
pending-tick queue has no drain seam this crate can reach),
`use_block` (no use re-dispatch — `useItemOn`/`useWithoutItem` —
on LevelRef or ServerHost), `brush_block` and
`brush_fallback_sound` (no brush surface in mod_api at all; the
game-side brush queue is not callable from this crate and its
flush, `pluto-brush-flush`, is quarantined above).

## Addendum 2026-11-29 - client resource backend (audit A14): no route at pin ba1f24e4

The pure resource loader's client backend (`ResourceManagerHelper::
read_client_resource` / `read_client_image`) stays uninstalled on
Sunrise: the readers keep answering None. Contract check at the pin
found no host surface that can serve the contract — arbitrary
`assets/<namespace>/<path>` byte reads over the merged pack view at
any time, plus decoded RGBA for `textures/...png`:

- No host trait offers a raw resource read (checked the vocab host
  traits and `ClientReloadHost`, vocab `src/world/phase.rs:306`,
  which serves published render assets — models, sprites, prepared
  items — not file bytes).
- The one asset-reading surface, a reload listener's `prepare`
  context (vocab `src/client/client_reload.rs:44-61`), is scoped to
  a single `FileToIdConverter` directory per listener, and a
  converter requires a non-empty directory (vocab
  `src/content/file_to_id_converter.rs`: an empty directory is
  invalid), so no listener can see the whole merged view; it is
  also prepare-time only, and no PNG decode surface exists for the
  image half.

Upstream-gap candidate (not filed): a client merged-view resource
read on a host trait — bytes for an arbitrary asset path, and a
decoded-image read for textures — usable outside reload prepare.
When such a surface ships, install the backend with
`set_client_resource_backend` from the bridge's client reload hook
and delete this entry.

## Addendum 2026-11-29 - movement-table: caller retarget refused by the weave plan, re-quarantined

The `movement-table` row above went back to NR. The caller retarget
(a RETURN mixin on `MotionResources::load_with_conditions`, the
sole runtime caller of `MovementProperties::bind`) passed every
agent-side suite but failed the PC weave-plan check
(E_MIXIN_NOT_REPLACEABLE, v1.1.0 gate stage 3): every native-mixin
target must appear in the build's replaceable-function index
(functions.json), and `load_with_conditions` is not in it — it sits
in sunrise_client_lib, a crate below the game crate, whose only
indexed functions are the #[replaceable]-marked ones, and no
MotionResources function is indexed at all. The pin-route audit had
verified the target in internals.json, a different index (staged
signatures); presence there does not make a function copyable.
Verified against the pin's functions.json copy: of all 26 mixin
targets in the shipped manifest, movement-table was the only one
absent. The one indexed caller further up,
`sunrise_client::game::resource_load::gameplay_tables`, was not
taken: GameplayTables' fields are pub(super), so helper reach from
a patch copy is not desk-verifiable, and its body (thread::scope,
closures, `?` throughout) is the documented
E_UNSUPPORTED_CONTROL_FLOW risk class for RETURN copies. The entry
sits in sunrise-quarantine.toml in its retargeted form; the
movement-apply support module and both helpers stay in the shipped
manifest, ready for the pin where upstream indexes or marks the
motion load path (the reach ask is #5934; the functions-index gap
for the load path is the same family). Until then the pure
movement registry stays callable and inert on Sunrise.

Second refusal, same gate: with the mixin quarantined the plan ran
one phase further and refused every target with E_MIXIN_SOURCE
"no module sunrise_client::movement_properties" — the retarget
commit had also moved the movement-apply support module from the
crate root (crates/sunrise-world/src/lib.rs, its shipped placement)
into crates/sunrise-world/src/movement_properties.rs, and the plan
resolves a support module's destination from its file: a non-root
file of a lower crate does not resolve (every other support module
in the manifest names a game-crate file or a crate root). The
module entry is back at the crate root; on un-quarantine it must
move back into movement_properties.rs in the same step, since
apply_bound rewrites BoundMovementProperties' private `states`,
provided the plan supports the placement by then.
