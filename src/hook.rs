use crate::config::ExclusionMode;
use crate::hotkeys::is_mouse_vk;
use crate::window_ops::{can_gesture_target, get_root_window_at, isize_to_hwnd};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicIsize, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock, RwLock};
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MBUTTON, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub const WM_ZONESNAP_EVENT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 10;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookMode {
    Idle = 0,
    MaybeStandardDrag = 1,
    StandardDragging = 2,
    AltMoving = 3,
    AltResizing = 4,
    OverlayFromDrag = 5,
    OverlayFromHotkey = 6,
    EdgeResizing = 7,
}

impl HookMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::MaybeStandardDrag,
            2 => Self::StandardDragging,
            3 => Self::AltMoving,
            4 => Self::AltResizing,
            5 => Self::OverlayFromDrag,
            6 => Self::OverlayFromHotkey,
            7 => Self::EdgeResizing,
            _ => Self::Idle,
        }
    }

    pub fn is_overlay_active(self) -> bool {
        matches!(self, Self::OverlayFromDrag | Self::OverlayFromHotkey)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    LeftDownCandidate { x: i32, y: i32 },
    StartAltMove { x: i32, y: i32 },
    StartAltResize { x: i32, y: i32, corner_mode: bool },
    TriggerOverlayFromDrag { x: i32, y: i32 },
    CancelOverlay,
    OverlayHotkeyGridDown { x: i32, y: i32 },
    OverlayHotkeyConfirm { x: i32, y: i32 },
    OverlaySelectZone(usize),
    WheelCycle { delta: i16 },
    LeftUp { x: i32, y: i32 },
    RightUp { x: i32, y: i32 },
    ReplayMouseClick { vk: i32 },
    CtrlChanged(bool),
    ShiftChanged(bool),
}

pub struct HookSharedState {
    mode: AtomicU8,
    pub paused: AtomicBool,
    pub hotkey_grid_mode: AtomicBool,
    pub move_mod_vk: AtomicI32,
    pub lock_mod_vk: AtomicI32,
    pub corner_mod_vk: AtomicI32,
    daemon_hwnd: AtomicIsize,
    pub overlay_hwnd: AtomicIsize,
    pending_suppress_lbutton_up: AtomicBool,
    pending_suppress_rbutton_up: AtomicBool,
    mouse_mod_down: AtomicBool,
    mouse_mod_used: AtomicBool,
    mouse_mod_pressed_vk: AtomicI32,
    latest_move_packed: AtomicI64,
    move_dirty: AtomicBool,
    last_ctrl_down: AtomicBool,
    last_shift_down: AtomicBool,
    pub edge_resize_enabled: AtomicBool,
    pub edge_target_valid: AtomicBool,
    edge_outer_lt: AtomicI64,
    edge_outer_rb: AtomicI64,
    edge_inner_lt: AtomicI64,
    edge_inner_rb: AtomicI64,
    pub edge_hover_active: AtomicBool,
    handle_rect_lt: AtomicI64,
    handle_rect_rb: AtomicI64,
    pub handle_visible: AtomicBool,
    pub excluded_apps: RwLock<HashMap<String, ExclusionMode>>,
}

