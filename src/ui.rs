//! Client-side Waystones UI screens and ambient portal particles.
//!
//! Uses only the verified NCLR ABI 1 `mod_api::client::widgets` and `ClientHost` surface:
//! - Selection screen (`SelectUi`): header with current stone & cooldown, search `TextField`,
//!   Sort toggle (Distance / Name), Manage mode toggle (Edit / Forget buttons per row),
//!   paginated destination buttons showing distance/dimension and XP level cost, and Prev/Close/Next.
//! - Edit screen (`EditUi`): name `TextField`, Global visibility toggle, Save / Delete / Cancel.
//! - Ambient `minecraft:portal` particles around nearby activated waystones, sharestones, and portals.

use crate::catalog::dim_label;
use crate::protocol::{
    ChannelTokens, ForgetWaystoneMsg, OpenEditMsg, OpenSelectMsg, RequestEditMsg,
    RequestTeleportMsg, SaveEditMsg, WaystoneEntryMsg,
};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    ClientHost, ClientTickPostEvent, DrawContext, Flow, IPayloadContext, ParticleKey,
    ParticleOptions, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, Text,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

pub const SCREEN_ID: &str = "waystones";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortMode {
    Distance,
    Name,
}

impl SortMode {
    fn toggle(self) -> Self {
        match self {
            Self::Distance => Self::Name,
            Self::Name => Self::Distance,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Distance => "排序: 距离",
            Self::Name => "排序: 名称",
        }
    }
}

struct SelectUi {
    title: String,
    current_name: String,
    origin_mode: i32,
    cooldown_secs: i32,
    entries: Vec<WaystoneEntryMsg>,
    query: String,
    sort: SortMode,
    manage_mode: bool,
    page: usize,
    widgets: Widgets,
    search_id: Option<WidgetId>,
    sort_id: Option<WidgetId>,
    manage_id: Option<WidgetId>,
    prev_id: Option<WidgetId>,
    close_id: Option<WidgetId>,
    next_id: Option<WidgetId>,
    row_ids: Vec<WidgetId>,
    edit_ids: Vec<Option<WidgetId>>,
    forget_ids: Vec<Option<WidgetId>>,
    page_entries: Vec<usize>,
    built_rows: usize,
    built_size: [f32; 2],
    opened: bool,
}

struct SelectLayout {
    size: [f32; 2],
    x: f32,
    w: f32,
    title1_y: f32,
    title2_y: f32,
    search_rect: [f32; 4],
    sort_rect: [f32; 4],
    manage_rect: [f32; 4],
    list_y: f32,
    row_h: f32,
    stride: f32,
    prev_rect: [f32; 4],
    close_rect: [f32; 4],
    next_rect: [f32; 4],
    rows: usize,
}

struct EditUi {
    uid_hi: i32,
    uid_lo: i32,
    block_label: String,
    group: String,
    is_global: bool,
    can_toggle_global: bool,
    can_delete: bool,
    widgets: Widgets,
    name_id: WidgetId,
    global_id: WidgetId,
    save_id: WidgetId,
    delete_id: Option<WidgetId>,
    cancel_id: WidgetId,
    opened: bool,
    focused: bool,
}

enum ClientOutbox {
    Teleport(RequestTeleportMsg),
    SaveEdit(SaveEditMsg),
    Forget(ForgetWaystoneMsg),
    RequestEdit(RequestEditMsg),
}

static SELECT_UI: Mutex<Option<SelectUi>> = Mutex::new(None);
static EDIT_UI: Mutex<Option<EditUi>> = Mutex::new(None);
static OUTBOX: Mutex<Vec<ClientOutbox>> = Mutex::new(Vec::new());
static PENDING_CLOSE: AtomicBool = AtomicBool::new(false);

static PORTAL_KEY: Mutex<Option<ParticleKey>> = Mutex::new(None);
static CLIENT_STONES: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());
static CLIENT_BEAT: AtomicU64 = AtomicU64::new(0);
static CLIENT_RNG: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

pub fn set_portal_particle(key: ParticleKey) {
    if let Ok(mut slot) = PORTAL_KEY.lock() {
        *slot = Some(key);
    }
}

fn push_outbox(msg: ClientOutbox) {
    if let Ok(mut q) = OUTBOX.lock() {
        q.push(msg);
    }
}

