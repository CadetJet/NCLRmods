//! World & config persistence using Horizon's `world_data_files()` and `data_files()` APIs.
//!
//! Zero third-party serialization crates (plain UTF-8 TSV) for minimal WASM binary size
//! and clean NCLR ABI 1 std linking.
//!
//! Files:
//! - `<world>/horizon-mod-data/waystones/stones.tsv`
//! - `<world>/horizon-mod-data/waystones/players.tsv`
//! - `<game>/horizon-mod-data/waystones/config.tsv`

use crate::catalog::{self, BlockKind};
use mod_api::{ConfigPath, ServerHost};
use std::collections::HashMap;

const STONES_FILE: &str = "waystones/stones.tsv";
const PLAYERS_FILE: &str = "waystones/players.tsv";
const CONFIG_FILE: &str = "waystones/config.tsv";

#[derive(Clone, Debug)]
pub struct StoneRecord {
    pub id: u64,
    pub dim: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block_id: String,
    pub name: String,
    pub owner: u128,
    pub activated: bool,
    pub global: bool,
    pub facing: String,
    /// Paired destination stone ID (for Warp Plate / Warp Portal).
    pub paired_target: Option<u64>,
    /// Expiration server tick (for temporary Warp Portals; 0 = permanent).
    pub expires_at_tick: i64,
}

impl StoneRecord {
    pub fn pos(&self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }

    pub fn kind(&self) -> BlockKind {
        catalog::block_spec(&self.block_id)
            .map(|s| s.kind)
            .unwrap_or(BlockKind::Waystone)
    }