impl HookSharedState {
    pub fn new(daemon_hwnd: isize, excluded: HashMap<String, ExclusionMode>) -> Self {
        Self {
            mode: AtomicU8::new(HookMode::Idle as u8),
            paused: AtomicBool::new(false),
            hotkey_grid_mode: AtomicBool::new(false),
            move_mod_vk: AtomicI32::new(VK_MENU.0 as i32),
            lock_mod_vk: AtomicI32::new(VK_CONTROL.0 as i32),
            corner_mod_vk: AtomicI32::new(VK_SHIFT.0 as i32),
            daemon_hwnd: AtomicIsize::new(daemon_hwnd),
            overlay_hwnd: AtomicIsize::new(0),
            pending_suppress_lbutton_up: AtomicBool::new(false),
            pending_suppress_rbutton_up: AtomicBool::new(false),
            mouse_mod_down: AtomicBool::new(false),
            mouse_mod_used: AtomicBool::new(false),
            mouse_mod_pressed_vk: AtomicI32::new(0),
            latest_move_packed: AtomicI64::new(0),
            move_dirty: AtomicBool::new(false),
            last_ctrl_down: AtomicBool::new(false),
            last_shift_down: AtomicBool::new(false),
            edge_resize_enabled: AtomicBool::new(false),
            edge_target_valid: AtomicBool::new(false),
            edge_outer_lt: AtomicI64::new(0),
            edge_outer_rb: AtomicI64::new(0),
            edge_inner_lt: AtomicI64::new(0),
            edge_inner_rb: AtomicI64::new(0),
            edge_hover_active: AtomicBool::new(false),
            handle_rect_lt: AtomicI64::new(0),
            handle_rect_rb: AtomicI64::new(0),
            handle_visible: AtomicBool::new(false),
            excluded_apps: RwLock::new(excluded),
        }
    }

    pub fn set_edge_target(&self, outer_lt: i64, outer_rb: i64, inner_lt: i64, inner_rb: i64) {
        self.edge_outer_lt.store(outer_lt, Ordering::Release);
        self.edge_outer_rb.store(outer_rb, Ordering::Release);
        self.edge_inner_lt.store(inner_lt, Ordering::Release);
        self.edge_inner_rb.store(inner_rb, Ordering::Release);
        self.edge_target_valid.store(true, Ordering::Release);
    }

    pub fn clear_edge_target(&self) {
        self.edge_target_valid.store(false, Ordering::Release);
        self.edge_hover_active.store(false, Ordering::Release);
        self.handle_visible.store(false, Ordering::Release);
    }

    pub fn set_handle_bounds(&self, visible: bool, lt: i64, rb: i64) {
        self.handle_rect_lt.store(lt, Ordering::Release);
        self.handle_rect_rb.store(rb, Ordering::Release);
        self.handle_visible.store(visible, Ordering::Release);
    }

    #[inline]
    fn point_in_handle(&self, x: i32, y: i32) -> bool {
        if !self.handle_visible.load(Ordering::Acquire) {
            return false;
        }
        let (l, t) = unpack_point(self.handle_rect_lt.load(Ordering::Acquire));
        let (r, b) = unpack_point(self.handle_rect_rb.load(Ordering::Acquire));
        x >= l && x < r && y >= t && y < b
    }

    #[inline]
    fn point_in_edge_ring(&self, x: i32, y: i32) -> bool {
        let (ol, ot) = unpack_point(self.edge_outer_lt.load(Ordering::Acquire));
        let (or, ob) = unpack_point(self.edge_outer_rb.load(Ordering::Acquire));
        if x < ol || x > or || y < ot || y > ob {
            return false;
        }
        let (il, it) = unpack_point(self.edge_inner_lt.load(Ordering::Acquire));
        let (ir, ib) = unpack_point(self.edge_inner_rb.load(Ordering::Acquire));
        !(x > il && x < ir && y > it && y < ib)
    }

    pub fn mode(&self) -> HookMode {
        HookMode::from_u8(self.mode.load(Ordering::Acquire))
    }

    pub fn set_mode(&self, mode: HookMode) {
        self.mode.store(mode as u8, Ordering::Release);
        if mode == HookMode::Idle {
            self.hotkey_grid_mode.store(false, Ordering::Release);
            self.move_dirty.store(false, Ordering::Release);
            self.last_ctrl_down.store(false, Ordering::Release);
            self.last_shift_down.store(false, Ordering::Release);
        }
    }

    pub fn sync_modifier_states(&self, ctrl_down: bool, shift_down: bool) {
        self.last_ctrl_down.store(ctrl_down, Ordering::Release);
        self.last_shift_down.store(shift_down, Ordering::Release);
    }