fn select_layout([w, h]: [f32; 2]) -> SelectLayout {
    let ww = (w - 20.0).clamp(210.0, 400.0);
    let x = (w - ww) / 2.0;
    let top = (h * 0.08).max(8.0);
    let title1_y = top;
    let title2_y = top + 14.0;
    let toolbar_y = title2_y + 16.0;

    let gap = 4.0;
    let btn_w = 66.0_f32.min((ww - 80.0) / 2.0).max(52.0);
    let search_w = (ww - btn_w * 2.0 - gap * 2.0).max(70.0);
    let search_rect = [x, toolbar_y, search_w, 20.0];
    let sort_rect = [x + search_w + gap, toolbar_y, btn_w, 20.0];
    let manage_rect = [x + search_w + gap + btn_w + gap, toolbar_y, btn_w, 20.0];

    let list_y = toolbar_y + 26.0;
    let nav_y = (h - 30.0).max(list_y + 26.0);
    let avail = (nav_y - 6.0 - list_y).max(24.0);
    let row_h = 20.0;
    let stride = 23.0;
    let rows = ((avail / stride).floor() as usize).clamp(1, 7);

    let nav_w = ((ww - gap * 2.0) / 3.0).max(50.0);
    let prev_rect = [x, nav_y, nav_w, 20.0];
    let close_rect = [x + nav_w + gap, nav_y, nav_w, 20.0];
    let next_rect = [x + (nav_w + gap) * 2.0, nav_y, ww - (nav_w + gap) * 2.0, 20.0];

    SelectLayout {
        size: [w, h],
        x,
        w: ww,
        title1_y,
        title2_y,
        search_rect,
        sort_rect,
        manage_rect,
        list_y,
        row_h,
        stride,
        prev_rect,
        close_rect,
        next_rect,
        rows,
    }
}

fn filtered_indices(ui: &SelectUi) -> Vec<usize> {
    let q = ui.query.trim().to_lowercase();
    let mut idxs: Vec<usize> = ui
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            q.is_empty()
                || e.name.to_lowercase().contains(&q)
                || e.group.to_lowercase().contains(&q)
                || dim_label(&e.dim).to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect();

    match ui.sort {
        SortMode::Distance => {
            idxs.sort_by(|&a, &b| {
                let ea = &ui.entries[a];
                let eb = &ui.entries[b];
                let ka = if ea.distance >= 0 { ea.distance } else { i32::MAX };
                let kb = if eb.distance >= 0 { eb.distance } else { i32::MAX };
                ka.cmp(&kb)
                    .then_with(|| ea.name.to_lowercase().cmp(&eb.name.to_lowercase()))
            });
        }
        SortMode::Name => {
            idxs.sort_by(|&a, &b| {
                let ea = &ui.entries[a];
                let eb = &ui.entries[b];
                ea.name.to_lowercase().cmp(&eb.name.to_lowercase())
            });
        }
    }
    idxs
}

