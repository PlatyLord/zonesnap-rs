#![windows_subsystem = "windows"]

mod config;
mod edge_resize;
mod gui;
mod hook;
mod hotkeys;
mod icon;
mod monitor;
mod overlay;
mod startup;
mod tray;
mod window_ops;

use crate::config::{config_modified_time, config_path, Config, EdgeResizeConfig, Layout, LayoutMode};
use crate::edge_resize::{
    EdgeResizeManager, WM_ZONESNAP_FG_CHANGED, WM_ZONESNAP_HANDLE_DOWN, WM_ZONESNAP_HANDLE_UP,
};
use crate::hook::{
    is_modifier_vk_down, HookEvent, HookMode, HookSharedState, HookThread, WM_ZONESNAP_EVENT,
};
use crate::hotkeys::{
    is_mouse_vk, modifier_to_vk, optional_modifier_to_vk, HotkeyManager, HotkeyRegResult,
    HOTKEY_ACTIVATE_OVERLAY, HOTKEY_OPEN_SETTINGS,
};
use crate::monitor::{enumerate_monitors, monitor_from_point, MonitorInfo, Rect};
use crate::overlay::{
    custom_zone_pixel_rect, grid_cell_at, grid_span_rect, hit_test_custom_zones, union_rects,
    OverlayRenderState, OverlayWindow,
};
use crate::tray::{
    TrayIcon, TrayMonitorLayouts, IDM_EXIT, IDM_LAYOUT_BASE, IDM_PAUSE, IDM_RELOAD, IDM_SETTINGS,
    WM_TRAYICON,
};
use crate::window_ops::{
    cancel_modal_move, can_resize_target_uipi, clip_cursor_to_monitor, compute_resized_rect,
    detect_nearest_corner, detect_resize_edges, get_root_window_at, get_window_rect,
    hwnd_to_isize, is_excluded_for_titlebar_snap, is_manageable_window, is_maximizable_window,
    is_resizable_window, is_titlebar_hit, is_valid_window, isize_to_hwnd,
    maximize_window_on_monitor, move_window_nosize, query_min_track_size,
    replay_mouse_button_click, resize_window, restore_if_maximized, restore_unsnapped_window,
    restore_unsnapped_window_for_standard_drag, send_menu_mask_key, snap_window_flush,
    unclip_cursor, ResizeEdges,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW,
    GetAncestor, GetCursorPos, GetForegroundWindow, GetMessageW, KillTimer, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
    ShowWindow, TranslateMessage, GA_ROOT, HWND_MESSAGE, MSG, SW_RESTORE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
};

const TIMER_TOAST_HIDE: usize = 1;
const TIMER_POST_SNAP_REVERIFY: usize = 2;
const TIMER_CONFIG_WATCH: usize = 3;
const TIMER_OVERLAY_IDLE_EVICT: usize = 4;
const TIMER_RESIZE_FLUSH: usize = 5;
const OVERLAY_IDLE_EVICT_MS: u32 = 10_000;
const RESIZE_MIN_INTERVAL: Duration = Duration::from_millis(8);

fn find_monitor_at(monitors: &mut Vec<MonitorInfo>, x: i32, y: i32) -> Option<MonitorInfo> {
    if let Some(m) = monitors.iter().find(|m| m.rc_monitor.contains(x, y)) {
        return Some(m.clone());
    }
    let found = monitor_from_point(x, y);
    if found.is_some() {
        *monitors = enumerate_monitors();
    }
    found
}

fn hide_overlay_and_schedule(overlay: &mut OverlayWindow, daemon_hwnd: HWND) {
    overlay.hide();
    if overlay.has_allocated_buffers() {
        unsafe {
            let _ = SetTimer(
                daemon_hwnd,
                TIMER_OVERLAY_IDLE_EVICT,
                OVERLAY_IDLE_EVICT_MS,
                None,
            );
        }
    }
}

fn cancel_overlay_idle_evict(daemon_hwnd: HWND) {
    unsafe {
        let _ = KillTimer(daemon_hwnd, TIMER_OVERLAY_IDLE_EVICT);
    }
}

pub fn reload_window_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("ZoneSnap_ReloadConfig")) }
}

pub fn open_settings_window_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("ZoneSnap_OpenSettings")) }
}

struct MutexGuard(HANDLE);
impl Drop for MutexGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Clone)]
enum DragSession {
    None,
    MaybeStandard {
        hwnd: isize,
        start_x: i32,
        start_y: i32,
        start_rect: Rect,
        titlebar_hit: bool,
    },
    Standard {
        hwnd: isize,
    },
    AltMove {
        hwnd: isize,
        grab_offset_x: i32,
        grab_offset_y: i32,
        can_maximize: bool,
        last_pos: Option<(i32, i32)>,
        maximize_target: Option<MonitorInfo>,
    },
    AltResize {
        hwnd: isize,
        start_x: i32,
        start_y: i32,
        orig_rect: Rect,
        edges: ResizeEdges,
        min_w: i32,
        min_h: i32,
        last_applied_rect: Rect,
        pending_rect: Option<Rect>,
        last_resize_at: Instant,
        flush_timer_armed: bool,
        from_edge_handle: bool,
    },
}

struct OverlaySession {
    target_hwnd: isize,
    from_hotkey: bool,
    return_drag: DragSession,
    monitor: MonitorInfo,
    grid_selecting: bool,
    grid_anchor: Option<(u32, u32)>,
    grid_current: Option<(u32, u32)>,
    shift_held: bool,
    merged_zones: Vec<usize>,
    active_zones: HashSet<usize>,
    target_rect: Option<Rect>,
    toast_text: Option<String>,
}

struct DaemonState {
    daemon_hwnd: HWND,
    shared: Arc<HookSharedState>,
    rx: Receiver<HookEvent>,
    overlay: OverlayWindow,
    config: Config,
    cached_config_path: Option<PathBuf>,
    last_config_mtime: Option<SystemTime>,
    monitors: Vec<MonitorInfo>,
    reload_msg: u32,
    open_settings_msg: u32,
    paused: bool,
    tray: Option<TrayIcon>,
    taskbar_created_msg: u32,
    tray_layout_map: Vec<(String, usize)>,
    snapped_cache: HashMap<isize, Rect>,
    pending_reverify_snap: Option<(isize, Rect)>,
    watch_ticks: u32,
    hotkeys: HotkeyManager,
    drag: DragSession,
    overlay_session: Option<OverlaySession>,
    cursor_locked: bool,
    edge_resize: EdgeResizeManager,
    settings_child: Option<std::process::Child>,
}

