//! Client <-> Server network messages for Waystones UI.
//!
//! Uses only `String`, `i32`, `bool`, and `Vec<T>` fields so `PayloadCodec` encoding
//! matches the proven NCLR ABI 1 WASM standard library surface.

use mod_api::{PayloadCodec, ToClient, ToServer};

pub const CH_OPEN_SELECT: &str = "waystones:open_select";
pub const CH_OPEN_EDIT: &str = "waystones:open_edit";
pub const CH_TELEPORT: &str = "waystones:teleport";
pub const CH_SAVE_EDIT: &str = "waystones:save_edit";
pub const CH_FORGET: &str = "waystones:forget";
pub const CH_REQUEST_EDIT: &str = "waystones:request_edit";

/// Registered typed channel handles shared between server and client hooks.
pub struct ChannelTokens {
    pub open_select: ToClient<OpenSelectMsg>,
    pub open_edit: ToClient<OpenEditMsg>,
    pub teleport: ToServer<RequestTeleportMsg>,
    pub save_edit: ToServer<SaveEditMsg>,
    pub forget: ToServer<ForgetWaystoneMsg>,
    pub request_edit: ToServer<RequestEditMsg>,
}

/// One destination row shown in the Waystone / Sharestone selection screen.
#[derive(Clone, Debug, PayloadCodec)]
pub struct WaystoneEntryMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
    pub name: String,
    pub kind_code: i32,
    pub group: String,
    pub dim: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Horizontal distance in blocks when in the same dimension, or -1 for another dimension.
    pub distance: i32,
    /// XP level cost for this player to teleport here.
    pub xp_cost: i32,
    /// Whether this entry is the player's current stone.
    pub is_current: bool,
    /// Whether this stone is globally visible.
    pub is_global: bool,
    /// Whether the requesting player may edit/rename this stone.
    pub can_edit: bool,
    /// Whether the requesting player may remove/forget this entry.
    pub can_remove: bool,
}

/// Server -> Client: open the destination selection screen.
#[derive(Clone, Debug, PayloadCodec)]
pub struct OpenSelectMsg {
    /// Header title (e.g. "选择传送目的地" or "选择共享石碑").
    pub title: String,
    /// Name of the stone currently interacted with (empty if opened by Warp Stone / Scroll).
    pub current_name: String,
    /// Origin mode: 0 = Waystone, 1 = Sharestone, 2 = Portstone, 3 = Warp Stone, 4 = Warp Scroll, 5 = Portal Scroll.
    pub origin_mode: i32,
    /// Cooldown seconds remaining (0 if ready).
    pub cooldown_secs: i32,
    /// Available destination entries.
    pub entries: Vec<WaystoneEntryMsg>,
}

/// Server -> Client: open the stone naming / settings screen.
#[derive(Clone, Debug, PayloadCodec)]
pub struct OpenEditMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
    pub name: String,
    pub group: String,
    pub is_global: bool,
    pub can_toggle_global: bool,
    pub can_delete: bool,
    pub block_label: String,
}

/// Client -> Server: request teleportation to a target waystone.
#[derive(Clone, Debug, PayloadCodec)]
pub struct RequestTeleportMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
    pub origin_mode: i32,
}

/// Client -> Server: save name and visibility settings for a waystone.
#[derive(Clone, Debug, PayloadCodec)]
pub struct SaveEditMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
    pub name: String,
    pub is_global: bool,
}

/// Client -> Server: forget/remove a waystone from the player's list (or delete if permitted).
#[derive(Clone, Debug, PayloadCodec)]
pub struct ForgetWaystoneMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
    pub delete_stone: bool,
}

/// Client -> Server: request opening edit screen for a specific stone from selection screen.
#[derive(Clone, Debug, PayloadCodec)]
pub struct RequestEditMsg {
    pub uid_hi: i32,
    pub uid_lo: i32,
}

pub fn split_u64(v: u64) -> (i32, i32) {
    ((v >> 32) as u32 as i32, (v & 0xFFFF_FFFF) as u32 as i32)
}

pub fn join_u64(hi: i32, lo: i32) -> u64 {
    ((hi as u32 as u64) << 32) | (lo as u32 as u64)
}