fn rebuild_select(ui: &mut SelectUi, layout: &SelectLayout) {
    let filtered = filtered_indices(ui);
    let rows = layout.rows;
    let pages = filtered.len().div_ceil(rows).max(1);
    if ui.page >= pages {
        ui.page = pages - 1;
    }
    let start = ui.page * rows;
    ui.page_entries = filtered.into_iter().skip(start).take(rows).collect();

    let mut widgets = Widgets::new();

    let mut field = TextField::new(layout.search_rect, 48);
    field.message = "搜索传送石碑".into();
    field.suggestion = Some("搜索名称 / 维度…".into());
    if !ui.query.is_empty() {
        field.set_value(&ui.query);
    }
    let search_id = widgets.add_text_field(field);

    let sort_id = widgets.add_button(Button::new(
        layout.sort_rect,
        Text::literal(ui.sort.label().to_string()),
    ));
    let manage_label = if ui.manage_mode { "完成管理" } else { "管理" };
    let manage_id = widgets.add_button(Button::new(
        layout.manage_rect,
        Text::literal(manage_label.to_string()),
    ));

    let mut row_ids = Vec::with_capacity(ui.page_entries.len());
    let mut edit_ids = Vec::with_capacity(ui.page_entries.len());
    let mut forget_ids = Vec::with_capacity(ui.page_entries.len());

    let act_w = 40.0;
    let act_gap = 3.0;
    for (k, &entry_idx) in ui.page_entries.iter().enumerate() {
        let entry = &ui.entries[entry_idx];
        let y = layout.list_y + k as f32 * layout.stride;

        if ui.manage_mode {
            let main_w = (layout.w - (act_w + act_gap) * 2.0).max(80.0);
            let mut btn = Button::new(
                [layout.x, y, main_w, layout.row_h],
                Text::literal(entry.name.clone()),
            );
            btn.active = !entry.is_current;
            row_ids.push(widgets.add_button(btn));

            let mut ebtn = Button::new(
                [layout.x + main_w + act_gap, y, act_w, layout.row_h],
                Text::literal("编辑".to_string()),
            );
            ebtn.active = entry.can_edit;
            edit_ids.push(Some(widgets.add_button(ebtn)));

            let mut fbtn = Button::new(
                [
                    layout.x + main_w + act_gap + act_w + act_gap,
                    y,
                    act_w,
                    layout.row_h,
                ],
                Text::literal("忘却".to_string()),
            );
            fbtn.active = entry.can_remove;
            forget_ids.push(Some(widgets.add_button(fbtn)));
        } else {
            let mut btn = Button::new(
                [layout.x, y, layout.w, layout.row_h],
                Text::literal(entry.name.clone()),
            );
            btn.active = !entry.is_current;
            row_ids.push(widgets.add_button(btn));
            edit_ids.push(None);
            forget_ids.push(None);
        }
    }

    let mut prev = Button::new(layout.prev_rect, Text::literal("上一页".to_string()));
    prev.active = ui.page > 0;
    let prev_id = widgets.add_button(prev);

    let close_id = widgets.add_button(Button::new(
        layout.close_rect,
        Text::literal(format!("关闭 ({}/{})", ui.page + 1, pages)),
    ));

    let mut next = Button::new(layout.next_rect, Text::literal("下一页".to_string()));
    next.active = ui.page + 1 < pages;
    let next_id = widgets.add_button(next);

    ui.widgets = widgets;
    ui.search_id = Some(search_id);
    ui.sort_id = Some(sort_id);
    ui.manage_id = Some(manage_id);
    ui.prev_id = Some(prev_id);
    ui.close_id = Some(close_id);
    ui.next_id = Some(next_id);
    ui.row_ids = row_ids;
    ui.edit_ids = edit_ids;
    ui.forget_ids = forget_ids;
    ui.built_rows = rows;
    ui.built_size = layout.size;
}

fn focus_search(ui: &mut SelectUi, host: &dyn ClientHost) {
    if let Some(id) = ui.search_id {
        ui.widgets.set_focus(host, Some(id));
    }
}

fn edit_layout([w, h]: [f32; 2], can_delete: bool) -> (f32, f32, [f32; 4], [f32; 4], [f32; 4], [f32; 4], Option<[f32; 4]>) {
    let pw = (w - 32.0).clamp(190.0, 300.0);
    let x = (w - pw) / 2.0;
    let total = if can_delete { 132.0 } else { 106.0 };
    let top = ((h - total) / 2.0).max(12.0);
    let title_y = top;
    let sub_y = top + 13.0;
    let name_rect = [x, top + 28.0, pw, 20.0];
    let global_rect = [x, top + 54.0, pw, 20.0];
    let gap = 4.0;
    let half = (pw - gap) / 2.0;
    let save_rect = [x, top + 82.0, half, 20.0];
    let cancel_rect = [x + half + gap, top + 82.0, pw - half - gap, 20.0];
    let del_rect = can_delete.then_some([x, top + 108.0, pw, 20.0]);
    (title_y, sub_y, name_rect, global_rect, save_rect, cancel_rect, del_rect)
}

fn global_label(on: bool) -> String {
    if on {
        "可见性: 所有人可见 (全局)".to_string()
    } else {
        "可见性: 激活后可见".to_string()
    }
}

fn submit_edit(ui: &EditUi) {
    let name = ui
        .widgets
        .text_field(ui.name_id)
        .map(|f| f.value().to_string())
        .unwrap_or_default();
    push_outbox(ClientOutbox::SaveEdit(SaveEditMsg {
        uid_hi: ui.uid_hi,
        uid_lo: ui.uid_lo,
        name,
        is_global: ui.is_global,
    }));
    PENDING_CLOSE.store(true, Ordering::SeqCst);
}

// ── Network payload callbacks (Server -> Client) ──────────────────────────

