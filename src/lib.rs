//! Waystones (26.4-26.4.0.1) ported to NCLR (Horizon ABI 1 WASM `.hmod`).
//!
//! Architecture:
//! - `catalog.rs`: declarative registry of all 31 blocks and 19 standalone items matching
//!   the extracted `assets/waystones/` and `data/waystones/` resources.
//! - `storage.rs`: world-scoped (`stones.tsv`, `players.tsv`) and global (`config.tsv`)
//!   persistence via Horizon's `world_data_files()` / `data_files()` APIs.
//! - `protocol.rs`: typed `PayloadCodec` client <-> server messages for the selection and
//!   editing UI screens.
//! - `server.rs`: authoritative server gameplay logic (two-block stone placement/removal,
//!   Waystones, colored Sharestone networks, one-way Portstones, Warp Plates + Shards,
//!   Warp Stones, Blank/Bound/Return/Warp/Portal Scrolls, Warp Portals, Fleeting Memorials,
//!   XP level costs, cooldowns, and `/waystones` commands).
//! - `ui.rs`: native Horizon widget screens (`SelectUi` and `EditUi`) plus client-side
//!   ambient portal particles around active stones.

mod catalog;
mod protocol;
mod server;
mod storage;
mod ui;

use mod_api::{
    BlockChangedEvent, BlockPart, BlockState, BlocksEvent, ClientHost, ClientTickPostEvent, Flow,
    HookId, Hooks, HostSide, InteractionResult, ItemPart, ItemsEvent, LevelHost,
    OnBlockPlacedByEvent, PlayerDestroyedBlockEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RunModCommandEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ServerAboutToStartEvent, ServerHost, ServerStoppedEvent, ServerStoppingEvent, ServerTickEvent,
    ServerTickPhase, StateForPlacementEvent, UseItemEvent, UseOnEvent, UseWithoutItemEvent,
    WorldLifecycleEvent,
};

#[derive(Default)]
pub struct WaystonesMod;

#[mod_api::horizon_mod]
impl Hooks for WaystonesMod {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        server::register(r);
        let keys = server::keys();

        for (spec, &(_, block_key)) in catalog::BLOCKS.iter().zip(keys.blocks.iter()) {
            r.block_part(
                block_key,
                WaystonesBlockPart {
                    two_tall: spec.kind.is_tall(),
                },
            );
        }

        for &(block_spec, item_key) in &keys.block_items {
            r.item_part(
                item_key,
                WaystonesBlockItemPart {
                    block_id: block_spec.id,
                },
            );
        }

        for (spec, &(_, item_key)) in catalog::ITEMS.iter().zip(keys.items.iter()) {
            r.item_part(
                item_key,
                WaystonesItemPart {
                    item_id: spec.id,
                    kind: spec.kind,
                },
            );
        }
    }

    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        catalog::declare_blocks(event.blocks);
    }

    fn items(&self, _ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        catalog::declare_items(event.items);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        server::declare_commands(event.commands);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        server::run_command(host, event)
    }

    fn server_about_to_start(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut ServerAboutToStartEvent,
    ) {
        server::reset_world_state();
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        server::flush_if_dirty(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        server::reset_world_state();
    }

    fn world_lifecycle(&self, host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
        if matches!(
            event.phase,
            mod_api::WorldPhase::WorldCloseFinal | mod_api::WorldPhase::WorldCloseFailed
        ) {
            server::flush_if_dirty(host);
            server::reset_world_state();
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server::tick(host);
        }
    }

    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        server::on_player_destroyed_block(host, event.pos);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        server::on_block_changed(level, event);
    }

    // ── Client UI & ambient particles ─────────────────────────────────────

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        ui::screen_render_post(host, event);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_button_pressed_pre(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_button_released_pre(host, event)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_dragged_pre(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_scrolled_pre(host, event)
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        ui::screen_key_pressed_pre(host, event)
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        ui::screen_char_typed_pre(host, event)
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, event: &mut ClientTickPostEvent) {
        ui::client_tick_post(host, server::tokens(), event);
    }
}

/// Block behaviour shared by all 31 Waystones blocks:
/// - `state_for_placement`: prevents placing 2-block tall stones when the cell above is obstructed.
/// - `use_without_item`: activates/opens the stone's selection or edit screen.
struct WaystonesBlockPart {
    two_tall: bool,
}

impl BlockPart for WaystonesBlockPart {
    fn block_subscribed(&self) -> &'static [Option<HookId>] {
        if self.two_tall {
            &[Some(HookId::StateForPlacement), Some(HookId::UseWithoutItem)]
        } else {
            &[Some(HookId::UseWithoutItem)]
        }
    }

    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent,
    ) -> Option<Option<BlockState>> {
        if !self.two_tall {
            return None;
        }
        if server::room_above(level, event.context.pos) {
            None
        } else {
            Some(None)
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        server::handle_block_interact(host, click.player, click.pos)
            .then_some(InteractionResult::Success)
    }
}

/// Block-item behaviour: registers placed Waystones blocks and spawns their upper half.
struct WaystonesBlockItemPart {
    block_id: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for WaystonesBlockItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent) {
        if let Some(player) = event.placer {
            server::on_block_placed(host, self.block_id, player, event.pos);
        }
    }
}

/// Standalone item behaviour for Warp Stones, Scrolls, Shards, Twinbound Feather, and Epitaph.
struct WaystonesItemPart {
    item_id: &'static str,
    kind: catalog::ItemKind,
}

#[mod_api::horizon_part]
impl ItemPart for WaystonesItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        server::handle_item_use(host, self.item_id, self.kind, event.player)
            .then_some(InteractionResult::Success)
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        server::handle_item_use_on(host, self.item_id, self.kind, event.player, event.pos)
            .then_some(InteractionResult::Success)
    }
}