    pub fn network(&self) -> &'static str {
        catalog::block_spec(&self.block_id)
            .map(|s| s.network)
            .unwrap_or("")
    }

    pub fn label(&self) -> &'static str {
        catalog::block_spec(&self.block_id)
            .map(|s| s.label)
            .unwrap_or("传送石碑")
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlayerMemory {
    pub activated_ids: Vec<u64>,
    pub last_waystone: Option<u64>,
    pub bound_scroll_target: Option<u64>,
    pub attuned_plate_target: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct WorldData {
    pub next_id: u64,
    pub stones: Vec<StoneRecord>,
    pub players: HashMap<u128, PlayerMemory>,
}

impl Default for WorldData {
    fn default() -> Self {
        Self {
            next_id: 1,
            stones: Vec::new(),
            players: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModConfig {
    /// Regular teleport cooldown in seconds (0 = none).
    pub cooldown_seconds: i64,
    /// Warp Stone cooldown in seconds (0 = none).
    pub warp_stone_cooldown_seconds: i64,
    /// Allow cross-dimension teleportation.
    pub cross_dimension: bool,
    /// Enable XP level cost for teleportation.
    pub xp_cost_enabled: bool,
    /// Distance in blocks per 1 XP level (0 = no distance scaling).
    pub xp_blocks_per_level: i32,
    /// Maximum XP level cost for same-dimension travel.
    pub xp_max_level_cost: i32,
    /// XP level cost for cross-dimension travel.
    pub xp_cost_cross_dim: i32,
    /// New waystones default to globally visible.
    pub global_by_default: bool,
}

impl Default for ModConfig {
    fn default() -> Self {
        Self {
            cooldown_seconds: 5,
            warp_stone_cooldown_seconds: 30,
            cross_dimension: true,
            xp_cost_enabled: true,
            xp_blocks_per_level: 500,
            xp_max_level_cost: 3,
            xp_cost_cross_dim: 3,
            global_by_default: true,
        }
    }
}

pub fn sanitize(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ").trim().to_string()
}

pub fn load_config(host: &mut dyn ServerHost) -> ModConfig {
    let mut cfg = ModConfig::default();
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return cfg;
    };
    let Ok(bytes) = host.data_files().read(&path) else {
        return cfg;
    };
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('\t') else {
            continue;
        };
        let v = v.trim();
        match k {
            "cooldown_seconds" => {
                if let Ok(n) = v.parse::<i64>() {
                    cfg.cooldown_seconds = n.clamp(0, 3600);
                }
            }
            "warp_stone_cooldown_seconds" => {
                if let Ok(n) = v.parse::<i64>() {
                    cfg.warp_stone_cooldown_seconds = n.clamp(0, 3600);
                }
            }
            "cross_dimension" => cfg.cross_dimension = v != "0",
            "xp_cost_enabled" => cfg.xp_cost_enabled = v != "0",
            "xp_blocks_per_level" => {
                if let Ok(n) = v.parse::<i32>() {
                    cfg.xp_blocks_per_level = n.clamp(0, 100_000);
                }
            }
            "xp_max_level_cost" => {
                if let Ok(n) = v.parse::<i32>() {
                    cfg.xp_max_level_cost = n.clamp(0, 100);
                }
            }
            "xp_cost_cross_dim" => {
                if let Ok(n) = v.parse::<i32>() {
                    cfg.xp_cost_cross_dim = n.clamp(0, 100);
                }
            }
            "global_by_default" => cfg.global_by_default = v != "0",
            _ => {}
        }
    }
    cfg
}

pub fn save_config(host: &mut dyn ServerHost, cfg: &ModConfig) {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return;
    };
    let body = format!(
        "cooldown_seconds\t{}\n\
         warp_stone_cooldown_seconds\t{}\n\
         cross_dimension\t{}\n\
         xp_cost_enabled\t{}\n\
         xp_blocks_per_level\t{}\n\
         xp_max_level_cost\t{}\n\
         xp_cost_cross_dim\t{}\n\
         global_by_default\t{}\n",
        cfg.cooldown_seconds,
        cfg.warp_stone_cooldown_seconds,
        if cfg.cross_dimension { 1 } else { 0 },
        if cfg.xp_cost_enabled { 1 } else { 0 },
        cfg.xp_blocks_per_level,
        cfg.xp_max_level_cost,
        cfg.xp_cost_cross_dim,
        if cfg.global_by_default { 1 } else { 0 },
    );
    let _ = host.data_files().write(&path, body.as_bytes());
}

pub fn load_world(host: &mut dyn ServerHost) -> WorldData {
    let mut data = WorldData::default();
    let mut max_id = 0u64;

    if let Ok(path) = ConfigPath::new(STONES_FILE) {
        if let Ok(bytes) = host.world_data_files().read(&path) {
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 11 {
                    continue;
                }
                let (Ok(id), Ok(x), Ok(y), Ok(z)) = (
                    f[0].parse::<u64>(),
                    f[2].parse::<i32>(),
                    f[3].parse::<i32>(),
                    f[4].parse::<i32>(),
                ) else {
                    continue;
                };
                let owner = u128::from_str_radix(f[7], 16).unwrap_or(0);
                let activated = f[8] != "0";
                let global = f[9] != "0";
                let facing = match f[10] {
                    "north" | "south" | "west" | "east" => f[10].to_string(),
                    _ => "north".to_string(),
                };
                let paired_target = f.get(11).and_then(|s| s.parse::<u64>().ok()).filter(|&v| v > 0);
                let expires_at_tick = f.get(12).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                if id > max_id {
                    max_id = id;
                }
                data.stones.push(StoneRecord {
                    id,
                    dim: f[1].to_string(),
                    x,
                    y,
                    z,
                    block_id: f[5].to_string(),
                    name: f[6].to_string(),
                    owner,
                    activated,
                    global,
                    facing,
                    paired_target,
                    expires_at_tick,
                });
            }
        }
    }
    data.next_id = max_id.saturating_add(1).max(1);

    if let Ok(path) = ConfigPath::new(PLAYERS_FILE) {
        if let Ok(bytes) = host.world_data_files().read(&path) {
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 4 {
                    continue;
                }
                let Ok(uuid) = u128::from_str_radix(f[0], 16) else {
                    continue;
                };
                let activated_ids: Vec<u64> = f[1]
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<u64>().ok())
                    .collect();
                let last_waystone = f[2].parse::<u64>().ok().filter(|&v| v > 0);
                let bound_scroll_target = f[3].parse::<u64>().ok().filter(|&v| v > 0);
                let attuned_plate_target = f
                    .get(4)
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|&v| v > 0);
                data.players.insert(
                    uuid,
                    PlayerMemory {
                        activated_ids,
                        last_waystone,
                        bound_scroll_target,
                        attuned_plate_target,
                    },
                );
            }
        }
    }

    data
}

pub fn save_world(host: &mut dyn ServerHost, data: &WorldData) {
    if let Ok(path) = ConfigPath::new(STONES_FILE) {
        let mut body = String::new();
        for s in &data.stones {
            body.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:x}\t{}\t{}\t{}\t{}\t{}\n",
                s.id,
                sanitize(&s.dim),
                s.x,
                s.y,
                s.z,
                sanitize(&s.block_id),
                sanitize(&s.name),
                s.owner,
                if s.activated { 1 } else { 0 },
                if s.global { 1 } else { 0 },
                s.facing,
                s.paired_target.unwrap_or(0),
                s.expires_at_tick,
            ));
        }
        let _ = host.world_data_files().write(&path, body.as_bytes());
    }

    if let Ok(path) = ConfigPath::new(PLAYERS_FILE) {
        let mut body = String::new();
        for (&uuid, mem) in &data.players {
            let ids: Vec<String> = mem.activated_ids.iter().map(|id| id.to_string()).collect();
            body.push_str(&format!(
                "{:x}\t{}\t{}\t{}\t{}\n",
                uuid,
                ids.join(","),
                mem.last_waystone.unwrap_or(0),
                mem.bound_scroll_target.unwrap_or(0),
                mem.attuned_plate_target.unwrap_or(0),
            ));
        }
        let _ = host.world_data_files().write(&path, body.as_bytes());
    }
}