pub fn on_open_select(msg: OpenSelectMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let layout = select_layout([360.0, 240.0]);
    let mut ui = SelectUi {
        title: msg.title,
        current_name: msg.current_name,
        origin_mode: msg.origin_mode,
        cooldown_secs: msg.cooldown_secs,
        entries: msg.entries,
        query: String::new(),
        sort: SortMode::Distance,
        manage_mode: false,
        page: 0,
        widgets: Widgets::new(),
        search_id: None,
        sort_id: None,
        manage_id: None,
        prev_id: None,
        close_id: None,
        next_id: None,
        row_ids: Vec::new(),
        edit_ids: Vec::new(),
        forget_ids: Vec::new(),
        page_entries: Vec::new(),
        built_rows: 0,
        built_size: [0.0, 0.0],
        opened: false,
    };
    rebuild_select(&mut ui, &layout);
    if let Ok(mut slot) = EDIT_UI.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = SELECT_UI.lock() {
        *slot = Some(ui);
    }
    if let Ok(host) = cx.client_host() {
        let opened = host.mod_screen() == Some(SCREEN_ID)
            || (host.mod_screen().is_none() && host.mod_screen_open(SCREEN_ID));
        if opened {
            if let Ok(mut slot) = SELECT_UI.lock() {
                if let Some(ui) = slot.as_mut() {
                    ui.opened = true;
                    focus_search(ui, host);
                }
            }
        }
    }
    Ok(())
}

pub fn on_open_edit(msg: OpenEditMsg, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let mut widgets = Widgets::new();
    let mut field = TextField::new([0.0, 0.0, 200.0, 20.0], 40);
    field.message = "石碑名称".into();
    field.suggestion = Some("输入石碑名称…".into());
    if !msg.name.is_empty() {
        field.set_value(&msg.name);
    }
    let name_id = widgets.add_text_field(field);

    let mut global_btn = Button::new(
        [0.0, 0.0, 200.0, 20.0],
        Text::literal(global_label(msg.is_global)),
    );
    global_btn.active = msg.can_toggle_global;
    let global_id = widgets.add_button(global_btn);

    let save_id = widgets.add_button(Button::new(
        [0.0, 0.0, 98.0, 20.0],
        Text::literal("保存".to_string()),
    ));
    let cancel_id = widgets.add_button(Button::new(
        [0.0, 0.0, 98.0, 20.0],
        Text::literal("取消".to_string()),
    ));
    let delete_id = if msg.can_delete {
        Some(widgets.add_button(Button::new(
            [0.0, 0.0, 200.0, 20.0],
            Text::literal("从列表中移除石碑".to_string()),
        )))
    } else {
        None
    };

    if let Ok(mut slot) = SELECT_UI.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = EDIT_UI.lock() {
        *slot = Some(EditUi {
            uid_hi: msg.uid_hi,
            uid_lo: msg.uid_lo,
            block_label: msg.block_label,
            group: msg.group,
            is_global: msg.is_global,
            can_toggle_global: msg.can_toggle_global,
            can_delete: msg.can_delete,
            widgets,
            name_id,
            global_id,
            save_id,
            delete_id,
            cancel_id,
            opened: false,
            focused: false,
        });
    }
    if let Ok(host) = cx.client_host() {
        let opened = host.mod_screen() == Some(SCREEN_ID)
            || (host.mod_screen().is_none() && host.mod_screen_open(SCREEN_ID));
        if opened {
            if let Ok(mut slot) = EDIT_UI.lock() {
                if let Some(ui) = slot.as_mut() {
                    ui.opened = true;
                    let fid = ui.name_id;
                    ui.widgets.set_focus(host, Some(fid));
                    ui.focused = true;
                }
            }
        }
    }
    Ok(())
}

// ── Screen hooks ──────────────────────────────────────────────────────────

pub fn screen_render_post(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(SCREEN_ID) {
        return;
    }
    let size = event.draw.size();
    let mouse = event.screen.mouse;
    let draw: &mut dyn DrawContext = &mut *event.draw;

    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let layout = select_layout(size);
                if ui.built_size != layout.size || ui.built_rows != layout.rows {
                    rebuild_select(ui, &layout);
                    focus_search(ui, host);
                }
                draw_select_ui(host, draw, ui, &layout, mouse);
                return;
            }
        }
    }

    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            draw_edit_ui(host, draw, ui, size, mouse);
        }
    }
}

