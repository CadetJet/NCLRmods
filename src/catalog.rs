//! Static catalog of all 31 Waystones blocks and 19 standalone items,
//! aligned 1:1 with `assets/waystones/` and `data/waystones/`.

use mod_api::{
    Block, BlockProperties, BlockShapes, BlockStateProperty, Item, PushReaction, Rarity,
    StateLight,
};
use std::collections::BTreeMap;

pub const MOD_ID: &str = "waystones";

/// High-level functional category of a Waystones block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Waystone,
    Sharestone,
    RuinedSharestone,
    Portstone,
    WarpPlate,
    WarpPortal,
    FleetingMemorial,
}

impl BlockKind {
    pub const fn code(self) -> i32 {
        match self {
            Self::Waystone => 0,
            Self::Sharestone => 1,
            Self::RuinedSharestone => 2,
            Self::Portstone => 3,
            Self::WarpPlate => 4,
            Self::WarpPortal => 5,
            Self::FleetingMemorial => 6,
        }
    }

    pub const fn is_tall(self) -> bool {
        matches!(
            self,
            Self::Waystone
                | Self::Sharestone
                | Self::RuinedSharestone
                | Self::Portstone
                | Self::WarpPortal
        )
    }
}

/// High-level functional category of a standalone Waystones item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    WarpStone,
    BlankScroll,
    BoundScroll,
    ReturnScroll,
    WarpScroll,
    PortalScroll,
    DormantShard,
    AttunedShard,
    CrumblingAttunedShard,
    TwinboundFeather,
    Epitaph,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockSpec {
    pub id: &'static str,
    pub kind: BlockKind,
    /// Network group key for sharestones (e.g. `"amethyst"`), empty otherwise.
    pub network: &'static str,
    /// Whether this block also registers a matching block item.
    pub has_item: bool,
    /// Display label used for defaults and UI subtitles.
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct ItemSpec {
    pub id: &'static str,
    pub kind: ItemKind,
    pub max_stack: u8,
}

pub const BLOCKS: &[BlockSpec] = &[
    // 10 Waystones
    BlockSpec { id: "waystones:andesite_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "传送石碑" },
    BlockSpec { id: "waystones:blackstone_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "黑石传送石碑" },
    BlockSpec { id: "waystones:deepslate_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "深板岩传送石碑" },
    BlockSpec { id: "waystones:end_stone_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "末地石传送石碑" },
    BlockSpec { id: "waystones:mossy_andesite_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "苔石传送石碑" },
    BlockSpec { id: "waystones:mud_bricks_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "泥砖传送石碑" },
    BlockSpec { id: "waystones:prismarine_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "海晶石传送石碑" },
    BlockSpec { id: "waystones:purpur_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "紫珀传送石碑" },
    BlockSpec { id: "waystones:red_nether_bricks_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "红色下界砖传送石碑" },
    BlockSpec { id: "waystones:sandstone_waystone", kind: BlockKind::Waystone, network: "", has_item: true, label: "砂岩传送石碑" },
    // 8 active Sharestones + 1 Ruined Sharestone
    BlockSpec { id: "waystones:amethyst_sharestone", kind: BlockKind::Sharestone, network: "amethyst", has_item: true, label: "紫水晶共享石碑" },
    BlockSpec { id: "waystones:copper_sharestone", kind: BlockKind::Sharestone, network: "copper", has_item: true, label: "铜制共享石碑" },
    BlockSpec { id: "waystones:diamond_sharestone", kind: BlockKind::Sharestone, network: "diamond", has_item: true, label: "钻石共享石碑" },
    BlockSpec { id: "waystones:emerald_sharestone", kind: BlockKind::Sharestone, network: "emerald", has_item: true, label: "绿宝石共享石碑" },
    BlockSpec { id: "waystones:gold_sharestone", kind: BlockKind::Sharestone, network: "gold", has_item: true, label: "金制共享石碑" },
    BlockSpec { id: "waystones:lapis_sharestone", kind: BlockKind::Sharestone, network: "lapis", has_item: true, label: "青金石共享石碑" },
    BlockSpec { id: "waystones:prismarine_sharestone", kind: BlockKind::Sharestone, network: "prismarine", has_item: true, label: "海晶石共享石碑" },
    BlockSpec { id: "waystones:redstone_sharestone", kind: BlockKind::Sharestone, network: "redstone", has_item: true, label: "红石共享石碑" },
    BlockSpec { id: "waystones:ruined_sharestone", kind: BlockKind::RuinedSharestone, network: "ruined", has_item: true, label: "破损共享石碑" },
    // 9 Portstones
    BlockSpec { id: "waystones:portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "传送石座" },
    BlockSpec { id: "waystones:amethyst_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "紫水晶传送石座" },
    BlockSpec { id: "waystones:copper_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "铜制传送石座" },
    BlockSpec { id: "waystones:diamond_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "钻石传送石座" },
    BlockSpec { id: "waystones:emerald_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "绿宝石传送石座" },
    BlockSpec { id: "waystones:gold_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "金制传送石座" },
    BlockSpec { id: "waystones:lapis_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "青金石传送石座" },
    BlockSpec { id: "waystones:prismarine_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "海晶石传送石座" },
    BlockSpec { id: "waystones:redstone_portstone", kind: BlockKind::Portstone, network: "", has_item: true, label: "红石传送石座" },
    // Warp Plate, Warp Portal, Fleeting Memorial
    BlockSpec { id: "waystones:warp_plate", kind: BlockKind::WarpPlate, network: "", has_item: true, label: "传送石盘" },
    BlockSpec { id: "waystones:warp_portal", kind: BlockKind::WarpPortal, network: "", has_item: false, label: "传送门" },
    BlockSpec { id: "waystones:fleeting_memorial", kind: BlockKind::FleetingMemorial, network: "", has_item: false, label: "瞬忆碑" },
];

pub const ITEMS: &[ItemSpec] = &[
    // 9 Warp Stones
    ItemSpec { id: "waystones:warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:amethyst_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:copper_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:diamond_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:emerald_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:gold_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:lapis_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:prismarine_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    ItemSpec { id: "waystones:redstone_warp_stone", kind: ItemKind::WarpStone, max_stack: 1 },
    // 5 Scrolls
    ItemSpec { id: "waystones:blank_scroll", kind: ItemKind::BlankScroll, max_stack: 16 },
    ItemSpec { id: "waystones:bound_scroll", kind: ItemKind::BoundScroll, max_stack: 16 },
    ItemSpec { id: "waystones:return_scroll", kind: ItemKind::ReturnScroll, max_stack: 16 },
    ItemSpec { id: "waystones:warp_scroll", kind: ItemKind::WarpScroll, max_stack: 16 },
    ItemSpec { id: "waystones:portal_scroll", kind: ItemKind::PortalScroll, max_stack: 16 },
    // 3 Shards
    ItemSpec { id: "waystones:dormant_shard", kind: ItemKind::DormantShard, max_stack: 16 },
    ItemSpec { id: "waystones:attuned_shard", kind: ItemKind::AttunedShard, max_stack: 1 },
    ItemSpec { id: "waystones:crumbling_attuned_shard", kind: ItemKind::CrumblingAttunedShard, max_stack: 1 },
    // Utility items
    ItemSpec { id: "waystones:twinbound_feather", kind: ItemKind::TwinboundFeather, max_stack: 1 },
    ItemSpec { id: "waystones:epitaph", kind: ItemKind::Epitaph, max_stack: 16 },
];

pub const WARP_PORTAL_ID: &str = "waystones:warp_portal";
pub const WARP_PLATE_ID: &str = "waystones:warp_plate";
pub const BOUND_SCROLL_ID: &str = "waystones:bound_scroll";
pub const ATTUNED_SHARD_ID: &str = "waystones:attuned_shard";

pub fn block_spec(id: &str) -> Option<&'static BlockSpec> {
    BLOCKS.iter().find(|s| s.id == id)
}

pub fn item_spec(id: &str) -> Option<&'static ItemSpec> {
    ITEMS.iter().find(|s| s.id == id)
}

pub fn dim_label(dim: &str) -> &'static str {
    match dim {
        "minecraft:overworld" => "主世界",
        "minecraft:the_nether" => "下界",
        "minecraft:the_end" => "末地",
        _ => "其他维度",
    }
}

pub fn network_label(net: &str) -> &'static str {
    match net {
        "amethyst" => "紫水晶网络",
        "copper" => "铜制网络",
        "diamond" => "钻石网络",
        "emerald" => "绿宝石网络",
        "gold" => "金制网络",
        "lapis" => "青金石网络",
        "prismarine" => "海晶石网络",
        "redstone" => "红石网络",
        _ => "",
    }
}

fn facing_property() -> BlockStateProperty {
    BlockStateProperty::Enum {
        values: vec![
            "north".into(),
            "south".into(),
            "west".into(),
            "east".into(),
        ],
    }
}

fn half_property() -> BlockStateProperty {
    BlockStateProperty::Enum {
        values: vec!["lower".into(), "upper".into()],
    }
}

fn pillar_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    values.insert("lower".into(), vec![[0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375]]);
    values.insert("upper".into(), vec![[0.125, 0.0, 0.125, 0.875, 1.0, 0.875]]);
    BlockShapes {
        properties: vec!["half".into()],
        values,
        default: Some(vec![[0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375]]),
    }
}

fn portstone_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    values.insert("lower".into(), vec![[0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375]]);
    values.insert("upper".into(), vec![[0.1875, 0.0, 0.1875, 0.8125, 0.5, 0.8125]]);
    BlockShapes {
        properties: vec!["half".into()],
        values,
        default: Some(vec![[0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375]]),
    }
}

fn warp_plate_shapes() -> BlockShapes {
    BlockShapes {
        properties: Vec::new(),
        values: BTreeMap::new(),
        default: Some(vec![[0.0, 0.0, 0.0, 1.0, 0.125, 1.0]]),
    }
}

fn memorial_shapes() -> BlockShapes {
    BlockShapes {
        properties: Vec::new(),
        values: BTreeMap::new(),
        default: Some(vec![[0.1875, 0.0, 0.1875, 0.8125, 0.9375, 0.8125]]),
    }
}

fn portal_outline_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    values.insert("north".into(), vec![[0.0, 0.0, 0.375, 1.0, 1.0, 0.625]]);
    values.insert("south".into(), vec![[0.0, 0.0, 0.375, 1.0, 1.0, 0.625]]);
    values.insert("east".into(), vec![[0.375, 0.0, 0.0, 0.625, 1.0, 1.0]]);
    values.insert("west".into(), vec![[0.375, 0.0, 0.0, 0.625, 1.0, 1.0]]);
    BlockShapes {
        properties: vec!["facing".into()],
        values,
        default: Some(vec![[0.0, 0.0, 0.375, 1.0, 1.0, 0.625]]),
    }
}

/// Declare all 31 Waystones blocks for `Hooks::blocks`.
pub fn declare_blocks(out: &mut Vec<Block>) {
    for spec in BLOCKS {
        let mut block = Block::new(spec.id, "minecraft:heavy_core").with_item(spec.has_item);
        match spec.kind {
            BlockKind::Waystone => {
                block.properties = BlockProperties {
                    hardness: Some(5.0),
                    explosion_resistance: Some(2000.0),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:stone".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.state_properties.insert("half".into(), half_property());
                block.state_properties.insert("seen".into(), BlockStateProperty::Boolean);
                block.default_state.insert("facing".into(), "north".into());
                block.default_state.insert("half".into(), "lower".into());
                block.default_state.insert("seen".into(), "false".into());
                block.state_light = Some(StateLight {
                    properties: vec!["seen".into()],
                    values: BTreeMap::from([("true".to_string(), 9u8), ("false".to_string(), 0u8)]),
                    default: Some(0),
                });
                block.shapes = Some(pillar_shapes());
                block.collision_shapes = Some(pillar_shapes());
            }
            BlockKind::Sharestone => {
                block.properties = BlockProperties {
                    hardness: Some(5.0),
                    explosion_resistance: Some(2000.0),
                    light: Some(7),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:stone".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.state_properties.insert("half".into(), half_property());
                block.default_state.insert("facing".into(), "north".into());
                block.default_state.insert("half".into(), "lower".into());
                block.shapes = Some(pillar_shapes());
                block.collision_shapes = Some(pillar_shapes());
            }
            BlockKind::RuinedSharestone => {
                block.properties = BlockProperties {
                    hardness: Some(3.5),
                    explosion_resistance: Some(6.0),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:stone".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.state_properties.insert("half".into(), half_property());
                block.default_state.insert("facing".into(), "north".into());
                block.default_state.insert("half".into(), "lower".into());
                block.shapes = Some(pillar_shapes());
                block.collision_shapes = Some(pillar_shapes());
            }
            BlockKind::Portstone => {
                block.properties = BlockProperties {
                    hardness: Some(5.0),
                    explosion_resistance: Some(2000.0),
                    light: Some(5),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:stone".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.state_properties.insert("half".into(), half_property());
                block.default_state.insert("facing".into(), "north".into());
                block.default_state.insert("half".into(), "lower".into());
                block.shapes = Some(portstone_shapes());
                block.collision_shapes = Some(portstone_shapes());
            }
            BlockKind::WarpPlate => {
                block.properties = BlockProperties {
                    hardness: Some(5.0),
                    explosion_resistance: Some(2000.0),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:stone".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert(
                    "status".into(),
                    BlockStateProperty::Enum {
                        values: vec![
                            "empty".into(),
                            "attuning".into(),
                            "idle".into(),
                            "locked".into(),
                            "redstone_disabled".into(),
                            "warping".into(),
                            "warping_invalid".into(),
                        ],
                    },
                );
                block.default_state.insert("status".into(), "empty".into());
                block.state_light = Some(StateLight {
                    properties: vec!["status".into()],
                    values: BTreeMap::from([
                        ("idle".to_string(), 6u8),
                        ("attuning".to_string(), 10u8),
                        ("warping".to_string(), 12u8),
                    ]),
                    default: Some(0),
                });
                block.shapes = Some(warp_plate_shapes());
                block.collision_shapes = Some(warp_plate_shapes());
            }
            BlockKind::WarpPortal => {
                block.properties = BlockProperties {
                    hardness: Some(2.0),
                    explosion_resistance: Some(100.0),
                    light: Some(11),
                    sounds: Some("minecraft:amethyst_block".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.state_properties.insert("half".into(), half_property());
                block.default_state.insert("facing".into(), "north".into());
                block.default_state.insert("half".into(), "lower".into());
                block.shapes = Some(portal_outline_shapes());
                block.collision_shapes = Some(BlockShapes {
                    properties: Vec::new(),
                    values: BTreeMap::new(),
                    default: Some(Vec::new()),
                });
            }
            BlockKind::FleetingMemorial => {
                block.properties = BlockProperties {
                    hardness: Some(3.0),
                    explosion_resistance: Some(600.0),
                    light: Some(6),
                    requires_tool: Some(true),
                    sounds: Some("minecraft:deepslate".into()),
                    push_reaction: Some(PushReaction::Immoveable),
                    occludes: Some(false),
                    ..Default::default()
                };
                block.state_properties.insert("facing".into(), facing_property());
                block.default_state.insert("facing".into(), "north".into());
                block.shapes = Some(memorial_shapes());
                block.collision_shapes = Some(memorial_shapes());
            }
        }
        out.push(block);
    }
}

/// Declare all 19 standalone Waystones items for `Hooks::items`.
pub fn declare_items(out: &mut Vec<Item>) {
    for spec in ITEMS {
        let template = match spec.kind {
            ItemKind::DormantShard | ItemKind::AttunedShard | ItemKind::CrumblingAttunedShard => {
                "minecraft:amethyst_shard"
            }
            ItemKind::TwinboundFeather => "minecraft:feather",
            _ => "minecraft:paper",
        };
        let mut item = Item::new(spec.id, template);
        item.max_stack_size = Some(spec.max_stack);
        item.rarity = Some(match spec.kind {
            ItemKind::WarpStone | ItemKind::TwinboundFeather => Rarity::Rare,
            ItemKind::BlankScroll
            | ItemKind::BoundScroll
            | ItemKind::ReturnScroll
            | ItemKind::WarpScroll
            | ItemKind::PortalScroll
            | ItemKind::AttunedShard
            | ItemKind::CrumblingAttunedShard
            | ItemKind::Epitaph => Rarity::Uncommon,
            ItemKind::DormantShard => Rarity::Common,
        });
        out.push(item);
    }
}