impl DaemonState {
    #[allow(clippy::too_many_arguments)]
    fn new(
        daemon_hwnd: HWND,
        shared: Arc<HookSharedState>,
        rx: Receiver<HookEvent>,
        overlay: OverlayWindow,
        config: Config,
        last_config_mtime: Option<SystemTime>,
        monitors: Vec<MonitorInfo>,
        reload_msg: u32,
        open_settings_msg: u32,
        tray: Option<TrayIcon>,
        taskbar_created_msg: u32,
        hotkeys: HotkeyManager,
    ) -> Self {
        Self {
            daemon_hwnd,
            shared,
            rx,
            overlay,
            config,
            cached_config_path: config_path().ok(),
            last_config_mtime,
            monitors,
            reload_msg,
            open_settings_msg,
            paused: false,
            tray,
            taskbar_created_msg,
            tray_layout_map: Vec::new(),
            snapped_cache: HashMap::new(),
            pending_reverify_snap: None,
            watch_ticks: 0,
            hotkeys,
            drag: DragSession::None,
            overlay_session: None,
            cursor_locked: false,
            edge_resize: EdgeResizeManager::new(),
            settings_child: None,
        }
    }

    fn prune_snapped_cache(&mut self) {
        self.snapped_cache
            .retain(|&raw, _| is_valid_window(isize_to_hwnd(raw)));
    }

    fn prepare_tray_menu(&mut self) -> Vec<TrayMonitorLayouts> {
        self.check_and_reload_if_changed();
        let monitors = enumerate_monitors();
        self.monitors = monitors.clone();
        self.config.ensure_monitors(&monitors);

        self.tray_layout_map.clear();
        let mut menus = Vec::with_capacity(monitors.len());
        for m in &monitors {
            let key = m.profile_key();
            if let Some(prof) = self.config.monitors.get(&key) {
                let monitor_label = m.display_label();
                let active_idx = prof
                    .active_layout_index
                    .min(prof.layouts.len().saturating_sub(1));
                let mut items = Vec::with_capacity(prof.layouts.len());
                for (idx, layout) in prof.layouts.iter().enumerate() {
                    let cmd_id = IDM_LAYOUT_BASE + self.tray_layout_map.len();
                    self.tray_layout_map.push((key.clone(), idx));
                    items.push((cmd_id, layout.name.clone(), idx == active_idx));
                }
                menus.push(TrayMonitorLayouts {
                    monitor_label,
                    items,
                });
            }
        }
        menus
    }

    fn select_tray_layout(&mut self, cmd_id: usize) {
        let Some(offset) = cmd_id.checked_sub(IDM_LAYOUT_BASE) else {
            return;
        };
        let Some((key, layout_idx)) = self.tray_layout_map.get(offset).cloned() else {
            return;
        };
        if let Some(prof) = self.config.monitors.get_mut(&key) {
            if layout_idx < prof.layouts.len() {
                prof.active_layout_index = layout_idx;
                let _ = self.config.save();
                self.last_config_mtime = config_modified_time();
            }
        }
    }

    fn reload_config(&mut self) {
        let monitors = enumerate_monitors();
        let res = Config::load_with_status(&monitors);
        if let Some(err) = res.parse_error {
            if let Some(tray) = &self.tray {
                tray.show_balloon(
                    "ZoneSnap — Config Error",
                    &format!("Could not parse zones.json ({err}). Keeping defaults in memory."),
                    true,
                );
            }
        }
        self.apply_config(res.config);
        self.last_config_mtime = config_modified_time();
    }

    fn check_and_reload_if_changed(&mut self) {
        let mtime = self
            .cached_config_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok()?.modified().ok())
            .or_else(config_modified_time);
        if mtime.is_some() && mtime != self.last_config_mtime {
            self.reload_config();
        }
    }

    fn notify_hotkey_failures(&self, res: HotkeyRegResult) {
        if res.activate_ok && res.settings_ok {
            return;
        }
        let mut failed = Vec::new();
        if !res.activate_ok {
            failed.push(format!(
                "Overlay ({} + {})",
                self.config.hotkeys.activate_overlay.modifiers.join("+"),
                self.config.hotkeys.activate_overlay.key
            ));
        }
        if !res.settings_ok {
            failed.push(format!(
                "Settings ({} + {})",
                self.config.hotkeys.open_settings.modifiers.join("+"),
                self.config.hotkeys.open_settings.key
            ));
        }
        if let Some(tray) = &self.tray {
            tray.show_balloon(
                "ZoneSnap — Hotkey Conflict",
                &format!(
                    "Windows could not register: {}. Another app may own that shortcut.",
                    failed.join(", ")
                ),
                true,
            );
        }
    }

    fn apply_config(&mut self, cfg: Config) {
        self.shared.set_excluded_apps(cfg.excluded_map());
        self.shared.move_mod_vk.store(
            modifier_to_vk(&cfg.hotkeys.move_resize_modifier),
            Ordering::Release,
        );
        self.shared.lock_mod_vk.store(
            modifier_to_vk(&cfg.hotkeys.monitor_lock_modifier),
            Ordering::Release,
        );
        self.shared.corner_mod_vk.store(
            optional_modifier_to_vk(&cfg.hotkeys.corner_resize_modifier),
            Ordering::Release,
        );
        let hk_res = if self.paused {
            self.hotkeys.unregister_all(self.daemon_hwnd);
            HotkeyRegResult {
                activate_ok: true,
                settings_ok: true,
            }
        } else {
            self.hotkeys.register_all(
                self.daemon_hwnd,
                &cfg.hotkeys.activate_overlay,
                &cfg.hotkeys.open_settings,
            )
        };
        self.config = cfg;
        if !self.paused {
            self.notify_hotkey_failures(hk_res);
        }
        self.refresh_edge_resize_config();
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.shared.paused.store(self.paused, Ordering::Release);
        if self.paused {
            self.end_drag();
            self.hotkeys.unregister_all(self.daemon_hwnd);
            self.refresh_edge_resize_config();
            if let Some(tray) = &mut self.tray {
                tray.set_tooltip("ZoneSnap — Paused");
            }
        } else {
            let hk_res = self.hotkeys.register_all(
                self.daemon_hwnd,
                &self.config.hotkeys.activate_overlay,
                &self.config.hotkeys.open_settings,
            );
            self.notify_hotkey_failures(hk_res);
            self.refresh_edge_resize_config();
            if let Some(tray) = &mut self.tray {
                tray.set_tooltip("ZoneSnap \u{2014} Portable Window Manager");
            }
        }
    }

    fn refresh_edge_resize_config(&mut self) {
        let excluded = self.config.excluded_map();
        let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
        let disabled_cfg = EdgeResizeConfig {
            enabled: false,
            ..self.config.edge_resize.clone()
        };
        let cfg = if self.paused {
            &disabled_cfg
        } else {
            &self.config.edge_resize
        };
        self.edge_resize.apply_config(
            cfg,
            self.daemon_hwnd,
            &self.shared,
            &mut self.monitors,
            &excluded,
            overlay_hwnd,
        );
    }

    fn refresh_edge_resize_target(&mut self) {
        if self.paused {
            return;
        }
        let excluded = self.config.excluded_map();
        let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
        self.edge_resize.refresh_foreground(
            &self.config.edge_resize,
            &self.shared,
            &mut self.monitors,
            &excluded,
            overlay_hwnd,
        );
    }

    fn start_edge_handle_resize(&mut self) {
        if self.shared.mode() != HookMode::Idle {
            return;
        }
        let Some((hwnd_raw, _, edges)) = self.edge_resize.begin_drag_capture(&self.shared) else {
            return;
        };
        let hwnd = isize_to_hwnd(hwnd_raw);
        if !is_valid_window(hwnd) || !is_resizable_window(hwnd) {
            self.edge_resize.end_drag_capture(&self.shared);
            return;
        }
        let Some(orig_rect) = get_window_rect(hwnd) else {
            self.edge_resize.end_drag_capture(&self.shared);
            return;
        };
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.snapped_cache.remove(&hwnd_raw);
        let (min_w, min_h) = query_min_track_size(hwnd);
        self.drag = DragSession::AltResize {
            hwnd: hwnd_raw,
            start_x: pt.x,
            start_y: pt.y,
            orig_rect,
            edges,
            min_w,
            min_h,
            last_applied_rect: orig_rect,
            pending_rect: None,
            last_resize_at: Instant::now() - RESIZE_MIN_INTERVAL,
            flush_timer_armed: false,
            from_edge_handle: true,
        };
        self.shared.set_mode(HookMode::EdgeResizing);
    }

    fn finish_edge_handle_resize(&mut self) {
        if let DragSession::AltResize {
            hwnd,
            pending_rect: Some(final_rect),
            last_applied_rect,
            from_edge_handle: true,
            ..
        } = self.drag
        {
            unsafe {
                let _ = KillTimer(self.daemon_hwnd, TIMER_RESIZE_FLUSH);
            }
            if final_rect != last_applied_rect {
                resize_window(isize_to_hwnd(hwnd), final_rect);
            }
        }
        if matches!(
            self.drag,
            DragSession::AltResize {
                from_edge_handle: true,
                ..
            }
        ) {
            self.end_drag();
        }
    }

    fn handle_display_change(&mut self) {
        let monitors = enumerate_monitors();
        self.monitors = monitors.clone();
        if self.config.ensure_monitors(&monitors) {
            let _ = self.config.save();
            self.last_config_mtime = config_modified_time();
        }
        if self.overlay_session.is_none() && !self.overlay.is_visible() {
            cancel_overlay_idle_evict(self.daemon_hwnd);
            self.overlay.release_idle_buffers();
        }
        if self.shared.mode() == HookMode::Idle {
            self.refresh_edge_resize_target();
        }
    }

    fn update_cursor_lock(&mut self, locked: bool, cursor_x: i32, cursor_y: i32) {
        if locked == self.cursor_locked {
            return;
        }
        if locked {
            if let Some(mon) = find_monitor_at(&mut self.monitors, cursor_x, cursor_y) {
                clip_cursor_to_monitor(&mon);
                self.cursor_locked = true;
            }
        } else {
            unclip_cursor();
            self.cursor_locked = false;
        }
    }

    fn end_drag(&mut self) {
        unsafe {
            let _ = KillTimer(self.daemon_hwnd, TIMER_RESIZE_FLUSH);
        }
        if self.cursor_locked {
            unclip_cursor();
            self.cursor_locked = false;
        }
        hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
        self.overlay_session = None;
        self.drag = DragSession::None;
        self.shared.set_mode(HookMode::Idle);
        self.edge_resize.end_drag_capture(&self.shared);
        if self.config.edge_resize.enabled {
            self.refresh_edge_resize_target();
        }
    }

    fn flush_pending_resize(&mut self) {
        if let DragSession::AltResize {
            hwnd,
            ref mut pending_rect,
            ref mut last_applied_rect,
            ref mut last_resize_at,
            ref mut flush_timer_armed,
            ..
        } = self.drag
        {
            *flush_timer_armed = false;
            if let Some(final_rect) = pending_rect.take() {
                if final_rect != *last_applied_rect {
                    resize_window(isize_to_hwnd(hwnd), final_rect);
                    *last_applied_rect = final_rect;
                    *last_resize_at = Instant::now();
                }
            }
        }
    }

    fn clear_toast(&mut self) {
        if let Some(sess) = &mut self.overlay_session {
            sess.toast_text = None;
            self.render_overlay();
        }
    }

    fn reverify_pending_snap(&mut self) {
        if let Some((hwnd_raw, target)) = self.pending_reverify_snap.take() {
            let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
            snap_window_flush(
                isize_to_hwnd(hwnd_raw),
                target,
                &mut self.snapped_cache,
                overlay_hwnd,
            );
        }
    }