    pub fn take_latest_move(&self) -> Option<(i32, i32)> {
        if self.move_dirty.swap(false, Ordering::AcqRel) {
            let packed = self.latest_move_packed.load(Ordering::Acquire);
            Some(unpack_point(packed))
        } else {
            None
        }
    }

    pub fn set_excluded_apps(&self, apps: HashMap<String, ExclusionMode>) {
        if let Ok(mut guard) = self.excluded_apps.write() {
            *guard = apps;
        }
    }
}

#[inline]
pub fn pack_point(x: i32, y: i32) -> i64 {
    ((x as i64) << 32) | ((y as u32) as i64)
}

#[inline]
fn unpack_point(packed: i64) -> (i32, i32) {
    ((packed >> 32) as i32, (packed & 0xFFFF_FFFF) as i32)
}

pub fn is_modifier_vk_down(vk: i32) -> bool {
    unsafe {
        if vk == VK_LWIN.0 as i32 || vk == VK_RWIN.0 as i32 {
            ((GetAsyncKeyState(VK_LWIN.0 as i32) as u16) & 0x8000 != 0)
                || ((GetAsyncKeyState(VK_RWIN.0 as i32) as u16) & 0x8000 != 0)
        } else {
            ((GetAsyncKeyState(vk) as u16) & 0x8000) != 0
        }
    }
}

fn is_vk_down(vk: i32) -> bool {
    is_modifier_vk_down(vk)
}

fn other_sibling_vk(released_vk: u32, mod_vk: i32) -> Option<i32> {
    if mod_vk == VK_SHIFT.0 as i32 {
        if released_vk == VK_LSHIFT.0 as u32 {
            Some(VK_RSHIFT.0 as i32)
        } else if released_vk == VK_RSHIFT.0 as u32 {
            Some(VK_LSHIFT.0 as i32)
        } else {
            None
        }
    } else if mod_vk == VK_CONTROL.0 as i32 {
        if released_vk == VK_LCONTROL.0 as u32 {
            Some(VK_RCONTROL.0 as i32)
        } else if released_vk == VK_RCONTROL.0 as u32 {
            Some(VK_LCONTROL.0 as i32)
        } else {
            None
        }
    } else if mod_vk == VK_MENU.0 as i32 {
        if released_vk == VK_LMENU.0 as u32 {
            Some(VK_RMENU.0 as i32)
        } else if released_vk == VK_RMENU.0 as u32 {
            Some(VK_LMENU.0 as i32)
        } else {
            None
        }
    } else if mod_vk == VK_LWIN.0 as i32 || mod_vk == VK_RWIN.0 as i32 {
        if released_vk == VK_LWIN.0 as u32 {
            Some(VK_RWIN.0 as i32)
        } else if released_vk == VK_RWIN.0 as u32 {
            Some(VK_LWIN.0 as i32)
        } else {
            None
        }
    } else {
        None
    }
}

fn mouse_msg_to_vk_and_down(msg: u32, mouse_data: u32) -> Option<(i32, bool)> {
    match msg {
        WM_MBUTTONDOWN => Some((VK_MBUTTON.0 as i32, true)),
        WM_MBUTTONUP => Some((VK_MBUTTON.0 as i32, false)),
        WM_XBUTTONDOWN => match (mouse_data >> 16) as u16 {
            1 => Some((VK_XBUTTON1.0 as i32, true)),
            2 => Some((VK_XBUTTON2.0 as i32, true)),
            _ => None,
        },
        WM_XBUTTONUP => match (mouse_data >> 16) as u16 {
            1 => Some((VK_XBUTTON1.0 as i32, false)),
            2 => Some((VK_XBUTTON2.0 as i32, false)),
            _ => None,
        },
        _ => None,
    }
}