fn draw_select_ui(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut SelectUi,
    layout: &SelectLayout,
    mouse: [f32; 2],
) {
    let [w, h] = layout.size;
    draw.fill([0.0, 0.0, w, h], 0x70000000);

    // Line 1: Title + optional current location
    if !ui.current_name.is_empty() {
        let label = "当前位置: ";
        let lw = draw.text_width(label);
        let vw = draw.text_width(&ui.current_name);
        let x0 = ((w - (lw + vw)) / 2.0).max(4.0);
        draw.text(label, [x0, layout.title1_y], 0xFFFFFF55, true);
        draw.text(&ui.current_name, [x0 + lw, layout.title1_y], 0xFFFFFFFF, true);
    } else {
        let tw = draw.text_width(&ui.title);
        draw.text(&ui.title, [(w - tw) / 2.0, layout.title1_y], 0xFFFFFF55, true);
    }

    // Line 2: Subtitle / cooldown
    let sub = if ui.cooldown_secs > 0 {
        format!("{} · 冷却剩余 {} 秒", ui.title, ui.cooldown_secs)
    } else {
        format!("{}（共 {} 个目的地）", ui.title, ui.entries.len())
    };
    let sw = draw.text_width(&sub);
    draw.text(
        &sub,
        [(w - sw) / 2.0, layout.title2_y],
        if ui.cooldown_secs > 0 { 0xFFFFAA55 } else { 0xFFE0E0E0 },
        true,
    );

    let _ = ui.widgets.draw(draw, host, mouse);

    // Overlay right-aligned distance / dimension and XP badge when not in manage mode
    if !ui.manage_mode {
        for (k, &entry_idx) in ui.page_entries.iter().enumerate() {
            let entry = &ui.entries[entry_idx];
            let y = layout.list_y + k as f32 * layout.stride + (layout.row_h - 8.0) / 2.0;

            let mut meta = if entry.is_current {
                "当前".to_string()
            } else if entry.distance >= 0 {
                format!("{}m", entry.distance)
            } else {
                dim_label(&entry.dim).to_string()
            };
            if entry.xp_cost > 0 && !entry.is_current {
                meta.push_str(&format!(" · {}级", entry.xp_cost));
            }
            if !entry.group.is_empty() {
                meta = format!("{} · {}", entry.group, meta);
            }
            let mw = draw.text_width(&meta);
            let color = if entry.is_current {
                0xFF909090
            } else if entry.xp_cost > 0 {
                0xFF80FF80
            } else {
                0xFFCCCCCC
            };
            draw.text(&meta, [layout.x + layout.w - 6.0 - mw, y], color, true);

            if entry.is_global {
                draw.text("★", [layout.x + 6.0, y], 0xFFFFD700, true);
            }
        }
    }

    if ui.page_entries.is_empty() {
        let empty = "没有匹配的传送目的地";
        let ew = draw.text_width(empty);
        draw.text(empty, [(w - ew) / 2.0, layout.list_y + 10.0], 0xFFB0B0B0, true);
    }
}

fn draw_edit_ui(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut EditUi,
    size: [f32; 2],
    mouse: [f32; 2],
) {
    let [w, h] = size;
    draw.fill([0.0, 0.0, w, h], 0x70000000);

    let (title_y, sub_y, name_rect, global_rect, save_rect, cancel_rect, del_rect) =
        edit_layout(size, ui.can_delete);

    let title = format!("编辑 {}", ui.block_label);
    let tw = draw.text_width(&title);
    draw.text(&title, [(w - tw) / 2.0, title_y], 0xFFFFFFFF, true);

    if !ui.group.is_empty() {
        let gw = draw.text_width(&ui.group);
        draw.text(&ui.group, [(w - gw) / 2.0, sub_y], 0xFFAAAAFF, true);
    }

    if let Some(f) = ui.widgets.text_field_mut(ui.name_id) {
        f.rect = name_rect;
    }
    if let Some(b) = ui.widgets.button_mut(ui.global_id) {
        b.rect = global_rect;
    }
    if let Some(b) = ui.widgets.button_mut(ui.save_id) {
        b.rect = save_rect;
    }
    if let Some(b) = ui.widgets.button_mut(ui.cancel_id) {
        b.rect = cancel_rect;
    }
    if let (Some(did), Some(rect)) = (ui.delete_id, del_rect) {
        if let Some(b) = ui.widgets.button_mut(did) {
            b.rect = rect;
        }
    }

    let _ = ui.widgets.draw(draw, host, mouse);
}