fn should_use_corner_resize(resize_corner_default: bool, alt_mod_held: bool) -> bool {
    resize_corner_default ^ alt_mod_held
}

fn should_start_shift_merge(
    from_hotkey: bool,
    hotkey_uses_shift: bool,
    from_alt_move: bool,
    move_mod_is_shift: bool,
    shift_phys_down: bool,
) -> bool {
    if !shift_phys_down {
        return false;
    }
    if from_hotkey && hotkey_uses_shift {
        return false;
    }
    if !from_hotkey && from_alt_move && move_mod_is_shift {
        return false;
    }
    true
}

    fn show_overlay(&mut self, target_hwnd: isize, x: i32, y: i32, from_hotkey: bool) {
        self.edge_resize.hide_handle(&self.shared);
        let Some(mon) = find_monitor_at(&mut self.monitors, x, y) else {
            return;
        };
        let lock_vk = self.shared.lock_mod_vk.load(Ordering::Acquire);
        let lock_phys_down = is_modifier_vk_down(lock_vk);
        let shift_phys_down = is_modifier_vk_down(VK_SHIFT.0 as i32);
        self.shared.sync_modifier_states(lock_phys_down, shift_phys_down);

        let return_drag = if from_hotkey {
            DragSession::None
        } else {
            std::mem::replace(&mut self.drag, DragSession::None)
        };
        let from_alt_move = matches!(return_drag, DragSession::AltMove { .. });
        let hotkey_uses_shift = self
            .config
            .hotkeys
            .activate_overlay
            .uses_modifier_vk(VK_SHIFT.0 as i32);
        let move_mod_is_shift = self.shared.move_mod_vk.load(Ordering::Acquire) == VK_SHIFT.0 as i32;
        let shift_held = Self::should_start_shift_merge(
            from_hotkey,
            hotkey_uses_shift,
            from_alt_move,
            move_mod_is_shift,
            shift_phys_down,
        );

        let mut sess = OverlaySession {
            target_hwnd,
            from_hotkey,
            return_drag,
            monitor: mon,
            grid_selecting: false,
            grid_anchor: None,
            grid_current: None,
            shift_held,
            merged_zones: Vec::new(),
            active_zones: HashSet::new(),
            target_rect: None,
            toast_text: None,
        };
        self.init_overlay_selection(&mut sess, x, y);
        self.overlay_session = Some(sess);
        self.render_overlay();
    }

    fn init_overlay_selection(&mut self, sess: &mut OverlaySession, x: i32, y: i32) {
        self.config
            .ensure_monitors(std::slice::from_ref(&sess.monitor));
        let key = sess.monitor.profile_key();
        let Some(prof) = self.config.monitors.get(&key) else {
            return;
        };
        let idx = prof
            .active_layout_index
            .min(prof.layouts.len().saturating_sub(1));
        let layout = &prof.layouts[idx];
        sess.merged_zones.clear();
        sess.active_zones.clear();
        match &layout.mode {
            LayoutMode::DynamicGrid { cols, rows } => {
                self.shared
                    .hotkey_grid_mode
                    .store(sess.from_hotkey, Ordering::Release);
                let cell = grid_cell_at(sess.monitor.rc_work, *cols, *rows, x, y);
                if sess.from_hotkey {
                    sess.grid_selecting = false;
                    sess.grid_anchor = None;
                } else {
                    sess.grid_selecting = true;
                    sess.grid_anchor = Some(cell);
                }
                sess.grid_current = Some(cell);
                sess.target_rect =
                    Some(grid_span_rect(sess.monitor.rc_work, *cols, *rows, cell, cell));
            }
            LayoutMode::CustomZones { .. } => {
                self.shared.hotkey_grid_mode.store(false, Ordering::Release);
                sess.grid_selecting = false;
                sess.grid_anchor = None;
                sess.grid_current = None;
                self.update_overlay_cursor(sess, x, y);
            }
        }
    }

    fn update_overlay_cursor(&mut self, sess: &mut OverlaySession, x: i32, y: i32) {
        if !sess.monitor.rc_monitor.contains(x, y) {
            if let Some(new_mon) = find_monitor_at(&mut self.monitors, x, y) {
                if new_mon.profile_key() != sess.monitor.profile_key()
                    || new_mon.rc_work != sess.monitor.rc_work
                {
                    sess.monitor = new_mon;
                    self.init_overlay_selection(sess, x, y);
                    return;
                }
            }
        }

        self.config
            .ensure_monitors(std::slice::from_ref(&sess.monitor));
        let key = sess.monitor.profile_key();
        let Some(prof) = self.config.monitors.get(&key) else {
            return;
        };
        let idx = prof
            .active_layout_index
            .min(prof.layouts.len().saturating_sub(1));
        let layout = &prof.layouts[idx];
        let dpi_scale = (sess.monitor.dpi_x as f32 / 96.0).clamp(1.0, 4.0);

        match &layout.mode {
            LayoutMode::DynamicGrid { cols, rows } => {
                let cur = grid_cell_at(sess.monitor.rc_work, *cols, *rows, x, y);
                if sess.from_hotkey && !sess.grid_selecting {
                    sess.grid_anchor = None;
                    sess.grid_current = Some(cur);
                    sess.target_rect =
                        Some(grid_span_rect(sess.monitor.rc_work, *cols, *rows, cur, cur));
                } else {
                    let anchor = sess.grid_anchor.unwrap_or(cur);
                    sess.grid_anchor = Some(anchor);
                    sess.grid_current = Some(cur);
                    sess.target_rect = Some(grid_span_rect(
                        sess.monitor.rc_work,
                        *cols,
                        *rows,
                        anchor,
                        cur,
                    ));
                }
            }
            LayoutMode::CustomZones { zones } => {
                let border_thresh = (16.0 * dpi_scale).round() as i32;
                let hits =
                    hit_test_custom_zones(sess.monitor.rc_work, zones, x, y, border_thresh);
                if sess.shift_held {
                    for h in hits {
                        if !sess.merged_zones.contains(&h) {
                            sess.merged_zones.push(h);
                        }
                    }
                    if sess.merged_zones.is_empty() {
                        sess.active_zones.clear();
                        sess.target_rect = None;
                    } else {
                        sess.active_zones = sess.merged_zones.iter().copied().collect();
                        let rects: Vec<Rect> = sess
                            .merged_zones
                            .iter()
                            .filter_map(|&i| zones.get(i))
                            .map(|z| custom_zone_pixel_rect(sess.monitor.rc_work, z.bounds))
                            .collect();
                        sess.target_rect = union_rects(&rects);
                    }
                } else {
                    sess.merged_zones = hits.clone();
                    sess.active_zones = hits.iter().copied().collect();
                    let rects: Vec<Rect> = hits
                        .iter()
                        .filter_map(|&i| zones.get(i))
                        .map(|z| custom_zone_pixel_rect(sess.monitor.rc_work, z.bounds))
                        .collect();
                    sess.target_rect = union_rects(&rects);
                }
            }
        }
    }

    fn render_overlay(&mut self) {
        let Some(sess) = &self.overlay_session else {
            return;
        };
        let key = sess.monitor.profile_key();
        let Some(prof) = self.config.monitors.get(&key) else {
            return;
        };
        if prof.layouts.is_empty() {
            return;
        }
        let layout = &prof.layouts[prof.active_layout_index.min(prof.layouts.len() - 1)];
        let dpi_scale = (sess.monitor.dpi_x as f32 / 96.0).clamp(1.0, 4.0);
        let render_state = OverlayRenderState {
            work: sess.monitor.rc_work,
            dpi_scale,
            layout,
            style: &self.config.appearance,
            grid_anchor: sess.grid_anchor,
            grid_current: sess.grid_current,
            active_zones: &sess.active_zones,
            target_rect: sess.target_rect,
            toast_text: sess.toast_text.as_deref(),
        };
        cancel_overlay_idle_evict(self.daemon_hwnd);
        self.overlay.render(&render_state);
    }

    fn cancel_overlay(&mut self) {
        hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
        unsafe {
            let _ = KillTimer(self.daemon_hwnd, TIMER_TOAST_HIDE);
        }
        let Some(sess) = self.overlay_session.take() else {
            self.end_drag();
            return;
        };
        if sess.from_hotkey {
            self.end_drag();
        } else {
            match sess.return_drag {
                DragSession::Standard { hwnd } => {
                    self.drag = DragSession::Standard { hwnd };
                    self.shared.set_mode(HookMode::StandardDragging);
                }
                DragSession::AltMove {
                    hwnd,
                    grab_offset_x,
                    grab_offset_y,
                    can_maximize,
                    ..
                } => {
                    self.drag = DragSession::AltMove {
                        hwnd,
                        grab_offset_x,
                        grab_offset_y,
                        can_maximize,
                        last_pos: None,
                        maximize_target: None,
                    };
                    self.shared.set_mode(HookMode::AltMoving);
                }
                _ => self.end_drag(),
            }
        }
    }

    fn commit_overlay_snap(&mut self) {
        let Some(sess) = self.overlay_session.take() else {
            self.end_drag();
            return;
        };
        hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
        unsafe {
            let _ = KillTimer(self.daemon_hwnd, TIMER_TOAST_HIDE);
        }

        if let Some(target) = sess.target_rect {
            if self.snapped_cache.len() > 64 {
                self.prune_snapped_cache();
            }
            let hwnd = isize_to_hwnd(sess.target_hwnd);
            let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
            let was_standard = matches!(sess.return_drag, DragSession::Standard { .. });
            if was_standard {
                cancel_modal_move(hwnd);
            }
            if snap_window_flush(hwnd, target, &mut self.snapped_cache, overlay_hwnd)
                && was_standard
            {
                self.pending_reverify_snap = Some((sess.target_hwnd, target));
                unsafe {
                    let _ = SetTimer(self.daemon_hwnd, TIMER_POST_SNAP_REVERIFY, 25, None);
                }
            }
        }
        self.end_drag();
    }

    fn cycle_layout(&mut self, delta: i16) {
        let Some(mut sess) = self.overlay_session.take() else {
            return;
        };
        self.config
            .ensure_monitors(std::slice::from_ref(&sess.monitor));
        let key = sess.monitor.profile_key();
        let layout_name = if let Some(prof) = self.config.monitors.get_mut(&key) {
            let len = prof.layouts.len();
            if len > 0 {
                if delta > 0 {
                    prof.active_layout_index = (prof.active_layout_index + len - 1) % len;
                } else {
                    prof.active_layout_index = (prof.active_layout_index + 1) % len;
                }
                prof.layouts[prof.active_layout_index].name.clone()
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let _ = self.config.save();
        self.last_config_mtime = config_modified_time();

        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.init_overlay_selection(&mut sess, pt.x, pt.y);
        sess.toast_text = Some(layout_name);
        self.overlay_session = Some(sess);
        self.render_overlay();

        unsafe {
            let _ = SetTimer(self.daemon_hwnd, TIMER_TOAST_HIDE, 1500, None);
        }
    }

    fn open_settings(&mut self) {
        if let Some(child) = self.settings_child.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                self.settings_child = None;
            }
        }
        unsafe {
            let title: Vec<u16> = "ZoneSnap \u{2014} Settings & Zone Editor"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            if let Ok(existing) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
                if !existing.0.is_null() {
                    let _ = ShowWindow(existing, SW_RESTORE);
                    let _ = SetForegroundWindow(existing);
                    return;
                }
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(child) = std::process::Command::new(exe).arg("--settings").spawn() {
                self.settings_child = Some(child);
            }
        }
    }

    fn close_settings_if_open(&mut self) {
        gui::close_settings_window();
        if let Some(mut child) = self.settings_child.take() {
            for _ in 0..20 {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn handle_hotkey(&mut self, id: i32) {
        match id {
            HOTKEY_ACTIVATE_OVERLAY => {
                if self.overlay_session.is_some() {
                    self.cancel_overlay();
                    return;
                }
                let fg = unsafe { GetForegroundWindow() };
                if fg.0.is_null() {
                    return;
                }
                let root = unsafe { GetAncestor(fg, GA_ROOT) };
                let target = if root.0.is_null() { fg } else { root };
                let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
                if !is_manageable_window(target, overlay_hwnd) || !can_resize_target_uipi(target) {
                    return;
                }
                let excluded = self
                    .shared
                    .excluded_apps
                    .read()
                    .map(|g| is_excluded_for_titlebar_snap(target, &g))
                    .unwrap_or(false);
                if excluded {
                    return;
                }
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                let lock_vk = self.shared.lock_mod_vk.load(Ordering::Acquire);
                self.shared.sync_modifier_states(
                    is_modifier_vk_down(lock_vk),
                    is_modifier_vk_down(VK_SHIFT.0 as i32),
                );
                self.shared.set_mode(HookMode::OverlayFromHotkey);
                self.show_overlay(hwnd_to_isize(target), pt.x, pt.y, true);
            }
            HOTKEY_OPEN_SETTINGS => {
                self.open_settings();
            }
            _ => {}
        }
    }

    fn process_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ev);
        }
        if let Some((x, y)) = self.shared.take_latest_move() {
            self.handle_move(x, y);
        }
    }

    fn handle_event(&mut self, ev: HookEvent) {
        match ev {
            HookEvent::LeftDownCandidate { x, y } => {
                let Some(hwnd) = get_root_window_at(x, y) else {
                    self.end_drag();
                    return;
                };
                let excluded = self
                    .shared
                    .excluded_apps
                    .read()
                    .map(|g| is_excluded_for_titlebar_snap(hwnd, &g))
                    .unwrap_or(false);
                if excluded {
                    self.end_drag();
                    return;
                }
                let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
                if !is_manageable_window(hwnd, overlay_hwnd) {
                    self.end_drag();
                    return;
                }
                let Some(start_rect) = get_window_rect(hwnd) else {
                    self.end_drag();
                    return;
                };
                let titlebar_hit = is_titlebar_hit(hwnd, x, y);
                self.drag = DragSession::MaybeStandard {
                    hwnd: hwnd_to_isize(hwnd),
                    start_x: x,
                    start_y: y,
                    start_rect,
                    titlebar_hit,
                };
            }
            HookEvent::StartAltMove { x, y } => {
                self.edge_resize.hide_handle(&self.shared);
                let Some(hwnd) = get_root_window_at(x, y) else {
                    self.end_drag();
                    return;
                };
                let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
                if !is_manageable_window(hwnd, overlay_hwnd) {
                    self.end_drag();
                    return;
                }
                if !is_mouse_vk(self.shared.move_mod_vk.load(Ordering::Acquire)) {
                    send_menu_mask_key();
                }
                let was_max = restore_if_maximized(hwnd);
                let Some(mut rect) = get_window_rect(hwnd) else {
                    self.end_drag();
                    return;
                };
                if was_max {
                    let mon_top = find_monitor_at(&mut self.monitors, x, y)
                        .map(|m| m.rc_work.top)
                        .unwrap_or(0);
                    move_window_nosize(hwnd, x - rect.width() / 2, (y - 16).max(mon_top));
                    if let Some(updated) = get_window_rect(hwnd) {
                        rect = updated;
                    }
                } else if self.config.behavior.restore_on_unsnap {
                    if let Some(restored) =
                        restore_unsnapped_window(hwnd, x, y, &mut self.snapped_cache, true)
                    {
                        rect = restored;
                    }
                }
                self.drag = DragSession::AltMove {
                    hwnd: hwnd_to_isize(hwnd),
                    grab_offset_x: x - rect.left,
                    grab_offset_y: y - rect.top,
                    can_maximize: is_maximizable_window(hwnd),
                    last_pos: None,
                    maximize_target: None,
                };
                let move_vk = self.shared.move_mod_vk.load(Ordering::Acquire);
                let lock_vk = self.shared.lock_mod_vk.load(Ordering::Acquire);
                let lock_down = is_modifier_vk_down(lock_vk);
                let shift_down = is_modifier_vk_down(VK_SHIFT.0 as i32);
                self.shared.sync_modifier_states(lock_down, shift_down);
                self.update_cursor_lock(lock_down && lock_vk != move_vk, x, y);
            }
            HookEvent::StartAltResize { x, y, corner_mode } => {
                self.edge_resize.hide_handle(&self.shared);
                let Some(hwnd) = get_root_window_at(x, y) else {
                    self.end_drag();
                    return;
                };
                let overlay_hwnd = self.shared.overlay_hwnd.load(Ordering::Acquire);
                if !is_manageable_window(hwnd, overlay_hwnd) || !is_resizable_window(hwnd) {
                    self.end_drag();
                    return;
                }
                if !is_mouse_vk(self.shared.move_mod_vk.load(Ordering::Acquire)) {
                    send_menu_mask_key();
                }
                restore_if_maximized(hwnd);
                let Some(orig_rect) = get_window_rect(hwnd) else {
                    self.end_drag();
                    return;
                };
                self.snapped_cache.remove(&hwnd_to_isize(hwnd));
                let (min_w, min_h) = query_min_track_size(hwnd);
                let use_corner_2x2 = Self::should_use_corner_resize(
                    self.config.hotkeys.resize_corner_default,
                    corner_mode,
                );
                let edges = if use_corner_2x2 {
                    detect_nearest_corner(orig_rect, x, y)
                } else {
                    detect_resize_edges(orig_rect, x, y)
                };
                self.drag = DragSession::AltResize {
                    hwnd: hwnd_to_isize(hwnd),
                    start_x: x,
                    start_y: y,
                    orig_rect,
                    edges,
                    min_w,
                    min_h,
                    last_applied_rect: orig_rect,
                    pending_rect: None,
                    last_resize_at: Instant::now() - RESIZE_MIN_INTERVAL,
                    flush_timer_armed: false,
                    from_edge_handle: false,
                };
            }
            HookEvent::TriggerOverlayFromDrag { x, y } => {
                if let DragSession::AltMove {
                    maximize_target, ..
                } = &mut self.drag
                {
                    *maximize_target = None;
                }
                let target_hwnd = match &self.drag {
                    DragSession::Standard { hwnd, .. } | DragSession::AltMove { hwnd, .. } => *hwnd,
                    _ => {
                        self.end_drag();
                        return;
                    }
                };
                self.show_overlay(target_hwnd, x, y, false);
            }
            HookEvent::CancelOverlay => {
                self.cancel_overlay();
            }
            HookEvent::OverlayHotkeyGridDown { x, y } => {
                if let Some(mut sess) = self.overlay_session.take() {
                    let key = sess.monitor.profile_key();
                    if let Some(prof) = self.config.monitors.get(&key) {
                        let idx = prof
                            .active_layout_index
                            .min(prof.layouts.len().saturating_sub(1));
                        if let Some(Layout {
                            mode: LayoutMode::DynamicGrid { cols, rows },
                            ..
                        }) = prof.layouts.get(idx)
                        {
                            let cell = grid_cell_at(sess.monitor.rc_work, *cols, *rows, x, y);
                            sess.grid_selecting = true;
                            sess.grid_anchor = Some(cell);
                            sess.grid_current = Some(cell);
                            sess.target_rect = Some(grid_span_rect(
                                sess.monitor.rc_work,
                                *cols,
                                *rows,
                                cell,
                                cell,
                            ));
                        }
                    }
                    self.overlay_session = Some(sess);
                    self.render_overlay();
                }
            }
            HookEvent::OverlayHotkeyConfirm { .. } => {
                self.commit_overlay_snap();
            }
            HookEvent::OverlaySelectZone(zone_idx) => {
                if let Some(mut sess) = self.overlay_session.take() {
                    let key = sess.monitor.profile_key();
                    let mut snapped_rect = None;
                    if let Some(prof) = self.config.monitors.get(&key) {
                        let idx = prof
                            .active_layout_index
                            .min(prof.layouts.len().saturating_sub(1));
                        if let Some(Layout {
                            mode: LayoutMode::CustomZones { zones },
                            ..
                        }) = prof.layouts.get(idx)
                        {
                            if let Some(z) = zones.get(zone_idx) {
                                snapped_rect =
                                    Some(custom_zone_pixel_rect(sess.monitor.rc_work, z.bounds));
                            }
                        }
                    }
                    if let Some(rect) = snapped_rect {
                        sess.target_rect = Some(rect);
                        self.overlay_session = Some(sess);
                        self.commit_overlay_snap();
                    } else {
                        self.overlay_session = Some(sess);
                    }
                }
            }
            HookEvent::WheelCycle { delta } => {
                self.cycle_layout(delta);
            }
            HookEvent::ShiftChanged(down) => {
                if let Some(mut sess) = self.overlay_session.take() {
                    sess.shift_held = down;
                    if !down {
                        sess.merged_zones.clear();
                    }
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                    }
                    self.update_overlay_cursor(&mut sess, pt.x, pt.y);
                    self.overlay_session = Some(sess);
                    self.render_overlay();
                }
            }
            HookEvent::CtrlChanged(down) => {
                if matches!(
                    self.drag,
                    DragSession::Standard { .. } | DragSession::AltMove { .. }
                ) || self.overlay_session.is_some()
                {
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                    }
                    self.update_cursor_lock(down, pt.x, pt.y);
                }
            }
            HookEvent::LeftUp { .. } => {
                if matches!(
                    self.drag,
                    DragSession::AltResize {
                        from_edge_handle: true,
                        ..
                    }
                ) {
                    self.finish_edge_handle_resize();
                    return;
                }
                if let Some(sess) = &self.overlay_session {
                    if !sess.from_hotkey || sess.grid_selecting {
                        self.commit_overlay_snap();
                        return;
                    }
                }
                if let DragSession::AltMove {
                    hwnd,
                    maximize_target: Some(ref mon),
                    ..
                } = self.drag
                {
                    let mon_clone = mon.clone();
                    hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
                    self.snapped_cache.remove(&hwnd);
                    maximize_window_on_monitor(isize_to_hwnd(hwnd), &mon_clone);
                    self.end_drag();
                    return;
                }
                if matches!(
                    self.drag,
                    DragSession::MaybeStandard { .. }
                        | DragSession::Standard { .. }
                        | DragSession::AltMove { .. }
                ) {
                    self.end_drag();
                }
            }
            HookEvent::RightUp { .. } => {
                if let DragSession::AltResize {
                    hwnd,
                    pending_rect: Some(final_rect),
                    last_applied_rect,
                    ..
                } = self.drag
                {
                    unsafe {
                        let _ = KillTimer(self.daemon_hwnd, TIMER_RESIZE_FLUSH);
                    }
                    if final_rect != last_applied_rect {
                        resize_window(isize_to_hwnd(hwnd), final_rect);
                    }
                }
                if matches!(self.drag, DragSession::AltResize { .. }) {
                    self.end_drag();
                }
            }
            HookEvent::ReplayMouseClick { vk } => {
                replay_mouse_button_click(vk);
            }
        }
    }

    fn handle_move(&mut self, x: i32, y: i32) {
        if let Some(mut sess) = self.overlay_session.take() {
            if let DragSession::AltMove {
                hwnd,
                grab_offset_x,
                grab_offset_y,
                ..
            } = sess.return_drag
            {
                move_window_nosize(isize_to_hwnd(hwnd), x - grab_offset_x, y - grab_offset_y);
            }
            self.update_overlay_cursor(&mut sess, x, y);
            self.overlay_session = Some(sess);
            self.render_overlay();
            return;
        }

        match self.drag {
            DragSession::MaybeStandard {
                hwnd,
                start_x,
                start_y,
                start_rect,
                titlebar_hit,
            } => {
                let dist = (x - start_x).abs() + (y - start_y).abs();
                if dist >= 4 {
                    let target = isize_to_hwnd(hwnd);
                    let moved = get_window_rect(target)
                        .map(|r| r.left != start_rect.left || r.top != start_rect.top)
                        .unwrap_or(false);
                    if titlebar_hit || moved {
                        self.edge_resize.hide_handle(&self.shared);
                        if self.config.behavior.restore_on_unsnap {
                            restore_unsnapped_window_for_standard_drag(
                                target,
                                x,
                                &mut self.snapped_cache,
                            );
                        }
                        self.drag = DragSession::Standard { hwnd };
                        self.shared.set_mode(HookMode::StandardDragging);
                        let lock_vk = self.shared.lock_mod_vk.load(Ordering::Acquire);
                        let lock_down = is_modifier_vk_down(lock_vk);
                        let shift_down = is_modifier_vk_down(VK_SHIFT.0 as i32);
                        self.shared.sync_modifier_states(lock_down, shift_down);
                        self.update_cursor_lock(lock_down, x, y);
                    } else if dist > 24 {
                        self.end_drag();
                    }
                }
            }
            DragSession::AltMove {
                hwnd,
                grab_offset_x,
                grab_offset_y,
                can_maximize,
                ref mut last_pos,
                ref mut maximize_target,
            } => {
                let target = isize_to_hwnd(hwnd);
                let nx = x - grab_offset_x;
                let ny = y - grab_offset_y;
                if *last_pos != Some((nx, ny)) {
                    *last_pos = Some((nx, ny));
                    move_window_nosize(target, nx, ny);
                }
                if self.config.behavior.drag_top_maximize && can_maximize {
                    if let Some(mon) = find_monitor_at(&mut self.monitors, x, y) {
                        if y <= mon.rc_work.top + 10 {
                            *maximize_target = Some(mon.clone());
                            cancel_overlay_idle_evict(self.daemon_hwnd);
                            let dpi_scale = (mon.dpi_x as f32 / 96.0).clamp(1.0, 4.0);
                            self.overlay.render_maximize_preview(
                                mon.rc_work,
                                &self.config.appearance,
                                dpi_scale,
                            );
                        } else if maximize_target.is_some()
                            && (y > mon.rc_work.top + 24
                                || maximize_target
                                    .as_ref()
                                    .map(|m| m.profile_key() != mon.profile_key())
                                    .unwrap_or(false))
                        {
                            *maximize_target = None;
                            hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
                        }
                    }
                } else if maximize_target.is_some() {
                    *maximize_target = None;
                    hide_overlay_and_schedule(&mut self.overlay, self.daemon_hwnd);
                }
            }
            DragSession::AltResize {
                hwnd,
                start_x,
                start_y,
                orig_rect,
                edges,
                min_w,
                min_h,
                ref mut last_applied_rect,
                ref mut pending_rect,
                ref mut last_resize_at,
                ref mut flush_timer_armed,
                ..
            } => {
                let new_rect =
                    compute_resized_rect(orig_rect, edges, x - start_x, y - start_y, min_w, min_h);
                if new_rect != *last_applied_rect {
                    if last_resize_at.elapsed() >= RESIZE_MIN_INTERVAL {
                        if *flush_timer_armed {
                            unsafe {
                                let _ = KillTimer(self.daemon_hwnd, TIMER_RESIZE_FLUSH);
                            }
                            *flush_timer_armed = false;
                        }
                        resize_window(isize_to_hwnd(hwnd), new_rect);
                        *last_applied_rect = new_rect;
                        *last_resize_at = Instant::now();
                        *pending_rect = None;
                    } else {
                        *pending_rect = Some(new_rect);
                        if !*flush_timer_armed {
                            unsafe {
                                let _ = SetTimer(
                                    self.daemon_hwnd,
                                    TIMER_RESIZE_FLUSH,
                                    RESIZE_MIN_INTERVAL.as_millis() as u32,
                                    None,
                                );
                            }
                            *flush_timer_armed = true;
                        }
                    }
                }
            }
            DragSession::None => {
                if self.shared.mode() == HookMode::Idle {
                    self.edge_resize.on_hover_move(
                        x,
                        y,
                        &self.config.edge_resize,
                        self.daemon_hwnd,
                        &self.shared,
                    );
                }
            }
            DragSession::Standard { .. } => {}
        }
    }
}