fn is_move_mod_active(state: &HookSharedState, move_vk: i32) -> bool {
    if is_mouse_vk(move_vk) {
        state.mouse_mod_down.load(Ordering::Acquire)
            && state.mouse_mod_pressed_vk.load(Ordering::Acquire) == move_vk
    } else {
        is_vk_down(move_vk)
    }
}

fn is_point_gesture_allowed(state: &HookSharedState, x: i32, y: i32) -> bool {
    let Some(hwnd) = get_root_window_at(x, y) else {
        return false;
    };
    if let Ok(guard) = state.excluded_apps.read() {
        can_gesture_target(hwnd, &guard)
    } else {
        false
    }
}

struct HookContext {
    state: Arc<HookSharedState>,
    tx: Sender<HookEvent>,
}

static HOOK_CTX: OnceLock<HookContext> = OnceLock::new();

fn notify_daemon(state: &HookSharedState) {
    let raw = state.daemon_hwnd.load(Ordering::Acquire);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                isize_to_hwnd(raw),
                WM_ZONESNAP_EVENT,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn send_event(ctx: &HookContext, ev: HookEvent) {
    let _ = ctx.tx.send(ev);
    notify_daemon(&ctx.state);
}

unsafe extern "system" fn mouse_hook_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode < 0 {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let Some(ctx) = HOOK_CTX.get() else {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    };

    if ctx.state.paused.load(Ordering::Relaxed) {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    const LLMHF_INJECTED: u32 = 0x0000_0001;
    if (info.flags & LLMHF_INJECTED) != 0 {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    let x = info.pt.x;
    let y = info.pt.y;
    let mode = ctx.state.mode();

    match msg {
        WM_MOUSEMOVE => {
            if mode != HookMode::Idle {
                ctx.state
                    .latest_move_packed
                    .store(pack_point(x, y), Ordering::Release);
                if !ctx.state.move_dirty.swap(true, Ordering::AcqRel) {
                    notify_daemon(&ctx.state);
                }
            } else if ctx.state.edge_resize_enabled.load(Ordering::Relaxed)
                && ctx.state.edge_target_valid.load(Ordering::Acquire)
            {
                let in_ring = ctx.state.point_in_edge_ring(x, y);
                let was_hover = ctx.state.edge_hover_active.load(Ordering::Acquire);
                if in_ring || was_hover {
                    ctx.state
                        .latest_move_packed
                        .store(pack_point(x, y), Ordering::Release);
                    if !ctx.state.move_dirty.swap(true, Ordering::AcqRel) {
                        notify_daemon(&ctx.state);
                    }
                }
            }
        }
        WM_LBUTTONDOWN => {
            if mode == HookMode::OverlayFromHotkey {
                ctx.state
                    .pending_suppress_lbutton_up
                    .store(true, Ordering::Release);
                if ctx.state.hotkey_grid_mode.load(Ordering::Acquire) {
                    send_event(ctx, HookEvent::OverlayHotkeyGridDown { x, y });
                } else {
                    send_event(ctx, HookEvent::OverlayHotkeyConfirm { x, y });
                }
                return LRESULT(1);
            }
            if mode == HookMode::Idle {
                let move_vk = ctx.state.move_mod_vk.load(Ordering::Acquire);
                if is_move_mod_active(&ctx.state, move_vk) {
                    if is_point_gesture_allowed(&ctx.state, x, y) {
                        if is_mouse_vk(move_vk) {
                            ctx.state.mouse_mod_used.store(true, Ordering::Release);
                        }
                        ctx.state
                            .pending_suppress_lbutton_up
                            .store(true, Ordering::Release);
                        ctx.state.set_mode(HookMode::AltMoving);
                        send_event(ctx, HookEvent::StartAltMove { x, y });
                        return LRESULT(1);
                    }
                } else if !ctx.state.point_in_handle(x, y) {
                    ctx.state.set_mode(HookMode::MaybeStandardDrag);
                    send_event(ctx, HookEvent::LeftDownCandidate { x, y });
                }
            }
        }
        WM_LBUTTONUP => {
            let suppress = ctx
                .state
                .pending_suppress_lbutton_up
                .swap(false, Ordering::AcqRel);
            if mode != HookMode::Idle {
                send_event(ctx, HookEvent::LeftUp { x, y });
            }
            if suppress {
                return LRESULT(1);
            }
        }
        WM_RBUTTONDOWN => {
            match mode {
                HookMode::StandardDragging | HookMode::AltMoving => {
                    ctx.state
                        .pending_suppress_rbutton_up
                        .store(true, Ordering::Release);
                    ctx.state.set_mode(HookMode::OverlayFromDrag);
                    send_event(ctx, HookEvent::TriggerOverlayFromDrag { x, y });
                    return LRESULT(1);
                }
                HookMode::OverlayFromDrag | HookMode::OverlayFromHotkey => {
                    ctx.state
                        .pending_suppress_rbutton_up
                        .store(true, Ordering::Release);
                    send_event(ctx, HookEvent::CancelOverlay);
                    return LRESULT(1);
                }
                HookMode::Idle => {
                    let move_vk = ctx.state.move_mod_vk.load(Ordering::Acquire);
                    if is_move_mod_active(&ctx.state, move_vk)
                        && is_point_gesture_allowed(&ctx.state, x, y)
                    {
                        if is_mouse_vk(move_vk) {
                            ctx.state.mouse_mod_used.store(true, Ordering::Release);
                        }
                        let corner_vk = ctx.state.corner_mod_vk.load(Ordering::Acquire);
                        let corner_mode = corner_vk != 0 && is_vk_down(corner_vk);
                        ctx.state
                            .pending_suppress_rbutton_up
                            .store(true, Ordering::Release);
                        ctx.state.set_mode(HookMode::AltResizing);
                        send_event(ctx, HookEvent::StartAltResize { x, y, corner_mode });
                        return LRESULT(1);
                    }
                }
                _ => {}
            }
        }
        WM_RBUTTONUP => {
            let suppress = ctx
                .state
                .pending_suppress_rbutton_up
                .swap(false, Ordering::AcqRel);
            if mode == HookMode::AltResizing {
                send_event(ctx, HookEvent::RightUp { x, y });
            }
            if suppress {
                return LRESULT(1);
            }
        }
        WM_MBUTTONDOWN | WM_MBUTTONUP | WM_XBUTTONDOWN | WM_XBUTTONUP => {
            if let Some((btn_vk, is_down)) = mouse_msg_to_vk_and_down(msg, info.mouseData) {
                if is_down {
                    if btn_vk == ctx.state.move_mod_vk.load(Ordering::Acquire)
                        && mode == HookMode::Idle
                        && ctx.state.mouse_mod_pressed_vk.load(Ordering::Acquire) == 0
                        && is_point_gesture_allowed(&ctx.state, x, y)
                    {
                        ctx.state
                            .mouse_mod_pressed_vk
                            .store(btn_vk, Ordering::Release);
                        ctx.state.mouse_mod_used.store(false, Ordering::Release);
                        ctx.state.mouse_mod_down.store(true, Ordering::Release);
                        return LRESULT(1);
                    }
                } else {
                    let pressed_vk = ctx.state.mouse_mod_pressed_vk.load(Ordering::Acquire);
                    if pressed_vk != 0 && btn_vk == pressed_vk {
                        ctx.state.mouse_mod_down.store(false, Ordering::Release);
                        ctx.state.mouse_mod_pressed_vk.store(0, Ordering::Release);
                        let used = ctx.state.mouse_mod_used.swap(false, Ordering::AcqRel);
                        if !used {
                            send_event(ctx, HookEvent::ReplayMouseClick { vk: btn_vk });
                        }
                        return LRESULT(1);
                    }
                }
            }
        }
        WM_MOUSEWHEEL => {
            if mode.is_overlay_active() {
                let delta = ((info.mouseData >> 16) as u16) as i16;
                if delta != 0 {
                    send_event(ctx, HookEvent::WheelCycle { delta });
                }
                return LRESULT(1);
            }
        }
        _ => {}
    }

    CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
}

fn vk_matches_modifier(vk: u32, mod_vk: i32) -> bool {
    if mod_vk == VK_CONTROL.0 as i32 {
        vk == VK_CONTROL.0 as u32 || vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32
    } else if mod_vk == VK_MENU.0 as i32 {
        vk == VK_MENU.0 as u32 || vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32
    } else if mod_vk == VK_SHIFT.0 as i32 {
        vk == VK_SHIFT.0 as u32 || vk == VK_LSHIFT.0 as u32 || vk == VK_RSHIFT.0 as u32
    } else if mod_vk == VK_LWIN.0 as i32 || mod_vk == VK_RWIN.0 as i32 {
        vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32
    } else {
        vk == mod_vk as u32
    }
}

pub fn hotkey_overlay_key_action(vk: u32) -> Option<HookEvent> {
    if vk == VK_RETURN.0 as u32 {
        return Some(HookEvent::OverlayHotkeyConfirm { x: 0, y: 0 });
    }
    if (0x31..=0x39).contains(&vk) {
        return Some(HookEvent::OverlaySelectZone((vk - 0x31) as usize));
    }
    if (0x61..=0x69).contains(&vk) {
        return Some(HookEvent::OverlaySelectZone((vk - 0x61) as usize));
    }
    None
}

unsafe extern "system" fn keyboard_hook_proc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode < 0 {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let Some(ctx) = HOOK_CTX.get() else {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    };

    if ctx.state.paused.load(Ordering::Relaxed) {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    const LLKHF_INJECTED: u32 = 0x0000_0010;
    if (info.flags.0 & LLKHF_INJECTED) != 0 {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = info.vkCode;
    let mode = ctx.state.mode();

    if mode.is_overlay_active() && is_down && vk == VK_ESCAPE.0 as u32 {
        send_event(ctx, HookEvent::CancelOverlay);
        return LRESULT(1);
    }
    if mode == HookMode::OverlayFromHotkey && is_down {
        if let Some(ev) = hotkey_overlay_key_action(vk) {
            send_event(ctx, ev);
            return LRESULT(1);
        }
    }

    if mode != HookMode::Idle && (is_down || is_up) {
        let lock_vk = ctx.state.lock_mod_vk.load(Ordering::Acquire);
        if vk_matches_modifier(vk, lock_vk) {
            let down_now = if is_down {
                true
            } else {
                other_sibling_vk(vk, lock_vk).is_some_and(is_modifier_vk_down)
            };
            let prev = ctx.state.last_ctrl_down.swap(down_now, Ordering::AcqRel);
            if prev != down_now {
                send_event(ctx, HookEvent::CtrlChanged(down_now));
            }
        }
        if vk_matches_modifier(vk, VK_SHIFT.0 as i32) {
            let down_now = if is_down {
                true
            } else {
                other_sibling_vk(vk, VK_SHIFT.0 as i32).is_some_and(is_modifier_vk_down)
            };
            let prev = ctx.state.last_shift_down.swap(down_now, Ordering::AcqRel);
            if prev != down_now {
                send_event(ctx, HookEvent::ShiftChanged(down_now));
            }
        }
    }

    CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
}

pub struct HookThread {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl HookThread {
    pub fn spawn(state: Arc<HookSharedState>) -> (Self, Receiver<HookEvent>) {
        let (tx, rx) = mpsc::channel();
        let _ = HOOK_CTX.set(HookContext {
            state: Arc::clone(&state),
            tx,
        });

        let (tid_tx, tid_rx) = mpsc::channel::<u32>();
        let handle = thread::Builder::new()
            .name("zonesnap-hook".to_string())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let tid = GetCurrentThreadId();
                let _ = tid_tx.send(tid);

                let mouse_hook = SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(mouse_hook_proc),
                    HMODULE::default(),
                    0,
                )
                .ok();
                let kbd_hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard_hook_proc),
                    HMODULE::default(),
                    0,
                )
                .ok();

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                if let Some(h) = mouse_hook {
                    let _ = UnhookWindowsHookEx(h);
                }
                if let Some(h) = kbd_hook {
                    let _ = UnhookWindowsHookEx(h);
                }
            })
            .expect("failed to spawn hook thread");

        let thread_id = tid_rx.recv().unwrap_or(0);
        (
            Self {
                thread_id,
                handle: Some(handle),
            },
            rx,
        )
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_msg_maps_middle_and_xbuttons_correctly() {
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_MBUTTONDOWN, 0),
            Some((VK_MBUTTON.0 as i32, true))
        );
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_MBUTTONUP, 0),
            Some((VK_MBUTTON.0 as i32, false))
        );
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_XBUTTONDOWN, 1 << 16),
            Some((VK_XBUTTON1.0 as i32, true))
        );
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_XBUTTONUP, 1 << 16),
            Some((VK_XBUTTON1.0 as i32, false))
        );
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_XBUTTONDOWN, 2 << 16),
            Some((VK_XBUTTON2.0 as i32, true))
        );
        assert_eq!(
            mouse_msg_to_vk_and_down(WM_XBUTTONUP, 2 << 16),
            Some((VK_XBUTTON2.0 as i32, false))
        );
        assert_eq!(mouse_msg_to_vk_and_down(WM_XBUTTONDOWN, 3 << 16), None);
        assert_eq!(mouse_msg_to_vk_and_down(WM_LBUTTONDOWN, 0), None);
    }

    #[test]
    fn other_sibling_vk_maps_left_right_modifier_pairs() {
        assert_eq!(
            other_sibling_vk(VK_LSHIFT.0 as u32, VK_SHIFT.0 as i32),
            Some(VK_RSHIFT.0 as i32)
        );
        assert_eq!(
            other_sibling_vk(VK_RSHIFT.0 as u32, VK_SHIFT.0 as i32),
            Some(VK_LSHIFT.0 as i32)
        );
        assert_eq!(
            other_sibling_vk(VK_LCONTROL.0 as u32, VK_CONTROL.0 as i32),
            Some(VK_RCONTROL.0 as i32)
        );
        assert_eq!(
            other_sibling_vk(VK_RMENU.0 as u32, VK_MENU.0 as i32),
            Some(VK_LMENU.0 as i32)
        );
        assert_eq!(
            other_sibling_vk(VK_LWIN.0 as u32, VK_LWIN.0 as i32),
            Some(VK_RWIN.0 as i32)
        );
        assert_eq!(other_sibling_vk(VK_SHIFT.0 as u32, VK_SHIFT.0 as i32), None);
    }

    #[test]
    fn hotkey_overlay_maps_digits_numpad_and_enter() {
        assert_eq!(
            hotkey_overlay_key_action(0x31),
            Some(HookEvent::OverlaySelectZone(0))
        );
        assert_eq!(
            hotkey_overlay_key_action(0x39),
            Some(HookEvent::OverlaySelectZone(8))
        );
        assert_eq!(
            hotkey_overlay_key_action(0x61),
            Some(HookEvent::OverlaySelectZone(0))
        );
        assert_eq!(
            hotkey_overlay_key_action(0x69),
            Some(HookEvent::OverlaySelectZone(8))
        );
        assert_eq!(
            hotkey_overlay_key_action(VK_RETURN.0 as u32),
            Some(HookEvent::OverlayHotkeyConfirm { x: 0, y: 0 })
        );
        assert_eq!(hotkey_overlay_key_action(0x30), None);
        assert_eq!(hotkey_overlay_key_action(b'A' as u32), None);
    }
}