pub fn screen_mouse_button_pressed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    let mouse = event.screen.mouse;
    let size = [event.screen.rect[2], event.screen.rect[3]];

    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let layout = select_layout(size);
                let outcome = ui.widgets.mouse_pressed(host, mouse, event.button, event.modifiers);
                match outcome {
                    Outcome::Pressed(id) => {
                        if Some(id) == ui.close_id {
                            PENDING_CLOSE.store(true, Ordering::SeqCst);
                        } else if Some(id) == ui.sort_id {
                            ui.sort = ui.sort.toggle();
                            ui.page = 0;
                            rebuild_select(ui, &layout);
                            focus_search(ui, host);
                        } else if Some(id) == ui.manage_id {
                            ui.manage_mode = !ui.manage_mode;
                            rebuild_select(ui, &layout);
                            focus_search(ui, host);
                        } else if Some(id) == ui.prev_id {
                            if ui.page > 0 {
                                ui.page -= 1;
                                rebuild_select(ui, &layout);
                                focus_search(ui, host);
                            }
                        } else if Some(id) == ui.next_id {
                            let pages = filtered_indices(ui).len().div_ceil(layout.rows).max(1);
                            if ui.page + 1 < pages {
                                ui.page += 1;
                                rebuild_select(ui, &layout);
                                focus_search(ui, host);
                            }
                        } else if let Some(k) = ui.row_ids.iter().position(|&r| r == id) {
                            if let Some(&entry_idx) = ui.page_entries.get(k) {
                                let e = &ui.entries[entry_idx];
                                if !e.is_current {
                                    push_outbox(ClientOutbox::Teleport(RequestTeleportMsg {
                                        uid_hi: e.uid_hi,
                                        uid_lo: e.uid_lo,
                                        origin_mode: ui.origin_mode,
                                    }));
                                    PENDING_CLOSE.store(true, Ordering::SeqCst);
                                }
                            }
                        } else if let Some(k) = ui.edit_ids.iter().position(|&e| e == Some(id)) {
                            if let Some(&entry_idx) = ui.page_entries.get(k) {
                                let e = &ui.entries[entry_idx];
                                push_outbox(ClientOutbox::RequestEdit(RequestEditMsg {
                                    uid_hi: e.uid_hi,
                                    uid_lo: e.uid_lo,
                                }));
                            }
                        } else if let Some(k) = ui.forget_ids.iter().position(|&f| f == Some(id)) {
                            if let Some(&entry_idx) = ui.page_entries.get(k) {
                                let e = ui.entries.remove(entry_idx);
                                push_outbox(ClientOutbox::Forget(ForgetWaystoneMsg {
                                    uid_hi: e.uid_hi,
                                    uid_lo: e.uid_lo,
                                    delete_stone: false,
                                }));
                                rebuild_select(ui, &layout);
                                focus_search(ui, host);
                            }
                        }
                    }
                    Outcome::Ignored | Outcome::Handled => {
                        focus_search(ui, host);
                    }
                    _ => {}
                }
                return Flow::Cancel;
            }
        }
    }

    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            let (_, _, name_rect, global_rect, save_rect, cancel_rect, del_rect) =
                edit_layout(size, ui.can_delete);
            if let Some(f) = ui.widgets.text_field_mut(ui.name_id) {
                f.rect = name_rect;
            }
            if let Some(b) = ui.widgets.button_mut(ui.global_id) {
                b.rect = global_rect;
            }
            if let Some(b) = ui.widgets.button_mut(ui.save_id) {
                b.rect = save_rect;
            }
            if let Some(b) = ui.widgets.button_mut(ui.cancel_id) {
                b.rect = cancel_rect;
            }
            if let (Some(did), Some(rect)) = (ui.delete_id, del_rect) {
                if let Some(b) = ui.widgets.button_mut(did) {
                    b.rect = rect;
                }
            }
            let save_id = ui.save_id;
            let global_id = ui.global_id;
            let cancel_id = ui.cancel_id;
            let delete_id = ui.delete_id;
            let outcome = ui.widgets.mouse_pressed(host, mouse, event.button, event.modifiers);
            match outcome {
                Outcome::Pressed(id) if id == save_id => submit_edit(ui),
                Outcome::Pressed(id) if id == cancel_id => {
                    PENDING_CLOSE.store(true, Ordering::SeqCst);
                }
                Outcome::Pressed(id) if id == global_id && ui.can_toggle_global => {
                    ui.is_global = !ui.is_global;
                    let lbl = global_label(ui.is_global);
                    if let Some(b) = ui.widgets.button_mut(global_id) {
                        b.label = Text::literal(lbl);
                    }
                }
                Outcome::Pressed(id) if Some(id) == delete_id => {
                    push_outbox(ClientOutbox::Forget(ForgetWaystoneMsg {
                        uid_hi: ui.uid_hi,
                        uid_lo: ui.uid_lo,
                        delete_stone: true,
                    }));
                    PENDING_CLOSE.store(true, Ordering::SeqCst);
                }
                _ => {}
            }
            return Flow::Cancel;
        }
    }

    Flow::Continue
}

