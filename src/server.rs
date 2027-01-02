//! Authoritative server logic for Waystones (NCLR ABI 1 WASM).
//!
//! Covers:
//! - All 10 Waystone variants (activation, naming, global/personal visibility, XP cost, cooldowns)
//! - All 8 colored Sharestone networks + Ruined Sharestone
//! - All 9 one-way Portstone variants
//! - Warp Plates + Dormant / Attuned / Crumbling Attuned Shards + step-on auto-warp
//! - Temporary Warp Portals opened by Portal Scrolls
//! - Fleeting Memorials & Epitaphs
//! - All 9 Warp Stones, Blank/Bound/Return/Warp/Portal Scrolls, and Twinbound Feather
//! - `/waystones` administration & travel command suite

use crate::catalog::{self, BlockKind, BlockSpec, ItemKind};
use crate::protocol::{
    ChannelTokens, ForgetWaystoneMsg, OpenEditMsg, OpenSelectMsg, RequestEditMsg,
    RequestTeleportMsg, SaveEditMsg, WaystoneEntryMsg, CH_FORGET, CH_OPEN_EDIT, CH_OPEN_SELECT,
    CH_REQUEST_EDIT, CH_SAVE_EDIT, CH_TELEPORT, join_u64, split_u64,
};
use crate::storage::{self, ModConfig, StoneRecord, WorldData};
use mod_api::{
    BlockChangedEvent, BlockKey, BlockUpdateFlags, Command, CommandArgumentValue,
    CommandSource, Flow, IPayloadContext, ItemKey, LevelDimension, LevelHost, LevelRef, PayloadId,
    PlayerRef, Registrar, RunModCommandEvent, ServerHost, SoundSource, Text,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

pub const ORIGIN_WAYSTONE: i32 = 0;
pub const ORIGIN_SHARESTONE: i32 = 1;
pub const ORIGIN_PORTSTONE: i32 = 2;
pub const ORIGIN_WARP_STONE: i32 = 3;
pub const ORIGIN_WARP_SCROLL: i32 = 4;
pub const ORIGIN_PORTAL_SCROLL: i32 = 5;

pub struct Keys {
    pub blocks: Vec<(&'static str, BlockKey)>,
    pub block_items: Vec<(&'static BlockSpec, ItemKey)>,
    pub items: Vec<(&'static str, ItemKey)>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();
static TOKENS: OnceLock<ChannelTokens> = OnceLock::new();

struct ServerState {
    loaded: bool,
    dirty: bool,
    data: WorldData,
    config: ModConfig,
    /// Player UUID -> tick when regular cooldown expires.
    cooldowns: HashMap<u128, i64>,
    /// Player UUID -> tick when warp stone cooldown expires.
    warp_stone_cooldowns: HashMap<u128, i64>,
    /// Player UUID -> tick when warp plate / portal re-trigger immunity expires.
    trigger_immunity: HashMap<u128, i64>,
    /// Player UUID -> (dim, plate_pos, standing_since_tick).
    plate_stand: HashMap<u128, (String, [i32; 3], i64)>,
    /// Player UUID -> most recently interacted stone id (for commands).
    recent_stone: HashMap<u128, u64>,
    /// Player UUID -> active selection screen origin mode.
    open_mode: HashMap<u128, i32>,
    /// Player UUID -> sharestone network filter if opened from a sharestone.
    open_network: HashMap<u128, String>,
    /// Player UUID -> item id to consume on teleport (for scroll origins).
    open_item: HashMap<u128, String>,
    /// Deferred block-cleanup commands (e.g. removing companion upper/lower half at tick end).
    deferred_air: Vec<(String, [i32; 3])>,
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            loaded: false,
            dirty: false,
            data: WorldData::default(),
            config: ModConfig::default(),
            cooldowns: HashMap::new(),
            warp_stone_cooldowns: HashMap::new(),
            trigger_immunity: HashMap::new(),
            plate_stand: HashMap::new(),
            recent_stone: HashMap::new(),
            open_mode: HashMap::new(),
            open_network: HashMap::new(),
            open_item: HashMap::new(),
            deferred_air: Vec::new(),
        }
    }
}

static STATE: Mutex<Option<ServerState>> = Mutex::new(None);
static TICK: AtomicI64 = AtomicI64::new(0);

fn with_state<R>(f: impl FnOnce(&mut ServerState) -> R) -> Option<R> {
    let mut guard = STATE.lock().ok()?;
    let st = guard.get_or_insert_with(ServerState::default);
    Some(f(st))
}

pub fn keys() -> &'static Keys {
    KEYS.get().expect("waystones keys registered")
}

pub fn tokens() -> Option<&'static ChannelTokens> {
    TOKENS.get()
}

pub fn register(r: &mut dyn Registrar) {
    let mut blocks = Vec::with_capacity(catalog::BLOCKS.len());
    let mut block_items = Vec::new();
    for spec in catalog::BLOCKS {
        blocks.push((spec.id, r.block_key(spec.id)));
        if spec.has_item {
            block_items.push((spec, r.item_key(spec.id)));
        }
    }
    let mut items = Vec::with_capacity(catalog::ITEMS.len());
    for spec in catalog::ITEMS {
        items.push((spec.id, r.item_key(spec.id)));
    }
    let _ = KEYS.set(Keys {
        blocks,
        block_items,
        items,
    });

    crate::ui::set_portal_particle(r.particle_key("minecraft:portal"));

    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let open_select = view.play_to_client_typed::<OpenSelectMsg>(
        PayloadId(CH_OPEN_SELECT.into()),
        crate::ui::on_open_select,
    );
    let open_edit = view.play_to_client_typed::<OpenEditMsg>(
        PayloadId(CH_OPEN_EDIT.into()),
        crate::ui::on_open_edit,
    );
    let teleport = view.play_to_server_typed::<RequestTeleportMsg>(
        PayloadId(CH_TELEPORT.into()),
        on_teleport_msg,
    );
    let save_edit = view.play_to_server_typed::<SaveEditMsg>(
        PayloadId(CH_SAVE_EDIT.into()),
        on_save_edit_msg,
    );
    let forget = view.play_to_server_typed::<ForgetWaystoneMsg>(
        PayloadId(CH_FORGET.into()),
        on_forget_msg,
    );
    let request_edit = view.play_to_server_typed::<RequestEditMsg>(
        PayloadId(CH_REQUEST_EDIT.into()),
        on_request_edit_msg,
    );
    let _ = TOKENS.set(ChannelTokens {
        open_select,
        open_edit,
        teleport,
        save_edit,
        forget,
        request_edit,
    });
}

pub fn declare_commands(out: &mut Vec<Command>) {
    out.push(Command::new("waystones"));
    out.push(Command::new("waystones help"));
    out.push(Command::new("waystones list"));
    out.push(Command::new("waystones tp <name:text>"));
    out.push(Command::new("waystones name <name:text>"));
    out.push(Command::new("waystones global"));
    out.push(Command::new("waystones remove"));
    out.push(Command::new("waystones config"));
    out.push(Command::new("waystones config cooldown <value:integer>"));
    out.push(Command::new("waystones config warpstone <value:integer>"));
    out.push(Command::new("waystones config crossdim <value:word>"));
    out.push(Command::new("waystones config xpcost <value:word>"));
}

// ── Lifecycle & Persistence ──────────────────────────────────────────────

pub fn reset_world_state() {
    let _ = with_state(|st| {
        st.loaded = false;
        st.dirty = false;
        st.data = WorldData::default();
        st.cooldowns.clear();
        st.warp_stone_cooldowns.clear();
        st.trigger_immunity.clear();
        st.plate_stand.clear();
        st.recent_stone.clear();
        st.open_mode.clear();
        st.open_network.clear();
        st.open_item.clear();
        st.deferred_air.clear();
    });
}

fn ensure_loaded(host: &mut dyn ServerHost) {
    let already = with_state(|st| st.loaded).unwrap_or(true);
    if already {
        return;
    }
    let data = storage::load_world(host);
    let cfg = storage::load_config(host);
    let _ = with_state(|st| {
        st.data = data;
        st.config = cfg;
        st.loaded = true;
        st.dirty = false;
    });
}

fn save_now(host: &mut dyn ServerHost) {
    let snap = with_state(|st| {
        if !st.loaded {
            return None;
        }
        st.dirty = false;
        Some((st.data.clone(), st.config))
    })
    .flatten();
    if let Some((data, cfg)) = snap {
        storage::save_world(host, &data);
        storage::save_config(host, &cfg);
    }
}

pub fn flush_if_dirty(host: &mut dyn ServerHost) {
    let need = with_state(|st| st.loaded && st.dirty).unwrap_or(false);
    if need {
        save_now(host);
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────

fn dim_of(host: &dyn ServerHost, player: PlayerRef) -> Option<String> {
    player.level(host)?.dimension().id(host)
}

fn dimension_id(dim: LevelDimension) -> String {
    dim.key().to_string()
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, msg: &str) {
    for line in msg.lines() {
        let _ = player.tell(host, Text::literal(line.to_string()));
    }
}

fn action_bar(host: &mut dyn ServerHost, player: PlayerRef, msg: &str) {
    let _ = player.action_bar(host, Text::literal(msg.to_string()));
}

fn run_cmd(host: &mut dyn ServerHost, cmd: &str) -> bool {
    host.commands().run_command(cmd)
}

fn is_creative(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let Some(name) = player.name(host) else {
        return false;
    };
    run_cmd(host, &format!("execute if entity {name}[gamemode=creative]"))
}

fn has_xp_levels(host: &mut dyn ServerHost, player: PlayerRef, cost: i32) -> bool {
    if cost <= 0 {
        return true;
    }
    let Some(name) = player.name(host) else {
        return false;
    };
    run_cmd(host, &format!("execute if entity {name}[level={cost}..]"))
}

fn consume_one_item(host: &mut dyn ServerHost, player: PlayerRef, item_id: &str) -> bool {
    if is_creative(host, player) {
        return true;
    }
    let Some(name) = player.name(host) else {
        return false;
    };
    run_cmd(host, &format!("clear {name} {item_id} 1"))
}

fn give_one_item(host: &mut dyn ServerHost, player: PlayerRef, item_id: &str) -> bool {
    let Some(name) = player.name(host) else {
        return false;
    };
    run_cmd(host, &format!("give {name} {item_id} 1"))
}

fn set_block_state_str(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], state_str: &str) {
    let Some(state) = host.block_state_id(state_str) else {
        return;
    };
    let Some(level) = host.level(dim) else {
        return;
    };
    let _ = level.set_block(
        host,
        pos,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    );
}

fn block_id_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

fn facing_toward_player(player_pos: [f64; 3], block_pos: [i32; 3]) -> &'static str {
    let dx = player_pos[0] - (block_pos[0] as f64 + 0.5);
    let dz = player_pos[2] - (block_pos[2] as f64 + 0.5);
    if dx.abs() > dz.abs() {
        if dx >= 0.0 { "east" } else { "west" }
    } else if dz >= 0.0 {
        "south"
    } else {
        "north"
    }
}

fn state_string_for(spec: &BlockSpec, facing: &str, half: &str, seen: bool) -> String {
    match spec.kind {
        BlockKind::Waystone => {
            let s = if seen { "true" } else { "false" };
            format!("{}[facing={facing},half={half},seen={s}]", spec.id)
        }
        BlockKind::Sharestone
        | BlockKind::RuinedSharestone
        | BlockKind::Portstone
        | BlockKind::WarpPortal => {
            format!("{}[facing={facing},half={half}]", spec.id)
        }
        BlockKind::FleetingMemorial => format!("{}[facing={facing}]", spec.id),
        BlockKind::WarpPlate => format!("{}[status=empty]", spec.id),
    }
}

fn set_tall_block_states(
    host: &mut dyn ServerHost,
    dim: &str,
    lower: [i32; 3],
    spec: &BlockSpec,
    facing: &str,
    seen: bool,
) {
    let low_str = state_string_for(spec, facing, "lower", seen);
    set_block_state_str(host, dim, lower, &low_str);
    if spec.kind.is_tall() {
        let up_str = state_string_for(spec, facing, "upper", seen);
        set_block_state_str(host, dim, [lower[0], lower[1] + 1, lower[2]], &up_str);
    }
}

/// Resolve the lower block position if `pos` is either half of a two-block stone.
fn resolve_stone_base(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<([i32; 3], &'static BlockSpec)> {
    let id = block_id_at(host, level, pos)?;
    let spec = catalog::block_spec(&id)?;
    if !spec.kind.is_tall() {
        return Some((pos, spec));
    }
    if level.block_property(host, pos, "half").as_deref() == Some("upper") {
        let below = [pos[0], pos[1] - 1, pos[2]];
        if block_id_at(host, level, below).as_deref() == Some(spec.id) {
            return Some((below, spec));
        }
        return None;
    }
    Some((pos, spec))
}

fn unique_name(stones: &[StoneRecord], base: &str, skip_id: Option<u64>) -> String {
    let base = storage::sanitize(base);
    let base = if base.is_empty() {
        "未命名传送石碑".to_string()
    } else {
        base
    };
    let mut candidate = base.clone();
    let mut n = 2usize;
    while stones
        .iter()
        .any(|s| Some(s.id) != skip_id && s.name.eq_ignore_ascii_case(&candidate))
    {
        candidate = format!("{base} {n}");
        n += 1;
    }
    candidate
}

fn xp_cost_for(
    cfg: &ModConfig,
    from_dim: &str,
    from_pos: Option<[f64; 3]>,
    target: &StoneRecord,
    free_source: bool,
) -> i32 {
    if free_source || !cfg.xp_cost_enabled {
        return 0;
    }
    if target.dim != from_dim {
        return cfg.xp_cost_cross_dim.max(0);
    }
    if cfg.xp_blocks_per_level <= 0 {
        return 0;
    }
    let Some(at) = from_pos else {
        return 0;
    };
    let dx = target.x as f64 + 0.5 - at[0];
    let dz = target.z as f64 + 0.5 - at[2];
    let dist = (dx * dx + dz * dz).sqrt();
    ((dist / cfg.xp_blocks_per_level as f64).floor() as i32).min(cfg.xp_max_level_cost.max(0))
}

fn activate_for_player(data: &mut WorldData, uuid: u128, stone_id: u64) -> bool {
    let mem = data.players.entry(uuid).or_default();
    mem.last_waystone = Some(stone_id);
    if !mem.activated_ids.contains(&stone_id) {
        mem.activated_ids.push(stone_id);
        true
    } else {
        false
    }
}

fn player_knows(data: &WorldData, uuid: u128, stone: &StoneRecord) -> bool {
    if !stone.activated {
        return false;
    }
    if stone.global {
        return true;
    }
    if stone.owner == uuid {
        return true;
    }
    data.players
        .get(&uuid)
        .is_some_and(|m| m.activated_ids.contains(&stone.id))
}

// ── Placement & Breaking Hooks ───────────────────────────────────────────

pub fn room_above(level: &dyn LevelHost, pos: mod_api::BlockPos) -> bool {
    let Some(above) = level.block_state([pos.x, pos.y + 1, pos.z]) else {
        return true;
    };
    level
        .block_in_tag(above.block(), "minecraft:replaceable")
        .unwrap_or(true)
}

pub fn on_block_placed(
    host: &mut dyn ServerHost,
    block_id: &'static str,
    placer: PlayerRef,
    pos: [i32; 3],
) {
    ensure_loaded(host);
    let Some(spec) = catalog::block_spec(block_id) else {
        return;
    };
    let Some(dim) = dim_of(host, placer) else {
        return;
    };
    let uuid = placer.uuid();
    let player_pos = placer.entity().position(host).unwrap_or([
        pos[0] as f64 + 0.5,
        pos[1] as f64,
        pos[2] as f64 + 0.5,
    ]);
    let facing = facing_toward_player(player_pos, pos);

    // Register block in world store and place companion upper half if tall.
    let Some((record, open_edit_after)) = with_state(|st| {
        // Deduplicate if somehow already registered at this coord.
        if let Some(existing) = st
            .data
            .stones
            .iter()
            .find(|s| s.dim == dim && s.pos() == pos)
            .cloned()
        {
            return (existing, false);
        }
        let id = st.data.next_id;
        st.data.next_id = st.data.next_id.saturating_add(1);
        let base = format!("{} #{}", spec.label, st.data.stones.len() + 1);
        let name = unique_name(&st.data.stones, &base, None);
        let auto_activated = matches!(
            spec.kind,
            BlockKind::Waystone
                | BlockKind::Sharestone
                | BlockKind::WarpPlate
                | BlockKind::FleetingMemorial
        );
        let global = match spec.kind {
            BlockKind::Sharestone => true,
            BlockKind::Waystone => st.config.global_by_default,
            _ => false,
        };
        let rec = StoneRecord {
            id,
            dim: dim.clone(),
            x: pos[0],
            y: pos[1],
            z: pos[2],
            block_id: spec.id.to_string(),
            name,
            owner: uuid,
            activated: auto_activated,
            global,
            facing: facing.to_string(),
            paired_target: None,
            expires_at_tick: 0,
        };
        if spec.kind == BlockKind::Waystone {
            activate_for_player(&mut st.data, uuid, id);
        }
        if matches!(
            spec.kind,
            BlockKind::Waystone | BlockKind::Sharestone | BlockKind::WarpPlate
        ) {
            st.data.stones.push(rec.clone());
            st.recent_stone.insert(uuid, id);
            st.dirty = true;
        }
        let should_edit = matches!(spec.kind, BlockKind::Waystone | BlockKind::Sharestone);
        (rec, should_edit)
    }) else {
        return;
    };

    if spec.kind.is_tall() {
        set_tall_block_states(host, &dim, pos, spec, facing, record.activated);
    } else if spec.kind == BlockKind::WarpPlate {
        set_block_state_str(host, &dim, pos, "waystones:warp_plate[status=empty]");
    }

    save_now(host);

    if open_edit_after {
        send_open_edit(host, placer, &record);
    } else if spec.kind == BlockKind::Portstone {
        action_bar(host, placer, "已放置传送石座（右键可单向传送）");
    } else if spec.kind == BlockKind::WarpPlate {
        action_bar(host, placer, "已放置传送石盘（用沉眠碎片右键绑定，再用共鸣碎片链接到另一块石盘）");
    } else if spec.kind == BlockKind::RuinedSharestone {
        action_bar(host, placer, "破损共享石碑：可用宝石材料合成为对应颜色的共享石碑");
    }
}

pub fn on_block_changed(level: &dyn LevelHost, event: &BlockChangedEvent) {
    let was = event.old.block();
    if event.new.block() == was {
        return;
    }
    let Some((block_id, _)) = keys().blocks.iter().find(|(_, k)| *k == was) else {
        return;
    };
    let Some(spec) = catalog::block_spec(block_id) else {
        return;
    };
    let dim = dimension_id(event.dimension);
    let pos = [event.pos.x, event.pos.y, event.pos.z];

    let mut companion: Option<[i32; 3]> = None;
    let mut base_pos = pos;
    if spec.kind.is_tall() {
        let above = [pos[0], pos[1] + 1, pos[2]];
        let below = [pos[0], pos[1] - 1, pos[2]];
        if level.block_state(above).is_some_and(|s| s.block() == was) {
            companion = Some(above);
            base_pos = pos;
        } else if level.block_state(below).is_some_and(|s| s.block() == was) {
            companion = Some(below);
            base_pos = below;
        }
    }

    let _ = with_state(|st| {
        if let Some(comp) = companion {
            st.deferred_air.push((dim.clone(), comp));
        }
        let before = st.data.stones.len();
        st.data
            .stones
            .retain(|s| !(s.dim == dim && (s.pos() == base_pos || s.pos() == pos)));
        if st.data.stones.len() != before {
            st.dirty = true;
        }
    });
}

pub fn on_player_destroyed_block(host: &mut dyn ServerHost, pos: [i32; 3]) {
    ensure_loaded(host);
    let Some(player) = host.players().acting_player() else {
        return;
    };
    let Some(dim) = dim_of(host, player) else {
        return;
    };
    let removed = with_state(|st| {
        let below = [pos[0], pos[1] - 1, pos[2]];
        let mut removed_rec = None;
        st.data.stones.retain(|s| {
            let hit = s.dim == dim && (s.pos() == pos || s.pos() == below);
            if hit {
                removed_rec = Some(s.clone());
            }
            !hit
        });
        if removed_rec.is_some() {
            st.dirty = true;
        }
        removed_rec
    })
    .flatten();

    if let Some(rec) = removed {
        if rec.kind().is_tall() {
            let other = if rec.pos() == pos {
                [pos[0], pos[1] + 1, pos[2]]
            } else {
                rec.pos()
            };
            let _ = with_state(|st| st.deferred_air.push((dim.clone(), other)));
        }
        save_now(host);
        action_bar(host, player, &format!("已移除「{}」", rec.name));
    }
}

// ── Block Right-Click Interaction ────────────────────────────────────────

pub fn handle_block_interact(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    pos: [i32; 3],
) -> bool {
    ensure_loaded(host);
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let Some(level) = player.level(host) else {
        return false;
    };
    let Some((base_pos, spec)) = resolve_stone_base(host, level, pos) else {
        return false;
    };
    let Some(dim) = dim_of(host, player) else {
        return false;
    };
    let sneak = player.entity().is_shift_key_down(host).unwrap_or(false);

    match spec.kind {
        BlockKind::Waystone => {
            let facing = level
                .block_property(host, base_pos, "facing")
                .unwrap_or_else(|| "north".to_string());
            let Some((rec, newly_activated)) = with_state(|st| {
                let idx = match st
                    .data
                    .stones
                    .iter()
                    .position(|s| s.dim == dim && s.pos() == base_pos)
                {
                    Some(i) => i,
                    None => {
                        let id = st.data.next_id;
                        st.data.next_id = st.data.next_id.saturating_add(1);
                        let base = format!("{} #{}", spec.label, st.data.stones.len() + 1);
                        let name = unique_name(&st.data.stones, &base, None);
                        st.data.stones.push(StoneRecord {
                            id,
                            dim: dim.clone(),
                            x: base_pos[0],
                            y: base_pos[1],
                            z: base_pos[2],
                            block_id: spec.id.to_string(),
                            name,
                            owner: player_uuid,
                            activated: true,
                            global: st.config.global_by_default,
                            facing: facing.clone(),
                            paired_target: None,
                            expires_at_tick: 0,
                        });
                        st.dirty = true;
                        st.data.stones.len() - 1
                    }
                };
                let sid = st.data.stones[idx].id;
                let was_active = st.data.stones[idx].activated;
                st.data.stones[idx].activated = true;
                let newly = !was_active | activate_for_player(&mut st.data, player_uuid, sid);
                st.recent_stone.insert(player_uuid, sid);
                st.dirty = true;
                (st.data.stones[idx].clone(), newly)
            }) else {
                return false;
            };

            set_tall_block_states(host, &dim, base_pos, spec, &rec.facing, true);
            save_now(host);

            if newly_activated {
                play_chime(host, player, base_pos);
                tell(host, player, &format!("已激活传送石碑：「{}」", rec.name));
            }
            if sneak {
                send_open_edit(host, player, &rec);
            } else {
                open_select_screen(host, player, ORIGIN_WAYSTONE, Some(&rec), None, None);
            }
            true
        }
        BlockKind::Sharestone => {
            let facing = level
                .block_property(host, base_pos, "facing")
                .unwrap_or_else(|| "north".to_string());
            let rec = with_state(|st| {
                let idx = match st
                    .data
                    .stones
                    .iter()
                    .position(|s| s.dim == dim && s.pos() == base_pos)
                {
                    Some(i) => i,
                    None => {
                        let id = st.data.next_id;
                        st.data.next_id = st.data.next_id.saturating_add(1);
                        let base = format!("{} #{}", spec.label, st.data.stones.len() + 1);
                        let name = unique_name(&st.data.stones, &base, None);
                        st.data.stones.push(StoneRecord {
                            id,
                            dim: dim.clone(),
                            x: base_pos[0],
                            y: base_pos[1],
                            z: base_pos[2],
                            block_id: spec.id.to_string(),
                            name,
                            owner: player_uuid,
                            activated: true,
                            global: true,
                            facing: facing.clone(),
                            paired_target: None,
                            expires_at_tick: 0,
                        });
                        st.dirty = true;
                        st.data.stones.len() - 1
                    }
                };
                let sid = st.data.stones[idx].id;
                st.recent_stone.insert(player_uuid, sid);
                st.data.stones[idx].clone()
            })
            .unwrap();
            save_now(host);

            if sneak {
                send_open_edit(host, player, &rec);
            } else {
                open_select_screen(
                    host,
                    player,
                    ORIGIN_SHARESTONE,
                    Some(&rec),
                    Some(spec.network),
                    None,
                );
            }
            true
        }
        BlockKind::RuinedSharestone => {
            action_bar(host, player, "破损共享石碑已失效，可合成为其他颜色的共享石碑。");
            true
        }
        BlockKind::Portstone => {
            open_select_screen(host, player, ORIGIN_PORTSTONE, None, None, None);
            true
        }
        BlockKind::WarpPlate => {
            let info = with_state(|st| {
                let plate = st
                    .data
                    .stones
                    .iter()
                    .find(|s| s.dim == dim && s.pos() == base_pos)?;
                let target_name = plate.paired_target.and_then(|tid| {
                    st.data
                        .stones
                        .iter()
                        .find(|t| t.id == tid)
                        .map(|t| t.name.clone())
                });
                Some((plate.clone(), target_name))
            })
            .flatten();

            if let Some((plate, target_name)) = info {
                if sneak {
                    send_open_edit(host, player, &plate);
                } else if let Some(tname) = target_name {
                    action_bar(
                        host,
                        player,
                        &format!("传送石盘「{}」→ 目标：「{}」（站在上面 1.5 秒即可传送）", plate.name, tname),
                    );
                } else {
                    action_bar(
                        host,
                        player,
                        &format!("传送石盘「{}」尚未绑定目标（用沉眠碎片右键石盘可制作共鸣碎片）", plate.name),
                    );
                }
            }
            true
        }
        BlockKind::WarpPortal => {
            let target_id = with_state(|st| {
                st.data
                    .stones
                    .iter()
                    .find(|s| s.dim == dim && s.pos() == base_pos)
                    .and_then(|s| s.paired_target)
            })
            .flatten();
            if let Some(tid) = target_id {
                execute_teleport(host, player, tid, ORIGIN_WAYSTONE, true);
            } else {
                action_bar(host, player, "此传送门的目标已失效。");
            }
            true
        }
        BlockKind::FleetingMemorial => {
            action_bar(host, player, "瞬忆碑：记录此处足迹的纪念石碑。");
            true
        }
    }
}

// ── Item Interactions ────────────────────────────────────────────────────

pub fn handle_item_use_on(
    host: &mut dyn ServerHost,
    item_id: &'static str,
    kind: ItemKind,
    player_uuid: u128,
    pos: [i32; 3],
) -> bool {
    ensure_loaded(host);
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let Some(level) = player.level(host) else {
        return false;
    };
    let Some(dim) = dim_of(host, player) else {
        return false;
    };

    match kind {
        ItemKind::BlankScroll | ItemKind::BoundScroll => {
            let Some((base_pos, spec)) = resolve_stone_base(host, level, pos) else {
                return false;
            };
            if spec.kind != BlockKind::Waystone {
                return false;
            }
            let stone = with_state(|st| {
                st.data
                    .stones
                    .iter()
                    .find(|s| s.dim == dim && s.pos() == base_pos)
                    .cloned()
            })
            .flatten();
            let Some(stone) = stone else {
                action_bar(host, player, "请先右键激活这块传送石碑。");
                return true;
            };
            let _ = with_state(|st| {
                let mem = st.data.players.entry(player_uuid).or_default();
                mem.bound_scroll_target = Some(stone.id);
                st.dirty = true;
            });
            if kind == ItemKind::BlankScroll {
                if consume_one_item(host, player, item_id) {
                    give_one_item(host, player, catalog::BOUND_SCROLL_ID);
                }
            }
            save_now(host);
            play_chime(host, player, base_pos);
            tell(host, player, &format!("卷轴已绑定至传送石碑：「{}」", stone.name));
            true
        }
        ItemKind::DormantShard => {
            let Some((base_pos, spec)) = resolve_stone_base(host, level, pos) else {
                return false;
            };
            if spec.kind != BlockKind::WarpPlate {
                return false;
            }
            let plate = with_state(|st| {
                let idx = match st
                    .data
                    .stones
                    .iter()
                    .position(|s| s.dim == dim && s.pos() == base_pos)
                {
                    Some(i) => i,
                    None => {
                        let id = st.data.next_id;
                        st.data.next_id = st.data.next_id.saturating_add(1);
                        let base = format!("传送石盘 #{}", st.data.stones.len() + 1);
                        let name = unique_name(&st.data.stones, &base, None);
                        st.data.stones.push(StoneRecord {
                            id,
                            dim: dim.clone(),
                            x: base_pos[0],
                            y: base_pos[1],
                            z: base_pos[2],
                            block_id: catalog::WARP_PLATE_ID.to_string(),
                            name,
                            owner: player_uuid,
                            activated: true,
                            global: false,
                            facing: "north".to_string(),
                            paired_target: None,
                            expires_at_tick: 0,
                        });
                        st.data.stones.len() - 1
                    }
                };
                let pid = st.data.stones[idx].id;
                st.data.players.entry(player_uuid).or_default().attuned_plate_target = Some(pid);
                st.dirty = true;
                st.data.stones[idx].clone()
            })
            .unwrap();

            if consume_one_item(host, player, item_id) {
                give_one_item(host, player, catalog::ATTUNED_SHARD_ID);
            }
            set_block_state_str(host, &dim, base_pos, "waystones:warp_plate[status=idle]");
            save_now(host);
            play_chime(host, player, base_pos);
            tell(
                host,
                player,
                &format!("共鸣碎片已调谐至「{}」，右键另一块传送石盘以建立传送链接。", plate.name),
            );
            true
        }
        ItemKind::AttunedShard | ItemKind::CrumblingAttunedShard => {
            let Some((base_pos, spec)) = resolve_stone_base(host, level, pos) else {
                return false;
            };
            if spec.kind != BlockKind::WarpPlate {
                return false;
            }
            let linked = with_state(|st| {
                let target_id = st
                    .data
                    .players
                    .get(&player_uuid)
                    .and_then(|m| m.attuned_plate_target)?;
                let target_name = st
                    .data
                    .stones
                    .iter()
                    .find(|s| s.id == target_id)
                    .map(|s| s.name.clone())?;
                let plate = st
                    .data
                    .stones
                    .iter_mut()
                    .find(|s| s.dim == dim && s.pos() == base_pos)?;
                if plate.id == target_id {
                    return None;
                }
                plate.paired_target = Some(target_id);
                st.dirty = true;
                Some((plate.name.clone(), target_name))
            })
            .flatten();

            match linked {
                Some((from_name, to_name)) => {
                    consume_one_item(host, player, item_id);
                    set_block_state_str(host, &dim, base_pos, "waystones:warp_plate[status=idle]");
                    save_now(host);
                    play_chime(host, player, base_pos);
                    tell(
                        host,
                        player,
                        &format!("已将传送石盘「{}」链接到「{}」，站在石盘上即可自动传送！", from_name, to_name),
                    );
                }
                None => {
                    action_bar(host, player, "请先用沉眠碎片右键另一块传送石盘，再插入此石盘。");
                }
            }
            true
        }
        ItemKind::TwinboundFeather => {
            let Some((base_pos, spec)) = resolve_stone_base(host, level, pos) else {
                return false;
            };
            if !matches!(spec.kind, BlockKind::Waystone | BlockKind::Sharestone) {
                return false;
            }
            let stone = with_state(|st| {
                st.data
                    .stones
                    .iter()
                    .find(|s| s.dim == dim && s.pos() == base_pos)
                    .cloned()
            })
            .flatten();
            if let Some(stone) = stone {
                let _ = with_state(|st| {
                    st.data.players.entry(player_uuid).or_default().bound_scroll_target =
                        Some(stone.id);
                    st.dirty = true;
                });
                save_now(host);
                play_chime(host, player, base_pos);
                tell(host, player, &format!("双生羽毛已绑定到「{}」，右键即可返回。", stone.name));
                return true;
            }
            false
        }
        ItemKind::Epitaph => {
            if let Some((base_pos, _)) = resolve_stone_base(host, level, pos) {
                let stone = with_state(|st| {
                    st.data
                        .stones
                        .iter()
                        .find(|s| s.dim == dim && s.pos() == base_pos)
                        .cloned()
                })
                .flatten();
                if let Some(stone) = stone {
                    send_open_edit(host, player, &stone);
                    return true;
                }
            }
            // Otherwise place a Fleeting Memorial on top of clicked block
            let above = [pos[0], pos[1] + 1, pos[2]];
            if block_id_at(host, level, above).as_deref() == Some("minecraft:air") {
                let player_pos = player.entity().position(host).unwrap_or([
                    above[0] as f64 + 0.5,
                    above[1] as f64,
                    above[2] as f64 + 0.5,
                ]);
                let facing = facing_toward_player(player_pos, above);
                if consume_one_item(host, player, item_id) {
                    set_block_state_str(
                        host,
                        &dim,
                        above,
                        &format!("waystones:fleeting_memorial[facing={facing}]"),
                    );
                    play_chime(host, player, above);
                    action_bar(host, player, "已立下瞬忆碑。");
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

pub fn handle_item_use(
    host: &mut dyn ServerHost,
    item_id: &'static str,
    kind: ItemKind,
    player_uuid: u128,
) -> bool {
    ensure_loaded(host);
    let Some(player) = host.player(player_uuid) else {
        return false;
    };

    match kind {
        ItemKind::WarpStone => {
            let now = TICK.load(Ordering::Relaxed);
            let left = with_state(|st| {
                st.warp_stone_cooldowns
                    .get(&player_uuid)
                    .map_or(0, |&until| ((until - now).max(0) + 19) / 20)
            })
            .unwrap_or(0);
            if left > 0 {
                action_bar(host, player, &format!("传送石冷却中，还需等待 {left} 秒。"));
                return true;
            }
            open_select_screen(host, player, ORIGIN_WARP_STONE, None, None, Some(item_id));
            true
        }
        ItemKind::WarpScroll => {
            open_select_screen(host, player, ORIGIN_WARP_SCROLL, None, None, Some(item_id));
            true
        }
        ItemKind::PortalScroll => {
            open_select_screen(host, player, ORIGIN_PORTAL_SCROLL, None, None, Some(item_id));
            true
        }
        ItemKind::ReturnScroll => {
            let target_id = with_state(|st| {
                st.data
                    .players
                    .get(&player_uuid)
                    .and_then(|m| m.last_waystone)
                    .or_else(|| {
                        st.data
                            .stones
                            .iter()
                            .find(|s| s.kind() == BlockKind::Waystone && player_knows(&st.data, player_uuid, s))
                            .map(|s| s.id)
                    })
            })
            .flatten();
            let Some(tid) = target_id else {
                action_bar(host, player, "你还没有激活过任何传送石碑。");
                return true;
            };
            if execute_teleport(host, player, tid, ORIGIN_WARP_SCROLL, true) {
                consume_one_item(host, player, item_id);
            }
            true
        }
        ItemKind::BoundScroll => {
            let target_id = with_state(|st| {
                st.data
                    .players
                    .get(&player_uuid)
                    .and_then(|m| m.bound_scroll_target)
            })
            .flatten();
            let Some(tid) = target_id else {
                action_bar(host, player, "该卷轴尚未绑定石碑（对石碑右键可绑定）。");
                return true;
            };
            if execute_teleport(host, player, tid, ORIGIN_WARP_SCROLL, true) {
                consume_one_item(host, player, item_id);
            }
            true
        }
        ItemKind::TwinboundFeather => {
            let target_id = with_state(|st| {
                st.data
                    .players
                    .get(&player_uuid)
                    .and_then(|m| m.bound_scroll_target.or(m.last_waystone))
            })
            .flatten();
            let Some(tid) = target_id else {
                action_bar(host, player, "双生羽毛尚未绑定（对传送石碑右键绑定）。");
                return true;
            };
            execute_teleport(host, *player, tid, ORIGIN_WAYSTONE, false);
            true
        }
        ItemKind::BlankScroll => {
            action_bar(host, player, "请手持空白卷轴右键任意传送石碑以绑定。");
            true
        }
        ItemKind::DormantShard => {
            action_bar(host, player, "请手持沉眠碎片右键传送石盘进行调谐。");
            true
        }
        ItemKind::AttunedShard | ItemKind::CrumblingAttunedShard => {
            action_bar(host, player, "请将共鸣碎片右键插入另一块传送石盘中。");
            true
        }
        ItemKind::Epitaph => {
            action_bar(host, player, "右键石碑可编辑名称，右键地面可立下瞬忆碑。");
            true
        }
    }
}

// ── UI Opening & Payload Handlers ────────────────────────────────────────

fn open_select_screen(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    origin_mode: i32,
    current_stone: Option<&StoneRecord>,
    sharestone_network: Option<&str>,
    source_item: Option<&str>,
) {
    let uuid = player.uuid();
    let Some(here_dim) = dim_of(host, player) else {
        return;
    };
    let here_pos = player.entity().position(host);
    let perm = player.permission_level(host).unwrap_or(0);
    let now = TICK.load(Ordering::Relaxed);
    let free_source = matches!(
        origin_mode,
        ORIGIN_SHARESTONE | ORIGIN_WARP_SCROLL | ORIGIN_PORTAL_SCROLL
    );

    let msg_opt = with_state(|st| {
        st.open_mode.insert(uuid, origin_mode);
        if let Some(net) = sharestone_network {
            st.open_network.insert(uuid, net.to_string());
        } else {
            st.open_network.remove(&uuid);
        }
        if let Some(item) = source_item {
            st.open_item.insert(uuid, item.to_string());
        } else {
            st.open_item.remove(&uuid);
        }

        let cooldown_secs = {
            let map = if origin_mode == ORIGIN_WARP_STONE {
                &st.warp_stone_cooldowns
            } else {
                &st.cooldowns
            };
            map.get(&uuid)
                .map_or(0, |&until| (((until - now).max(0) + 19) / 20) as i32)
        };

        let current_id = current_stone.map(|s| s.id);
        let mut entries: Vec<WaystoneEntryMsg> = Vec::new();
        for s in &st.data.stones {
            let include = match origin_mode {
                ORIGIN_SHARESTONE => {
                    s.kind() == BlockKind::Sharestone
                        && s.activated
                        && sharestone_network.is_some_and(|n| s.network() == n)
                }
                _ => s.kind() == BlockKind::Waystone && player_knows(&st.data, uuid, s),
            };
            if !include {
                continue;
            }
            let distance = if s.dim == here_dim {
                here_pos.map_or(0, |at| {
                    let dx = s.x as f64 + 0.5 - at[0];
                    let dz = s.z as f64 + 0.5 - at[2];
                    (dx * dx + dz * dz).sqrt().round() as i32
                })
            } else {
                -1
            };
            let xp_cost = xp_cost_for(&st.config, &here_dim, here_pos, s, free_source);
            let (uid_hi, uid_lo) = split_u64(s.id);
            let is_owner_or_op = s.owner == uuid || perm >= 2;
            entries.push(WaystoneEntryMsg {
                uid_hi,
                uid_lo,
                name: s.name.clone(),
                kind_code: s.kind().code(),
                group: catalog::network_label(s.network()).to_string(),
                dim: s.dim.clone(),
                x: s.x,
                y: s.y,
                z: s.z,
                distance,
                xp_cost,
                is_current: current_id == Some(s.id),
                is_global: s.global,
                can_edit: is_owner_or_op,
                can_remove: true,
            });
        }

        let title = match origin_mode {
            ORIGIN_SHARESTONE => {
                let net_lbl = sharestone_network
                    .map(catalog::network_label)
                    .unwrap_or("共享石碑");
                format!("选择共享石碑目的地 ({net_lbl})")
            }
            ORIGIN_PORTSTONE => "传送石座 · 选择目的地".to_string(),
            ORIGIN_WARP_STONE => "传送石 · 选择目的地".to_string(),
            ORIGIN_WARP_SCROLL => "传送卷轴 · 选择目的地".to_string(),
            ORIGIN_PORTAL_SCROLL => "传送门卷轴 · 选择开启目标".to_string(),
            _ => "选择传送目的地".to_string(),
        };

        OpenSelectMsg {
            title,
            current_name: current_stone.map(|s| s.name.clone()).unwrap_or_default(),
            origin_mode,
            cooldown_secs,
            entries,
        }
    });

    let Some(msg) = msg_opt else {
        return;
    };
    if msg.entries.is_empty() {
        let hint = if origin_mode == ORIGIN_SHARESTONE {
            "当前颜色网络中还没有其他共享石碑。"
        } else {
            "你还没有激活任何传送石碑，请先右键一座传送石碑激活它。"
        };
        tell(host, player, hint);
        return;
    }
    if let Some(tok) = tokens() {
        let _ = tok.open_select.send(host, player, &msg);
    }
}

fn send_open_edit(host: &mut dyn ServerHost, player: PlayerRef, stone: &StoneRecord) {
    let uuid = player.uuid();
    let perm = player.permission_level(host).unwrap_or(0);
    let can_edit = stone.owner == uuid || perm >= 2;
    if !can_edit {
        tell(host, player, "只有石碑放置者或管理员才能修改该石碑设置。");
        return;
    }
    let (uid_hi, uid_lo) = split_u64(stone.id);
    let msg = OpenEditMsg {
        uid_hi,
        uid_lo,
        name: stone.name.clone(),
        group: catalog::network_label(stone.network()).to_string(),
        is_global: stone.global,
        can_toggle_global: stone.kind() == BlockKind::Waystone,
        can_delete: true,
        block_label: stone.label().to_string(),
    };
    if let Some(tok) = tokens() {
        let _ = tok.open_edit.send(host, player, &msg);
    }
}

fn on_teleport_msg(msg: RequestTeleportMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    ensure_loaded(host);
    let target_id = join_u64(msg.uid_hi, msg.uid_lo);
    let uuid = player.uuid();

    let (origin_mode, source_item) = with_state(|st| {
        let mode = st.open_mode.remove(&uuid).unwrap_or(msg.origin_mode);
        let item = st.open_item.remove(&uuid);
        st.open_network.remove(&uuid);
        (mode, item)
    })
    .unwrap_or((msg.origin_mode, None));

    if origin_mode == ORIGIN_PORTAL_SCROLL {
        if spawn_temporary_portal(host, player, target_id) {
            if let Some(item_id) = source_item {
                consume_one_item(host, player, &item_id);
            }
        }
        return Ok(());
    }

    let free = matches!(origin_mode, ORIGIN_SHARESTONE | ORIGIN_WARP_SCROLL);
    if execute_teleport(host, player, target_id, origin_mode, free) {
        if origin_mode == ORIGIN_WARP_SCROLL {
            if let Some(item_id) = source_item {
                consume_one_item(host, player, &item_id);
            }
        }
    }
    Ok(())
}

fn on_save_edit_msg(msg: SaveEditMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    ensure_loaded(host);
    let stone_id = join_u64(msg.uid_hi, msg.uid_lo);
    let uuid = player.uuid();
    let perm = player.permission_level(host).unwrap_or(0);

    let updated = with_state(|st| {
        let idx = st.data.stones.iter().position(|s| s.id == stone_id)?;
        if st.data.stones[idx].owner != uuid && perm < 2 {
            return None;
        }
        let clean = unique_name(&st.data.stones, &msg.name, Some(stone_id));
        st.data.stones[idx].name = clean.clone();
        if st.data.stones[idx].kind() == BlockKind::Waystone {
            st.data.stones[idx].global = msg.is_global;
        }
        st.dirty = true;
        Some((clean, st.data.stones[idx].global))
    })
    .flatten();

    if let Some((name, is_global)) = updated {
        save_now(host);
        let vis = if is_global { "所有人可见" } else { "仅激活后可见" };
        tell(host, player, &format!("已保存石碑「{name}」（{vis}）。"));
    } else {
        tell(host, player, "无法保存：石碑不存在或权限不足。");
    }
    Ok(())
}

fn on_forget_msg(msg: ForgetWaystoneMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    ensure_loaded(host);
    let stone_id = join_u64(msg.uid_hi, msg.uid_lo);
    let uuid = player.uuid();
    let perm = player.permission_level(host).unwrap_or(0);

    let outcome = with_state(|st| {
        let idx = st.data.stones.iter().position(|s| s.id == stone_id)?;
        let name = st.data.stones[idx].name.clone();
        let can_del = st.data.stones[idx].owner == uuid || perm >= 2;
        if msg.delete_stone && can_del {
            st.data.stones.remove(idx);
            for mem in st.data.players.values_mut() {
                mem.activated_ids.retain(|&id| id != stone_id);
                if mem.last_waystone == Some(stone_id) {
                    mem.last_waystone = None;
                }
            }
            st.dirty = true;
            Some(format!("已从世界石碑列表移除「{name}」。"))
        } else {
            if let Some(mem) = st.data.players.get_mut(&uuid) {
                mem.activated_ids.retain(|&id| id != stone_id);
                if mem.last_waystone == Some(stone_id) {
                    mem.last_waystone = None;
                }
                st.dirty = true;
            }
            Some(format!("已从个人列表中遗忘「{name}」。"))
        }
    })
    .flatten();

    if let Some(text) = outcome {
        save_now(host);
        tell(host, player, &text);
    }
    Ok(())
}

fn on_request_edit_msg(msg: RequestEditMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    ensure_loaded(host);
    let stone_id = join_u64(msg.uid_hi, msg.uid_lo);
    let stone = with_state(|st| st.data.stones.iter().find(|s| s.id == stone_id).cloned()).flatten();
    if let Some(stone) = stone {
        send_open_edit(host, player, &stone);
    }
    Ok(())
}

// ── Teleportation & Portals ──────────────────────────────────────────────

fn play_chime(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    let _ = player.play_sound(
        host,
        "minecraft:block.amethyst_block.chime",
        SoundSource::Blocks,
        1.0,
        1.3,
    );
    if let Some(level) = player.level(host) {
        let _ = level.play_sound(
            host,
            "minecraft:block.amethyst_block.chime",
            [pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5],
            SoundSource::Blocks,
            1.0,
            1.3,
        );
    }
}

fn stone_still_present(host: &mut dyn ServerHost, stone: &StoneRecord) -> Option<bool> {
    let level = host.level(&stone.dim)?;
    let block = level.block(host, stone.pos())?;
    Some(block.id(host) == stone.block_id)
}

fn execute_teleport(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    target_id: u64,
    origin_mode: i32,
    free_xp: bool,
) -> bool {
    let uuid = player.uuid();
    let Some(here_dim) = dim_of(host, player) else {
        tell(host, player, "无法读取当前维度，传送已取消。");
        return false;
    };
    let here_pos = player.entity().position(host);
    let now = TICK.load(Ordering::Relaxed);

    let (stone, cfg, cd_left) = match with_state(|st| {
        let stone = st.data.stones.iter().find(|s| s.id == target_id).cloned()?;
        let cd_map = if origin_mode == ORIGIN_WARP_STONE {
            &st.warp_stone_cooldowns
        } else {
            &st.cooldowns
        };
        let left = cd_map
            .get(&uuid)
            .map_or(0, |&until| ((until - now).max(0) + 19) / 20);
        Some((stone, st.config, left))
    })
    .flatten()
    {
        Some(v) => v,
        None => {
            tell(host, player, "目标传送石碑已不存在。");
            return false;
        }
    };

    // Verify target block if its chunk is loaded.
    if stone_still_present(host, &stone) == Some(false) {
        let _ = with_state(|st| {
            st.data.stones.retain(|s| s.id != stone.id);
            st.dirty = true;
        });
        save_now(host);
        tell(host, player, &format!("「{}」已被破坏，已从列表移除。", stone.name));
        return false;
    }

    if stone.dim != here_dim && !cfg.cross_dimension {
        tell(host, player, "服务器已禁用跨维度传送。");
        return false;
    }

    if cd_left > 0 {
        tell(host, player, &format!("传送冷却中，还需等待 {cd_left} 秒。"));
        return false;
    }

    let creative = is_creative(host, player);
    let xp_cost = if creative {
        0
    } else {
        xp_cost_for(&cfg, &here_dim, here_pos, &stone, free_xp)
    };
    if xp_cost > 0 && !has_xp_levels(host, player, xp_cost) {
        tell(host, player, &format!("经验等级不足：传送到「{}」需要 {xp_cost} 级经验。", stone.name));
        return false;
    }

    // Safe landing spot: stand in front of the stone according to its facing, or on top of Warp Plate.
    let (dx, dy, dz) = if stone.kind() == BlockKind::WarpPlate {
        (0.5, 0.2, 0.5)
    } else {
        match stone.facing.as_str() {
            "north" => (0.5, 0.1, -0.7),
            "south" => (0.5, 0.1, 1.7),
            "east" => (1.7, 0.1, 0.5),
            "west" => (-0.7, 0.1, 0.5),
            _ => (0.5, 2.05, 0.5),
        }
    };
    let dest = [
        stone.x as f64 + dx,
        stone.y as f64 + dy,
        stone.z as f64 + dz,
    ];

    let entity = player.entity();
    let moved = if stone.dim == here_dim {
        entity.teleport_to(host, dest, None)
    } else {
        entity.teleport_to_level(host, &stone.dim, dest, None)
    };

    if !moved {
        tell(host, player, "传送失败：目标维度或区块暂时无法加载。");
        return false;
    }

    if xp_cost > 0 {
        player.give_levels(host, -xp_cost);
    }

    let _ = player.play_sound(
        host,
        "minecraft:entity.enderman.teleport",
        SoundSource::Players,
        1.0,
        1.0,
    );
    if let Some(level) = player.level(host) {
        let _ = level.play_sound(
            host,
            "minecraft:entity.enderman.teleport",
            dest,
            SoundSource::Players,
            1.0,
            1.0,
        );
    }

    let _ = with_state(|st| {
        if st.config.cooldown_seconds > 0 {
            st.cooldowns
                .insert(uuid, now + st.config.cooldown_seconds * 20);
        }
        if origin_mode == ORIGIN_WARP_STONE && st.config.warp_stone_cooldown_seconds > 0 {
            st.warp_stone_cooldowns
                .insert(uuid, now + st.config.warp_stone_cooldown_seconds * 20);
        }
        st.trigger_immunity.insert(uuid, now + 60);
        if stone.kind() == BlockKind::Waystone {
            st.data.players.entry(uuid).or_default().last_waystone = Some(stone.id);
            st.dirty = true;
        }
    });

    tell(
        host,
        player,
        &format!(
            "已传送至「{}」（{} {} {} · {}）",
            stone.name,
            stone.x,
            stone.y,
            stone.z,
            catalog::dim_label(&stone.dim),
        ),
    );
    true
}

fn spawn_temporary_portal(host: &mut dyn ServerHost, player: PlayerRef, target_id: u64) -> bool {
    let Some(dim) = dim_of(host, player) else {
        return false;
    };
    let Some(level) = player.level(host) else {
        return false;
    };
    let Some(ppos) = player.entity().position(host) else {
        return false;
    };
    let target_name = with_state(|st| {
        st.data
            .stones
            .iter()
            .find(|s| s.id == target_id)
            .map(|s| s.name.clone())
    })
    .flatten();
    let Some(target_name) = target_name else {
        tell(host, player, "目标石碑不存在，无法开启传送门。");
        return false;
    };

    let base = [ppos[0].floor() as i32 + 1, ppos[1].floor() as i32, ppos[2].floor() as i32];
    let above = [base[0], base[1] + 1, base[2]];
    let ok_low = block_id_at(host, level, base).as_deref() == Some("minecraft:air");
    let ok_up = block_id_at(host, level, above).as_deref() == Some("minecraft:air");
    if !ok_low || !ok_up {
        tell(host, player, "附近没有足够的 1×2 空间开启传送门。");
        return false;
    }

    let now = TICK.load(Ordering::Relaxed);
    let _ = with_state(|st| {
        let id = st.data.next_id;
        st.data.next_id = st.data.next_id.saturating_add(1);
        st.data.stones.push(StoneRecord {
            id,
            dim: dim.clone(),
            x: base[0],
            y: base[1],
            z: base[2],
            block_id: catalog::WARP_PORTAL_ID.to_string(),
            name: format!("前往 {target_name} 的传送门"),
            owner: player.uuid(),
            activated: true,
            global: false,
            facing: "north".to_string(),
            paired_target: Some(target_id),
            expires_at_tick: now + 1200, // 60 seconds
        });
        st.dirty = true;
    });

    if let Some(spec) = catalog::block_spec(catalog::WARP_PORTAL_ID) {
        set_tall_block_states(host, &dim, base, spec, "north", true);
    }
    play_chime(host, player, base);
    tell(host, player, &format!("已开启前往「{target_name}」的临时传送门（持续 60 秒，右键进入）。"));
    true
}

// ── Server Tick ──────────────────────────────────────────────────────────

pub fn tick(host: &mut dyn ServerHost) {
    ensure_loaded(host);
    let now = TICK.fetch_add(1, Ordering::Relaxed) + 1;

    // 1. Drain deferred companion block removals (outside STATE lock)
    let removals = with_state(|st| std::mem::take(&mut st.deferred_air)).unwrap_or_default();
    for (dim, pos) in removals {
        set_block_state_str(host, &dim, pos, "minecraft:air");
    }

    // 2. Expire temporary Warp Portals every 20 ticks
    if now % 20 == 0 {
        let expired = with_state(|st| {
            let mut out = Vec::new();
            st.data.stones.retain(|s| {
                if s.kind() == BlockKind::WarpPortal && s.expires_at_tick > 0 && now >= s.expires_at_tick {
                    out.push((s.dim.clone(), s.pos()));
                    false
                } else {
                    true
                }
            });
            if !out.is_empty() {
                st.dirty = true;
            }
            out
        })
        .unwrap_or_default();
        for (dim, pos) in expired {
            set_block_state_str(host, &dim, pos, "minecraft:air");
            set_block_state_str(host, &dim, [pos[0], pos[1] + 1, pos[2]], "minecraft:air");
        }
    }

    // 3. Check players standing on linked Warp Plates (every 5 ticks)
    if now % 5 == 0 {
        let players = host.players().server_players();
        let mut triggers: Vec<(PlayerRef, u64)> = Vec::new();
        for player in players {
            let uuid = player.uuid();
            let Some(dim) = dim_of(host, player) else {
                continue;
            };
            let Some(ppos) = player.entity().position(host) else {
                continue;
            };
            let bpos = [
                ppos[0].floor() as i32,
                ppos[1].floor() as i32,
                ppos[2].floor() as i32,
            ];
            let triggered = with_state(|st| {
                if st.trigger_immunity.get(&uuid).is_some_and(|&t| t > now) {
                    st.plate_stand.remove(&uuid);
                    return None;
                }
                let plate = st.data.stones.iter().find(|s| {
                    s.kind() == BlockKind::WarpPlate
                        && s.dim == dim
                        && (s.pos() == bpos || s.pos() == [bpos[0], bpos[1] - 1, bpos[2]])
                });
                let Some(plate) = plate else {
                    st.plate_stand.remove(&uuid);
                    return None;
                };
                let target_id = plate.paired_target?;
                let pcoords = plate.pos();
                let since = match st.plate_stand.get(&uuid) {
                    Some((d, p, t)) if d == &dim && *p == pcoords => *t,
                    _ => {
                        st.plate_stand.insert(uuid, (dim.clone(), pcoords, now));
                        return None;
                    }
                };
                if now - since >= 30 {
                    st.plate_stand.remove(&uuid);
                    Some(target_id)
                } else {
                    None
                }
            })
            .flatten();

            if let Some(tid) = triggered {
                triggers.push((player, tid));
            }
        }
        for (player, tid) in triggers {
            execute_teleport(host, player, tid, ORIGIN_WAYSTONE, true);
        }
    }

    // 4. Periodic save
    if now % 40 == 0 {
        flush_if_dirty(host);
    }
}

// ── Commands ─────────────────────────────────────────────────────────────

pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let literals = event.command.literals.clone();
    if literals.first().map(String::as_str) != Some("waystones") {
        return Flow::Continue;
    }
    ensure_loaded(host);

    let sub = literals.get(1).map(String::as_str).unwrap_or("help");
    let (player_opt, uuid, perm) = match event.source {
        CommandSource::Player { player, permission } => (Some(player), player.uuid(), permission.level()),
        _ => (None, 0u128, 4u8),
    };

    let say = |host: &mut dyn ServerHost, msg: &str| {
        for line in msg.lines() {
            let _ = host.commands().feedback(Text::literal(line.to_string()));
        }
    };

    match sub {
        "list" => {
            let list = with_state(|st| st.data.stones.clone()).unwrap_or_default();
            if list.is_empty() {
                say(host, "当前世界还没有任何已登记的传送石碑。");
                return Flow::Cancel;
            }
            say(host, &format!("§6Waystones §7共 {} 座：", list.len()));
            for s in list.iter().take(25) {
                say(
                    host,
                    &format!(
                        "§a• §f{} §7[{}] {} {} {} ({})",
                        s.name,
                        s.label(),
                        s.x,
                        s.y,
                        s.z,
                        catalog::dim_label(&s.dim),
                    ),
                );
            }
        }
        "tp" => {
            let Some(player) = player_opt else {
                say(host, "该命令仅限玩家使用。");
                return Flow::Cancel;
            };
            let Some(CommandArgumentValue::String(raw)) = event.command.argument("name") else {
                say(host, "用法：/waystones tp <石碑名称>");
                return Flow::Cancel;
            };
            let q = storage::sanitize(raw).to_lowercase();
            let target_id = with_state(|st| {
                st.data
                    .stones
                    .iter()
                    .find(|s| s.name.to_lowercase() == q)
                    .or_else(|| st.data.stones.iter().find(|s| s.name.to_lowercase().contains(&q)))
                    .map(|s| s.id)
            })
            .flatten();
            match target_id {
                Some(tid) => {
                    execute_teleport(host, *player, tid, ORIGIN_WAYSTONE, false);
                }
                None => say(host, &format!("找不到名为「{raw}」的石碑。")),
            }
        }
        "name" => {
            let Some(CommandArgumentValue::String(raw)) = event.command.argument("name") else {
                say(host, "用法：/waystones name <新名称>");
                return Flow::Cancel;
            };
            let renamed = with_state(|st| {
                let sid = *st.recent_stone.get(&uuid)?;
                let idx = st.data.stones.iter().position(|s| s.id == sid)?;
                if st.data.stones[idx].owner != uuid && perm < 2 {
                    return None;
                }
                let clean = unique_name(&st.data.stones, raw, Some(sid));
                st.data.stones[idx].name = clean.clone();
                st.dirty = true;
                Some(clean)
            })
            .flatten();
            match renamed {
                Some(n) => {
                    save_now(host);
                    say(host, &format!("已将最近交互的石碑重命名为「{n}」。"));
                }
                None => say(host, "请先右键一块属于你的石碑，再执行改名命令。"),
            }
        }
        "global" => {
            let toggled = with_state(|st| {
                let sid = *st.recent_stone.get(&uuid)?;
                let idx = st.data.stones.iter().position(|s| s.id == sid)?;
                if st.data.stones[idx].owner != uuid && perm < 2 {
                    return None;
                }
                st.data.stones[idx].global = !st.data.stones[idx].global;
                st.dirty = true;
                Some((st.data.stones[idx].name.clone(), st.data.stones[idx].global))
            })
            .flatten();
            match toggled {
                Some((n, g)) => {
                    save_now(host);
                    say(
                        host,
                        &format!("石碑「{n}」已切换为：{}", if g { "全局可见" } else { "仅激活后可见" }),
                    );
                }
                None => say(host, "请先右键一块属于你的石碑。"),
            }
        }
        "remove" => {
            let removed = with_state(|st| {
                let sid = *st.recent_stone.get(&uuid)?;
                let idx = st.data.stones.iter().position(|s| s.id == sid)?;
                if st.data.stones[idx].owner != uuid && perm < 2 {
                    return None;
                }
                let rec = st.data.stones.remove(idx);
                st.dirty = true;
                Some(rec.name)
            })
            .flatten();
            match removed {
                Some(n) => {
                    save_now(host);
                    say(host, &format!("已从石碑列表中移除「{n}」。"));
                }
                None => say(host, "请先右键一块你有权移除的石碑。"),
            }
        }
        "config" => {
            let key = literals.get(2).map(String::as_str).unwrap_or("");
            if key.is_empty() {
                let cfg = with_state(|st| st.config).unwrap_or_default();
                say(
                    host,
                    &format!(
                        "§6Waystones 配置：\n\
                         §7- 传送冷却：{} 秒\n\
                         §7- 传送石冷却：{} 秒\n\
                         §7- 跨维度传送：{}\n\
                         §7- 经验等级消耗：{}",
                        cfg.cooldown_seconds,
                        cfg.warp_stone_cooldown_seconds,
                        if cfg.cross_dimension { "开" } else { "关" },
                        if cfg.xp_cost_enabled { "开" } else { "关" },
                    ),
                );
                return Flow::Cancel;
            }
            if perm < 2 && host.players().server_players().len() > 1 {
                say(host, "修改全局配置需要管理员权限。");
                return Flow::Cancel;
            }
            let ok = with_state(|st| match key {
                "cooldown" => {
                    if let Some(CommandArgumentValue::Integer(v)) = event.command.argument("value") {
                        st.config.cooldown_seconds = (*v as i64).clamp(0, 3600);
                        true
                    } else {
                        false
                    }
                }
                "warpstone" => {
                    if let Some(CommandArgumentValue::Integer(v)) = event.command.argument("value") {
                        st.config.warp_stone_cooldown_seconds = (*v as i64).clamp(0, 3600);
                        true
                    } else {
                        false
                    }
                }
                "crossdim" => {
                    if let Some(CommandArgumentValue::String(v)) = event.command.argument("value") {
                        st.config.cross_dimension = matches!(v.as_str(), "on" | "true" | "1");
                        true
                    } else {
                        false
                    }
                }
                "xpcost" => {
                    if let Some(CommandArgumentValue::String(v)) = event.command.argument("value") {
                        st.config.xp_cost_enabled = matches!(v.as_str(), "on" | "true" | "1");
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            })
            .unwrap_or(false);
            if ok {
                save_now(host);
                say(host, "配置已保存。");
            } else {
                say(
                    host,
                    "用法：/waystones config <cooldown|warpstone|crossdim|xpcost> <值>",
                );
            }
        }
        _ => {
            say(
                host,
                "§6Waystones 命令帮助：\n\
                 §e/waystones list §7- 列出世界中的所有石碑\n\
                 §e/waystones tp <名称> §7- 传送到指定石碑\n\
                 §e/waystones name <新名称> §7- 重命名最近交互的石碑\n\
                 §e/waystones global §7- 切换最近交互石碑的全局可见性\n\
                 §e/waystones remove §7- 从列表移除最近交互的石碑\n\
                 §e/waystones config §7- 查看或修改模组配置",
            );
        }
    }

    Flow::Cancel
}