impl Drop for DaemonState {
    fn drop(&mut self) {
        self.hotkeys.unregister_all(self.daemon_hwnd);
    }
}

thread_local! {
    static DAEMON_STATE: RefCell<Option<DaemonState>> = const { RefCell::new(None) };
}

unsafe extern "system" fn daemon_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (taskbar_msg, reload_msg, open_settings_msg) = DAEMON_STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.taskbar_created_msg, s.reload_msg, s.open_settings_msg))
            .unwrap_or((0, 0, 0))
    });
    if taskbar_msg != 0 && msg == taskbar_msg {
        DAEMON_STATE.with(|cell| {
            if let Some(state) = cell.borrow().as_ref() {
                if let Some(tray) = &state.tray {
                    tray.re_add();
                }
            }
        });
        return LRESULT(0);
    }
    if reload_msg != 0 && msg == reload_msg {
        DAEMON_STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.reload_config();
            }
        });
        return LRESULT(0);
    }
    if open_settings_msg != 0 && msg == open_settings_msg {
        DAEMON_STATE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(state) = guard.as_mut() {
                    state.open_settings();
                }
            }
        });
        return LRESULT(0);
    }

    match msg {
        WM_ZONESNAP_EVENT => {
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.process_events();
                    }
                }
            });
            LRESULT(0)
        }
        WM_ZONESNAP_FG_CHANGED => {
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        if state.shared.mode() == HookMode::Idle {
                            state.refresh_edge_resize_target();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_ZONESNAP_HANDLE_DOWN => {
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.start_edge_handle_resize();
                    }
                }
            });
            LRESULT(0)
        }
        WM_ZONESNAP_HANDLE_UP => {
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.finish_edge_handle_resize();
                    }
                }
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.handle_display_change();
                    }
                }
            });
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.handle_hotkey(id);
                    }
                }
            });
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lparam.0 as u32) & 0xFFFF;
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let menu_data = DAEMON_STATE.with(|cell| {
                    cell.try_borrow_mut()
                        .ok()
                        .and_then(|mut g| g.as_mut().map(|s| (s.prepare_tray_menu(), s.paused)))
                });
                if let Some((menus, paused)) = menu_data {
                    TrayIcon::show_context_menu(hwnd, &menus, paused);
                }
            } else if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                DAEMON_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(state) = guard.as_mut() {
                            state.open_settings();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = (wparam.0 & 0xFFFF) as usize;
            if cmd >= IDM_LAYOUT_BASE {
                DAEMON_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(state) = guard.as_mut() {
                            state.select_tray_layout(cmd);
                        }
                    }
                });
                return LRESULT(0);
            }
            match cmd {
                IDM_SETTINGS => {
                    DAEMON_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(state) = guard.as_mut() {
                                state.open_settings();
                            }
                        }
                    });
                }
                IDM_RELOAD => {
                    DAEMON_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(state) = guard.as_mut() {
                                state.reload_config();
                            }
                        }
                    });
                }
                IDM_PAUSE => {
                    DAEMON_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(state) = guard.as_mut() {
                                state.toggle_pause();
                            }
                        }
                    });
                }
                IDM_EXIT => {
                    DAEMON_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(state) = guard.as_mut() {
                                state.close_settings_if_open();
                            }
                        }
                    });
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let timer_id = wparam.0;
            if timer_id != TIMER_CONFIG_WATCH {
                let _ = KillTimer(hwnd, timer_id);
            }
            DAEMON_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        if timer_id == TIMER_TOAST_HIDE {
                            state.clear_toast();
                        } else if timer_id == TIMER_POST_SNAP_REVERIFY {
                            state.reverify_pending_snap();
                        } else if timer_id == TIMER_RESIZE_FLUSH {
                            state.flush_pending_resize();
                        } else if timer_id == TIMER_OVERLAY_IDLE_EVICT {
                            if state.overlay_session.is_none() && !state.overlay.is_visible() {
                                state.overlay.release_idle_buffers();
                            }
                        } else if timer_id == TIMER_CONFIG_WATCH {
                            state.check_and_reload_if_changed();
                            state.watch_ticks = state.watch_ticks.wrapping_add(1);
                            if state.watch_ticks % 60 == 0 {
                                state.prune_snapped_cache();
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            unclip_cursor();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn create_daemon_window() -> Option<HWND> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = w!("ZoneSnap_Daemon_MsgWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(daemon_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            HWND::default(),
            None,
            hinstance,
            None,
        )
        .ok()
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    #[cfg(not(feature = "enterprise"))]
    if args.get(1).map(String::as_str) == Some(startup::ARG_ADMIN_ENABLE) {
        let code = match std::env::current_exe() {
            Ok(exe) => {
                let user_id = match args.get(2) {
                    Some(u) if startup::is_valid_windows_user_id(u) => u.clone(),
                    Some(_) => std::process::exit(1),
                    None => startup::current_user_id(),
                };
                match startup::install_admin_task_direct(&exe, &user_id) {
                    Ok(()) => 0,
                    Err(_) => 1,
                }
            }
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    #[cfg(not(feature = "enterprise"))]
    if args.get(1).map(String::as_str) == Some(startup::ARG_ADMIN_DISABLE) {
        let code = match startup::remove_admin_task_direct() {
            Ok(()) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }

    let reload_msg = reload_window_message();
    let open_settings_msg = open_settings_window_message();
    if args.iter().any(|a| a == "--settings") {
        gui::run_settings_window(reload_msg);
        return;
    }

    let monitors = enumerate_monitors();

    let mutex_handle = unsafe { CreateMutexW(None, false, w!("Local\\ZoneSnap_Daemon_Mutex")) };
    let Ok(handle) = mutex_handle else {
        return;
    };
    let _mutex_guard = MutexGuard(handle);
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let mut daemon_hwnd = FindWindowW(w!("ZoneSnap_Daemon_MsgWindow"), PCWSTR::null())
                .unwrap_or_default();
            if daemon_hwnd.0.is_null() {
                daemon_hwnd = FindWindowExW(
                    HWND_MESSAGE,
                    HWND::default(),
                    w!("ZoneSnap_Daemon_MsgWindow"),
                    PCWSTR::null(),
                )
                .unwrap_or_default();
            }
            if !daemon_hwnd.0.is_null() {
                let _ = PostMessageW(daemon_hwnd, open_settings_msg, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }

    let Some(daemon_hwnd) = create_daemon_window() else {
        return;
    };
    let Some(overlay) = OverlayWindow::new() else {
        return;
    };

    let load_res = Config::load_with_status(&monitors);
    let cfg = load_res.config;
    let last_mtime = config_modified_time();
    let mut hotkeys = HotkeyManager::new();
    let hk_res = hotkeys.register_all(
        daemon_hwnd,
        &cfg.hotkeys.activate_overlay,
        &cfg.hotkeys.open_settings,
    );

    let shared = Arc::new(HookSharedState::new(
        hwnd_to_isize(daemon_hwnd),
        cfg.excluded_map(),
    ));
    shared.move_mod_vk.store(
        modifier_to_vk(&cfg.hotkeys.move_resize_modifier),
        Ordering::Release,
    );
    shared.lock_mod_vk.store(
        modifier_to_vk(&cfg.hotkeys.monitor_lock_modifier),
        Ordering::Release,
    );
    shared.corner_mod_vk.store(
        optional_modifier_to_vk(&cfg.hotkeys.corner_resize_modifier),
        Ordering::Release,
    );
    shared
        .overlay_hwnd
        .store(overlay.hwnd_raw(), Ordering::Release);

    let (_hook_thread, rx) = HookThread::spawn(Arc::clone(&shared));
    let tray = TrayIcon::new(daemon_hwnd, WM_TRAYICON);
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

    DAEMON_STATE.with(|cell| {
        let mut st = DaemonState::new(
            daemon_hwnd,
            shared,
            rx,
            overlay,
            cfg,
            last_mtime,
            monitors,
            reload_msg,
            open_settings_msg,
            tray,
            taskbar_created_msg,
            hotkeys,
        );
        st.refresh_edge_resize_config();
        st.notify_hotkey_failures(hk_res);
        if let Some(err) = &load_res.parse_error {
            if let Some(tray) = &st.tray {
                tray.show_balloon(
                    "ZoneSnap — Config Error",
                    &format!("Could not parse zones.json ({err}). Running with defaults."),
                    true,
                );
            }
        }
        if load_res.created_new {
            st.open_settings();
        }
        *cell.borrow_mut() = Some(st);
    });

    unsafe {
        let _ = SetTimer(daemon_hwnd, TIMER_CONFIG_WATCH, 1000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DAEMON_STATE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(state) = guard.as_mut() {
                    state.close_settings_if_open();
                }
                *guard = None;
            }
        });
        let _ = DestroyWindow(daemon_hwnd);
    }
    unclip_cursor();
}

#[cfg(test)]
mod tests {
    use super::DaemonState;

    #[test]
    fn shift_merge_ignores_trigger_shift_but_allows_intentional_shift() {
        // Hotkey uses Shift (e.g. Shift+Alt+Z): don't start in merge mode
        assert!(!DaemonState::should_start_shift_merge(true, true, false, false, true));
        // AltMove hand-off when move modifier is Shift: don't start in merge mode
        assert!(!DaemonState::should_start_shift_merge(false, false, true, true, true));
        // Normal title-bar drag while holding Shift: start in merge mode
        assert!(DaemonState::should_start_shift_merge(false, false, false, false, true));
        // Non-Shift hotkey while holding Shift separately: start in merge mode
        assert!(DaemonState::should_start_shift_merge(true, false, false, false, true));
        // Shift not pressed at all: never start in merge mode
        assert!(!DaemonState::should_start_shift_merge(false, false, false, false, false));
    }

    #[test]
    fn resize_mode_xor_flips_between_2x2_and_3x3() {
        // Default 2x2: normal Right-Drag -> 2x2, holding modifier -> 3x3
        assert!(DaemonState::should_use_corner_resize(true, false));
        assert!(!DaemonState::should_use_corner_resize(true, true));
        // Default 3x3: normal Right-Drag -> 3x3, holding modifier -> 2x2
        assert!(!DaemonState::should_use_corner_resize(false, false));
        assert!(DaemonState::should_use_corner_resize(false, true));
    }
}