pub fn screen_mouse_button_released_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let _ = ui.widgets.mouse_released(event.button);
                return Flow::Cancel;
            }
        }
    }
    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            let _ = ui.widgets.mouse_released(event.button);
            return Flow::Cancel;
        }
    }
    Flow::Continue
}

pub fn screen_mouse_dragged_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseDraggedPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let _ = ui.widgets.mouse_dragged(host, event.screen.mouse, event.button);
                return Flow::Cancel;
            }
        }
    }
    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            let _ = ui.widgets.mouse_dragged(host, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
    }
    Flow::Continue
}

pub fn screen_mouse_scrolled_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseScrolledPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    let size = [event.screen.rect[2], event.screen.rect[3]];
    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let layout = select_layout(size);
                let pages = filtered_indices(ui).len().div_ceil(layout.rows).max(1);
                if event.scroll[1] < 0.0 && ui.page + 1 < pages {
                    ui.page += 1;
                    rebuild_select(ui, &layout);
                    focus_search(ui, host);
                } else if event.scroll[1] > 0.0 && ui.page > 0 {
                    ui.page -= 1;
                    rebuild_select(ui, &layout);
                    focus_search(ui, host);
                }
                return Flow::Cancel;
            }
        }
    }
    Flow::Continue
}

pub fn screen_key_pressed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenKeyPressedPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    let size = [event.screen.rect[2], event.screen.rect[3]];

    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                if event.key == "key.keyboard.escape" {
                    PENDING_CLOSE.store(true, Ordering::SeqCst);
                    return Flow::Cancel;
                }
                let layout = select_layout(size);
                let sid = ui.search_id;
                let outcome = ui.widgets.key_pressed(host, event.key, event.modifiers);
                if let Outcome::Changed(id) = outcome {
                    if Some(id) == sid {
                        ui.query = ui
                            .widgets
                            .text_field(id)
                            .map(|f| f.value().to_string())
                            .unwrap_or_default();
                        ui.page = 0;
                        rebuild_select(ui, &layout);
                        focus_search(ui, host);
                    }
                }
                return Flow::Cancel;
            }
        }
    }

    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if event.key == "key.keyboard.escape" {
                PENDING_CLOSE.store(true, Ordering::SeqCst);
                return Flow::Cancel;
            }
            let save_id = ui.save_id;
            let outcome = ui.widgets.key_pressed(host, event.key, event.modifiers);
            if outcome == Outcome::Pressed(save_id) || matches!(outcome, Outcome::Submitted(_)) {
                submit_edit(ui);
                return Flow::Cancel;
            }
            return if outcome.handled() { Flow::Cancel } else { Flow::Continue };
        }
    }

    Flow::Continue
}

pub fn screen_char_typed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenCharTypedPreEvent<'_>,
) -> Flow {
    if host.mod_screen() != Some(SCREEN_ID) {
        return Flow::Continue;
    }
    let size = [event.screen.rect[2], event.screen.rect[3]];

    if let Ok(mut guard) = SELECT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            if ui.opened {
                let layout = select_layout(size);
                let sid = ui.search_id;
                let outcome = ui.widgets.char_typed(host, event.c);
                if let Outcome::Changed(id) = outcome {
                    if Some(id) == sid {
                        ui.query = ui
                            .widgets
                            .text_field(id)
                            .map(|f| f.value().to_string())
                            .unwrap_or_default();
                        ui.page = 0;
                        rebuild_select(ui, &layout);
                        focus_search(ui, host);
                    }
                }
                return if outcome.handled() { Flow::Cancel } else { Flow::Continue };
            }
        }
    }

    if let Ok(mut guard) = EDIT_UI.lock() {
        if let Some(ui) = guard.as_mut() {
            let outcome = ui.widgets.char_typed(host, event.c);
            return if outcome.handled() { Flow::Cancel } else { Flow::Continue };
        }
    }

    Flow::Continue
}

