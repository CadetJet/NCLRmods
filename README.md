# Waystones for NCLR (`.hmod` / ABI 1 WASM)

将 BlayTheNinth 的 **Waystones (`waystones-fabric-26.4-26.4.0.1.jar`)** 移植为适配 [NativeCraftLauncherRust/NCLR](https://github.com/NativeCraftLauncherRust/NCLR)（Horizon 引擎 ABI 1 WASM）的 `.hmod` 模组工程。

> **关于版权与资源许可**：原版 Waystones 的贴图、模型、语言与配方资源版权归 BlayTheNinth 所有（`LICENSE_Waystones` 为 All Rights Reserved，其中 `returnScroll` 与 `warpStone` 图标基于 CC-BY-SA 3.0）。本移植工程仅用于个人学习与自用转换；如需公开分发，请先确认原作者许可。

## 已验证构建（NCLR V2.5.6 / ABI 1）

| 项目 | 值 |
|---|---|
| 产物 | `waystones.hmod`（约 4.3 MiB；SHA-256 以同目录 `SHA256SUMS.txt` / Actions 产物为准） |
| 目标客户端 | NCLR V2.5.6（NCLR commit `db705a550a0d0b92df7b04a3f21105262c77c7f8`，Horizon pin `2da1c007`） |
| 模组 ABI | 1（WASM 导出 `horizon_mod_abi`） |
| 工具链 | rustc 1.99.1 (`58cf8f9c35b355199727627d07ae34a4e2846d67`)，`wasm32-unknown-unknown`，`horizon-wasm` profile |
| 标准库链接 | `horizon-wasm-std-1.99.1.wasm` (`c1d04e08fb402134…`) |
| 校验结果 | `nclr-wasm-verify`：`package linking, API and initialization passed for 1 packages` / `package registration passed for 1 packages`；`cargo-horizon-mod check`：`{"ok":true,...}`；`horizon_mod_abi` 导出存在 |

> 验证范围：已完成 ABI/导入符号/清单/内容/资源与注册校验；当前环境没有 NCLR 客户端真机环境，因此未做设备内实际游玩回归测试。构建与校验由 GitHub Actions 工作流 `.github/workflows/build-hmod.yml` 在固定 NCLR V2.5.6 commit 上完成。

## 已移植内容

### 1. 资源与注册内容（完整 1:1 保留）
- **31 个方块**：
  - 10 种材质的传送石碑（`andesite_waystone`、`mossy_andesite_waystone`、`sandstone_waystone`、`blackstone_waystone`、`deepslate_waystone`、`end_stone_waystone`、`mud_bricks_waystone`、`prismarine_waystone`、`purpur_waystone`、`red_nether_bricks_waystone`）
  - 8 种颜色的共享石碑（`amethyst/copper/diamond/emerald/gold/lapis/prismarine/redstone_sharestone`）+ 破损共享石碑（`ruined_sharestone`）
  - 9 种传送石座（`portstone` 及 8 种宝石镶嵌变体）
  - 传送石盘（`warp_plate`）、传送门（`warp_portal`）、瞬忆碑（`fleeting_memorial`）
- **19 个独立物品**（连同 29 个方块物品共 **48 个可获取物品**）：
  - 9 种传送石（`warp_stone` 及 8 种宝石变体）
  - 5 种卷轴（`blank_scroll`、`bound_scroll`、`return_scroll`、`warp_scroll`、`portal_scroll`）
  - 3 种传送碎片（`dormant_shard`、`attuned_shard`、`crumbling_attuned_shard`）
  - 双生羽毛（`twinbound_feather`）、墓志铭（`epitaph`）
- **全部 54 个合成配方**（已将 Fabric 通用标签 `#c:nuggets/gold` 适配为原版 `minecraft:gold_nugget`，保证无额外前置即可合成）、29 个方块战利品表、24 种语言文件（含简体/繁体中文）、方块/物品标签与独立创造模式物品栏 `itemGroup.waystones.waystones`。

### 2. Rust / WASM 模组逻辑（NCLR ABI 1）
- **双格高石碑完整生命周期**：放置前检查上方空间，放置后自动朝向玩家并生成 `half=upper` 伴生方块；破坏任意半格自动清理另一半并同步注销记录。
- **传送石碑（Waystone）**：首次激活点亮符文（`seen=true` + 亮度 + 客户端末影紫色粒子）、打开命名与可见性设置界面；普通右键打开原版控件风格传送列表（支持实时搜索、按距离/名称排序、分页、经验等级显示、管理模式下编辑/忘却）；潜行+右键直接编辑名称与「全局可见」开关。
- **共享石碑（Sharestone）**：按材质/颜色自动分网（如紫水晶网络、钻石网络等），同色共享石碑之间互传。
- **传送石座（Portstone）**：单向出发点，不可作为传送目的地。
- **传送石盘（Warp Plate）与碎片**：用沉眠碎片（`dormant_shard`）右键石盘调谐得到共鸣碎片（`attuned_shard`），再用共鸣碎片右键另一块石盘建立配对链接；站上已配对的石盘约 1.5 秒自动触发传送。
- **传送石与 5 种卷轴**：
  - 传送石（`*_warp_stone`）：右键随时打开传送列表（带独立冷却，默认 30 秒）。
  - 传送卷轴（`warp_scroll`）：打开传送列表，传送成功后消耗 1 张。
  - 返回卷轴（`return_scroll`）：快速传回最近激活/使用过的石碑，消耗 1 张。
  - 空白/绑定卷轴（`blank_scroll` / `bound_scroll`）：对石碑右键将空白卷轴绑定并转为绑定卷轴；右键使用直接传回目标石碑并消耗 1 张。
  - 传送门卷轴（`portal_scroll`）：打开列表选定目的地后在面前生成临时双格传送门（`warp_portal`，持续 60 秒），走入即可传送。
- **存档级持久化**：
  - `<世界目录>/horizon-mod-data/waystones/stones.tsv`（石碑表）
  - `<世界目录>/horizon-mod-data/waystones/players.tsv`（玩家激活与绑定状态）
  - `<游戏目录>/horizon-mod-data/waystones/config.tsv`（全局冷却、跨维度、经验消耗等配置）
- **命令系统**：`/waystones help | list | tp <名称> | name <新名称> | global | remove | config ...`。

### 3. 与原版 Java Fabric 模组的已知差异
- 未移植依赖 Balm / Lithostitched / Shogi 规则引擎 / JourneyMap 的第三方联动、原版村庄世界生成注入及方块实体自定义符文渲染器（改由方块状态 `seen` 光照与客户端末影粒子呈现激活效果）。
- 绑定卷轴与共鸣碎片的绑定目标按玩家记录在存档数据中（不依赖自定义 Java DataComponent 序列化），因此多个绑定卷轴共享该玩家最近一次绑定的石碑目标。
- 不读取原 Java Fabric 版的 `SavedData` 存档；移植版使用自己的 TSV 存档文件。从 Java 版切换过来时，已激活石碑列表需要重新激活。

## 如何编译为 `.hmod`

NCLR 在 iOS 上加载的是针对 **Rust 1.99.1 (`58cf8f9c35b355199727627d07ae34a4e2846d67`)** 编译的 ABI 1 WASM `.hmod`。需要使用桌面环境（GitHub Actions 或本机 macOS / Linux）完成编译；官方开发文档见 <https://nclauncher.top/docs/sdk/>。

### 方式一：GitHub Actions 一键自动编译（推荐）
1. 将本目录推送到你自己的 GitHub 仓库（公开或私有均可）。
2. 在仓库的 **Actions** 页选择 **Build NCLR Waystones (.hmod)**，点击 **Run workflow**（或推送代码/打 `v*` 标签自动触发）。
3. 工作流会拉取固定的 NCLR V2.5.6 commit (`db705a550…`)、`prepare-horizon.sh`、用 Rust 1.99.1 编译 `waystones.hmod`，用 NCLR 的 `nclr-wasm-verify` 对照 `ios/wasm-std` 完成 ABI 1 链接校验，并执行 `cargo-horizon-mod check` 与 `horizon_mod_abi` 导出检查。
4. 构建完成后，在 Actions 的 **Artifacts** 中下载 `waystones-nclr-hmod` 即可得到 `waystones.hmod`。

### 方式二：本机 macOS / Linux 编译
```bash
# 安装工具链
rustup toolchain install 1.99.1 --profile minimal --component rust-src --target wasm32-unknown-unknown

# 获取与 NCLR V2.5.6 对应的 NCLR 仓库提交，然后执行构建与校验
mkdir -p ~/NCLR && git -C ~/NCLR init -q
git -C ~/NCLR remote add origin https://github.com/NativeCraftLauncherRust/NCLR.git
git -C ~/NCLR fetch --depth 1 origin db705a550a0d0b92df7b04a3f21105262c77c7f8
git -C ~/NCLR checkout -q FETCH_HEAD
NCLR_DIR=~/NCLR bash scripts/build-local.sh
```
构建产物将输出至 `dist/waystones.hmod`。

## 在 NCLR 中安装与使用
1. 将编译好的 `waystones.hmod` 传到 iPhone / iPad。
2. 打开 NCLR 启动器 → **模组** → **导入模组**，选择 `waystones.hmod` 并启用。
3. 重启游戏进入世界，在创造模式物品栏「Waystones / 传送石碑」页或通过合成表获取石碑与物品。
4. 在联机或内置服务器世界中，本模组为双端模组（`side = "both"`），单人世界自带内置服务器可直接使用。