pub fn client_tick_post(
    host: &mut dyn ClientHost,
    tokens: Option<&ChannelTokens>,
    _event: &mut ClientTickPostEvent,
) {
    // 1. Flush queued client -> server packets
    let queued: Vec<ClientOutbox> = OUTBOX
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    if let Some(tok) = tokens {
        for msg in queued {
            match msg {
                ClientOutbox::Teleport(m) => {
                    let _ = tok.teleport.send(host, &m);
                }
                ClientOutbox::SaveEdit(m) => {
                    let _ = tok.save_edit.send(host, &m);
                }
                ClientOutbox::Forget(m) => {
                    let _ = tok.forget.send(host, &m);
                }
                ClientOutbox::RequestEdit(m) => {
                    let _ = tok.request_edit.send(host, &m);
                }
            }
        }
    }

    // 2. Close screen if requested
    if PENDING_CLOSE.swap(false, Ordering::SeqCst) {
        host.mod_screen_close(SCREEN_ID);
        if let Ok(mut s) = SELECT_UI.lock() {
            *s = None;
        }
        if let Ok(mut e) = EDIT_UI.lock() {
            *e = None;
        }
    }

    // 3. Open pending SelectUi or EditUi when no other screen is open
    let mut try_open_select = false;
    if let Ok(mut slot) = SELECT_UI.lock() {
        if let Some(ui) = slot.as_mut() {
            if ui.opened {
                if host.mod_screen() != Some(SCREEN_ID) {
                    *slot = None;
                }
            } else if host.mod_screen().is_none() {
                try_open_select = true;
            }
        }
    }
    if try_open_select {
        if host.mod_screen_open(SCREEN_ID) {
            if let Ok(mut slot) = SELECT_UI.lock() {
                if let Some(ui) = slot.as_mut() {
                    ui.opened = true;
                    focus_search(ui, host);
                }
            }
        }
    } else {
        let mut try_open_edit = false;
        if let Ok(mut slot) = EDIT_UI.lock() {
            if let Some(ui) = slot.as_mut() {
                if ui.opened {
                    if host.mod_screen() != Some(SCREEN_ID) {
                        *slot = None;
                    }
                } else if host.mod_screen().is_none() {
                    try_open_edit = true;
                }
            }
        }
        if try_open_edit && host.mod_screen_open(SCREEN_ID) {
            if let Ok(mut slot) = EDIT_UI.lock() {
                if let Some(ui) = slot.as_mut() {
                    ui.opened = true;
                    if !ui.focused {
                        let fid = ui.name_id;
                        ui.widgets.set_focus(host, Some(fid));
                        ui.focused = true;
                    }
                }
            }
        }
    }

    // 4. Local ambient portal particles around active Waystones
    spawn_ambient_particles(host);
}

fn next_rand() -> f64 {
    let mut x = CLIENT_RNG.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    CLIENT_RNG.store(x, Ordering::Relaxed);
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn spawn_ambient_particles(host: &mut dyn ClientHost) {
    let Some(key) = PORTAL_KEY.lock().ok().and_then(|k| *k) else {
        return;
    };
    let Some(entity) = host.camera_entity() else {
        return;
    };
    let Some(pos) = entity.position(host) else {
        return;
    };
    let Some(level) = entity.level(host) else {
        return;
    };

    let beat = CLIENT_BEAT.fetch_add(1, Ordering::Relaxed);
    if beat % 15 == 0 {
        let cx = pos[0].floor() as i32;
        let cy = pos[1].floor() as i32;
        let cz = pos[2].floor() as i32;
        let mut found = Vec::new();
        {
            let h: &dyn mod_api::Host = &*host;
            for x in (cx - 10)..=(cx + 10) {
                for z in (cz - 10)..=(cz + 10) {
                    for y in (cy - 4)..=(cy + 6) {
                        if level.block_property(h, [x, y, z], "seen").as_deref() == Some("true")
                            && level.block_property(h, [x, y, z], "half").as_deref() == Some("lower")
                        {
                            found.push([x, y, z]);
                        }
                    }
                }
            }
        }
        if let Ok(mut slot) = CLIENT_STONES.lock() {
            *slot = found;
        }
    }

    let stones = CLIENT_STONES
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    if stones.is_empty() {
        return;
    }

    let options = ParticleOptions::simple(key);
    for s in stones {
        if next_rand() > 0.55 {
            continue;
        }
        let ang = next_rand() * std::f64::consts::TAU;
        let rad = 0.42 + next_rand() * 0.25;
        let h = 0.15 + next_rand() * 1.65;
        let at = [
            s[0] as f64 + 0.5 + ang.cos() * rad,
            s[1] as f64 + h,
            s[2] as f64 + 0.5 + ang.sin() * rad,
        ];
        let vx = (next_rand() - 0.5) * 0.04;
        let vy = 0.02 + next_rand() * 0.04;
        let vz = (next_rand() - 0.5) * 0.04;
        let _ = host.add_particle(&options, at, [vx, vy, vz]);
    }
}
