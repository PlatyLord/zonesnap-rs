use crate::config::{CustomZone, Layout, LayoutMode, OverlayStyle};
use crate::monitor::Rect;
use std::collections::HashSet;
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_SWISS, FW_SEMIBOLD, HBITMAP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, UpdateLayeredWindowIndirect, HWND_TOPMOST, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

/// Map a screen coordinate `(x, y)` inside `work` to a 0-based grid cell `(col, row)`.
pub fn grid_cell_at(work: Rect, cols: u32, rows: u32, x: i32, y: i32) -> (u32, u32) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let w = work.width().max(1);
    let h = work.height().max(1);
    let rel_x = (x - work.left).clamp(0, w - 1) as i64;
    let rel_y = (y - work.top).clamp(0, h - 1) as i64;
    let col = ((rel_x * cols as i64) / w as i64).clamp(0, cols as i64 - 1) as u32;
    let row = ((rel_y * rows as i64) / h as i64).clamp(0, rows as i64 - 1) as u32;
    (col, row)
}

/// Compute the physical pixel rectangle spanning from `anchor` cell to `current` cell.
/// Outer edges align flush with `work` using proportional rounding.
pub fn grid_span_rect(
    work: Rect,
    cols: u32,
    rows: u32,
    anchor: (u32, u32),
    current: (u32, u32),
) -> Rect {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let c1 = anchor.0.min(current.0).min(cols - 1);
    let c2 = anchor.0.max(current.0).min(cols - 1);
    let r1 = anchor.1.min(current.1).min(rows - 1);
    let r2 = anchor.1.max(current.1).min(rows - 1);

    let w = work.width() as f64;
    let h = work.height() as f64;

    let left = work.left + ((c1 as f64 * w) / cols as f64).round() as i32;
    let right = work.left + (((c2 + 1) as f64 * w) / cols as f64).round() as i32;
    let top = work.top + ((r1 as f64 * h) / rows as f64).round() as i32;
    let bottom = work.top + (((r2 + 1) as f64 * h) / rows as f64).round() as i32;

    Rect {
        left,
        top,
        right,
        bottom,
    }
}

/// Convert a normalized `[x1, y1, x2, y2]` (`0.0..=1.0`) zone into physical screen coordinates inside `work`.
pub fn custom_zone_pixel_rect(work: Rect, norm: [f32; 4]) -> Rect {
    let x1 = norm[0].min(norm[2]).clamp(0.0, 1.0) as f64;
    let y1 = norm[1].min(norm[3]).clamp(0.0, 1.0) as f64;
    let x2 = norm[0].max(norm[2]).clamp(0.0, 1.0) as f64;
    let y2 = norm[1].max(norm[3]).clamp(0.0, 1.0) as f64;

    let w = work.width() as f64;
    let h = work.height() as f64;

    Rect {
        left: work.left + (x1 * w).round() as i32,
        top: work.top + (y1 * h).round() as i32,
        right: work.left + (x2 * w).round() as i32,
        bottom: work.top + (y2 * h).round() as i32,
    }
}

/// Compute the combined bounding box of a non-empty slice of `Rect`s.
pub fn union_rects(rects: &[Rect]) -> Option<Rect> {
    let first = *rects.first()?;
    let mut acc = first;
    for r in &rects[1..] {
        acc.left = acc.left.min(r.left);
        acc.top = acc.top.min(r.top);
        acc.right = acc.right.max(r.right);
        acc.bottom = acc.bottom.max(r.bottom);
    }
    Some(acc)
}

fn is_near_zone_border(r: Rect, x: i32, y: i32, thresh: i32) -> bool {
    if x < r.left - thresh || x > r.right + thresh || y < r.top - thresh || y > r.bottom + thresh {
        return false;
    }
    let near_v_edge =
        ((x - r.left).abs() <= thresh || (x - r.right).abs() <= thresh) && y >= r.top && y <= r.bottom;
    let near_h_edge =
        ((y - r.top).abs() <= thresh || (y - r.bottom).abs() <= thresh) && x >= r.left && x <= r.right;
    near_v_edge || near_h_edge
}

/// Hit-test normalized custom zones at `(x, y)`.
/// Priority:
/// 1. Zones with an explicit `trigger` area containing `(x, y)` (smallest trigger area wins, no border-merge).
/// 2. Standard zones within `border_threshold_px` of a shared border (2+ bordering zones merge).
/// 3. Smallest-area standard zone containing `(x, y)`.
pub fn hit_test_custom_zones(
    work: Rect,
    zones: &[CustomZone],
    x: i32,
    y: i32,
    border_threshold_px: i32,
) -> Vec<usize> {
    let mut best_trigger: Option<(usize, i64)> = None;
    for (i, z) in zones.iter().enumerate() {
        if z.has_custom_trigger() {
            let tr = custom_zone_pixel_rect(work, z.effective_trigger());
            if tr.contains(x, y) {
                let area = tr.width() as i64 * tr.height() as i64;
                if best_trigger.map(|(_, a)| area < a).unwrap_or(true) {
                    best_trigger = Some((i, area));
                }
            }
        }
    }
    if let Some((idx, _)) = best_trigger {
        return vec![idx];
    }

    let std_rects: Vec<(usize, Rect)> = zones
        .iter()
        .enumerate()
        .filter(|(_, z)| !z.has_custom_trigger())
        .map(|(i, z)| (i, custom_zone_pixel_rect(work, z.bounds)))
        .collect();

    if border_threshold_px > 0 {
        let mut bordering: Vec<usize> = Vec::new();
        for &(i, r) in &std_rects {
            if is_near_zone_border(r, x, y, border_threshold_px) {
                bordering.push(i);
            }
        }
        if bordering.len() >= 2 {
            return bordering;
        }
    }

    let mut best: Option<(usize, i64)> = None;
    for &(i, r) in &std_rects {
        if r.contains(x, y) {
            let area = r.width() as i64 * r.height() as i64;
            if best.map(|(_, a)| area < a).unwrap_or(true) {
                best = Some((i, area));
            }
        }
    }
    match best {
        Some((idx, _)) => vec![idx],
        None => Vec::new(),
    }
}

pub fn scale_px(v: i32, dpi_scale: f32) -> i32 {
    ((v as f32) * dpi_scale.clamp(1.0, 4.0)).round().max(1.0) as i32
}

pub struct OverlayRenderState<'a> {
    pub work: Rect,
    pub dpi_scale: f32,
    pub layout: &'a Layout,
    pub style: &'a OverlayStyle,
    pub grid_anchor: Option<(u32, u32)>,
    pub grid_current: Option<(u32, u32)>,
    pub active_zones: &'a HashSet<usize>,
    pub target_rect: Option<Rect>,
    pub toast_text: Option<&'a str>,
}

#[derive(Clone, PartialEq)]
struct BaseLayerKey {
    work: Rect,
    dpi_scale_pct: u32,
    layout: Layout,
    style: OverlayStyle,
}

#[derive(Clone, PartialEq)]
struct FrameKey {
    work: Rect,
    dpi_scale_pct: u32,
    layout: Layout,
    style: OverlayStyle,
    grid_anchor: Option<(u32, u32)>,
    grid_current: Option<(u32, u32)>,
    active_zones: Vec<usize>,
    target_rect: Option<Rect>,
    toast_text: Option<String>,
}

impl FrameKey {
    fn matches(&self, state: &OverlayRenderState<'_>, dpi_scale_pct: u32) -> bool {
        self.grid_current == state.grid_current
            && self.grid_anchor == state.grid_anchor
            && self.target_rect == state.target_rect
            && self.work == state.work
            && self.dpi_scale_pct == dpi_scale_pct
            && self.toast_text.as_deref() == state.toast_text
            && self.active_zones.len() == state.active_zones.len()
            && self.active_zones.iter().all(|id| state.active_zones.contains(id))
            && &self.style == state.style
            && &self.layout == state.layout
    }
}

struct TextScratch {
    hdc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits_ptr: *mut u32,
    w: i32,
    h: i32,
    fonts: Vec<(i32, HFONT)>,
}

impl TextScratch {
    const fn new() -> Self {
        Self {
            hdc: HDC(std::ptr::null_mut()),
            hbmp: HBITMAP(std::ptr::null_mut()),
            old_bmp: HGDIOBJ(std::ptr::null_mut()),
            bits_ptr: std::ptr::null_mut(),
            w: 0,
            h: 0,
            fonts: Vec::new(),
        }
    }

    fn is_allocated(&self) -> bool {
        !self.hdc.0.is_null() || !self.fonts.is_empty()
    }

    fn release_surface(&mut self) {
        unsafe {
            if !self.hdc.0.is_null() {
                if !self.old_bmp.0.is_null() {
                    SelectObject(self.hdc, self.old_bmp);
                    self.old_bmp = HGDIOBJ::default();
                }
                if !self.hbmp.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
                    self.hbmp = HBITMAP::default();
                }
                let _ = DeleteDC(self.hdc);
                self.hdc = HDC::default();
            }
        }
        self.bits_ptr = std::ptr::null_mut();
        self.w = 0;
        self.h = 0;
    }

    fn release(&mut self) {
        self.release_surface();
        unsafe {
            for (_, hf) in self.fonts.drain(..) {
                if !hf.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(hf.0));
                }
            }
        }
    }

    fn ensure_buffer(&mut self, min_w: i32, min_h: i32) -> bool {
        let req_w = min_w.max(256);
        let req_h = min_h.max(64);
        if !self.bits_ptr.is_null() && self.w >= req_w && self.h >= req_h {
            return true;
        }
        let target_w = req_w.max(self.w);
        let target_h = req_h.max(self.h);
        self.release_surface();
        unsafe {
            let hdc = CreateCompatibleDC(HDC::default());
            if hdc.0.is_null() {
                return false;
            }
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: target_w,
                biHeight: -target_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(hdc);
                return false;
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(hbmp.0));
                let _ = DeleteDC(hdc);
                return false;
            }
            let old_bmp = SelectObject(hdc, HGDIOBJ(hbmp.0));
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00FF_FFFF));
            self.hdc = hdc;
            self.hbmp = hbmp;
            self.old_bmp = old_bmp;
            self.bits_ptr = bits as *mut u32;
            self.w = target_w;
            self.h = target_h;
            true
        }
    }

    fn get_font(&mut self, font_px: i32) -> HFONT {
        for &(px, hf) in &self.fonts {
            if px == font_px {
                return hf;
            }
        }
        let hf = unsafe {
            CreateFontW(
                -font_px,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                w!("Segoe UI"),
            )
        };
        self.fonts.push((font_px, hf));
        hf
    }
}

pub struct OverlayWindow {
    hwnd: HWND,
    visible: bool,
    current_work: Rect,
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits_ptr: *mut u32,
    buf_w: i32,
    buf_h: i32,
    cached_base: Vec<u32>,
    cached_base_key: Option<BaseLayerKey>,
    last_frame_key: Option<FrameKey>,
    last_maximize_key: Option<(Rect, OverlayStyle, u32)>,
    prev_dirty_rect: Option<Rect>,
    base_synced_in_dib: bool,
    text_scratch: TextScratch,
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

impl OverlayWindow {
    pub fn new() -> Option<Self> {
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let class_name = w!("ZoneSnap_OverlayWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                HWND::default(),
                None,
                hinstance,
                None,
            )
            .ok()?;

            Some(Self {
                hwnd,
                visible: false,
                current_work: Rect::default(),
                mem_dc: HDC::default(),
                hbmp: HBITMAP::default(),
                old_bmp: HGDIOBJ::default(),
                bits_ptr: std::ptr::null_mut(),
                buf_w: 0,
                buf_h: 0,
                cached_base: Vec::new(),
                cached_base_key: None,
                last_frame_key: None,
                last_maximize_key: None,
                prev_dirty_rect: None,
                base_synced_in_dib: false,
                text_scratch: TextScratch::new(),
            })
        }
    }

    pub fn hwnd_raw(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    fn release_dib(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old_bmp.0.is_null() {
                    SelectObject(self.mem_dc, self.old_bmp);
                    self.old_bmp = HGDIOBJ::default();
                }
                if !self.hbmp.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
                    self.hbmp = HBITMAP::default();
                }
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
        }
        self.bits_ptr = std::ptr::null_mut();
        self.buf_w = 0;
        self.buf_h = 0;
        self.prev_dirty_rect = None;
        self.base_synced_in_dib = false;
    }

    fn ensure_dib(&mut self, w: i32, h: i32) -> bool {
        if !self.bits_ptr.is_null() && self.buf_w == w && self.buf_h == h {
            return true;
        }
        self.release_dib();
        unsafe {
            let hdc_screen = CreateCompatibleDC(HDC::default());
            if hdc_screen.0.is_null() {
                return false;
            }
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(hdc_screen, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(hdc_screen);
                return false;
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(hbmp.0));
                let _ = DeleteDC(hdc_screen);
                return false;
            }
            let old_bmp = SelectObject(hdc_screen, HGDIOBJ(hbmp.0));
            self.mem_dc = hdc_screen;
            self.hbmp = hbmp;
            self.old_bmp = old_bmp;
            self.bits_ptr = bits as *mut u32;
            self.buf_w = w;
            self.buf_h = h;
            true
        }
    }

    pub fn show_for_monitor(&mut self, work: Rect) {
        self.current_work = work;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                work.left,
                work.top,
                work.width().max(1),
                work.height().max(1),
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
        }
        self.visible = true;
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
        self.last_frame_key = None;
        self.last_maximize_key = None;
        self.prev_dirty_rect = None;
        self.base_synced_in_dib = false;
    }

    pub fn has_allocated_buffers(&self) -> bool {
        !self.bits_ptr.is_null()
            || self.cached_base.capacity() > 0
            || self.current_work.width() > 1
            || self.text_scratch.is_allocated()
    }

    /// Release all multi-megabyte backing surfaces and shrink DWM's cached layered
    /// redirection surface to 1x1 when the overlay has remained hidden past its idle grace period.
    pub fn release_idle_buffers(&mut self) {
        if self.visible {
            return;
        }

        if !self.hwnd.0.is_null() && self.ensure_dib(1, 1) {
            unsafe {
                *self.bits_ptr = 0;
                let pt_dst = POINT { x: 0, y: 0 };
                let size = SIZE { cx: 1, cy: 1 };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    Some(&pt_dst),
                    Some(&size),
                    self.mem_dc,
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    1,
                    1,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_HIDEWINDOW,
                );
            }
        }

        self.release_dib();
        self.text_scratch.release();
        self.cached_base = Vec::new();
        self.cached_base_key = None;
        self.last_frame_key = None;
        self.last_maximize_key = None;
        self.prev_dirty_rect = None;
        self.base_synced_in_dib = false;
        self.current_work = Rect::default();
    }

    pub fn render_maximize_preview(&mut self, work: Rect, style: &OverlayStyle, dpi_scale: f32) {
        let scale = dpi_scale.clamp(1.0, 4.0);
        let scale_pct = (scale * 100.0).round() as u32;
        let key = (work, style.clone(), scale_pct);
        if self.visible && self.last_maximize_key.as_ref() == Some(&key) {
            return;
        }
        self.last_frame_key = None;
        self.prev_dirty_rect = None;
        self.base_synced_in_dib = false;

        if work != self.current_work || !self.visible {
            self.show_for_monitor(work);
        }

        let w = work.width().max(1);
        let h = work.height().max(1);
        if !self.ensure_dib(w, h) {
            return;
        }

        let total_px = (w as usize) * (h as usize);
        let hi = style.highlight_color;
        let hi_a = (style.highlight_opacity.clamp(0.05, 0.95) * 255.0).round() as u8;
        let bd = style.border_color;

        unsafe {
            let buf = std::slice::from_raw_parts_mut(self.bits_ptr, total_px);
            buf.fill(premul_bgra(12, 16, 24, 72));
            let inset = scale_px(8, scale);
            let rw = (w - inset * 2).max(16);
            let rh = (h - inset * 2).max(16);
            fill_rect(buf, w, h, inset, inset, rw, rh, hi[0], hi[1], hi[2], hi_a);
            stroke_rect(
                buf,
                w,
                h,
                inset,
                inset,
                rw,
                rh,
                scale_px(3, scale),
                bd[0],
                bd[1],
                bd[2],
                240,
            );

            let pill_w = scale_px(152, scale).min(rw);
            let pill_h = scale_px(42, scale).min(rh);
            let px = (w - pill_w) / 2;
            let py = (h - pill_h) / 2;
            let rad = scale_px(10, scale);
            fill_rounded_rect(buf, w, h, px, py, pill_w, pill_h, rad, 15, 23, 42, 230);
            let inner_pad = scale_px(2, scale);
            stroke_rect(
                buf,
                w,
                h,
                px + inner_pad,
                py + inner_pad,
                (pill_w - inner_pad * 2).max(4),
                (pill_h - inner_pad * 2).max(4),
                scale_px(1, scale),
                bd[0],
                bd[1],
                bd[2],
                180,
            );
            draw_aa_text_on_bgra(
                &mut self.text_scratch,
                buf,
                w,
                h,
                px,
                py,
                pill_w,
                pill_h,
                "Maximize",
                scale_px(19, scale),
                [248, 250, 252],
            );

            let pt_dst = POINT {
                x: work.left,
                y: work.top,
            };
            let size = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&pt_dst),
                Some(&size),
                self.mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
        self.last_maximize_key = Some(key);
    }

    pub fn render(&mut self, state: &OverlayRenderState<'_>) {
        self.last_maximize_key = None;
        let dpi_scale = state.dpi_scale.clamp(1.0, 4.0);
        let dpi_scale_pct = (dpi_scale * 100.0).round() as u32;

        if self.visible
            && self
                .last_frame_key
                .as_ref()
                .is_some_and(|k| k.matches(state, dpi_scale_pct))
        {
            return;
        }

        let was_visible = self.visible;
        let work_changed = state.work != self.current_work;
        if work_changed || !was_visible {
            self.show_for_monitor(state.work);
        }

        let w = state.work.width().max(1);
        let h = state.work.height().max(1);
        if !self.ensure_dib(w, h) {
            return;
        }

        let base_key = BaseLayerKey {
            work: state.work,
            dpi_scale_pct,
            layout: state.layout.clone(),
            style: state.style.clone(),
        };
        let total_px = (w as usize) * (h as usize);
        let base_rebuilt =
            self.cached_base_key.as_ref() != Some(&base_key) || self.cached_base.len() != total_px;
        if base_rebuilt {
            self.cached_base.resize(total_px, 0);
            paint_base_layer(
                &mut self.text_scratch,
                &mut self.cached_base,
                w,
                h,
                state.work,
                dpi_scale,
                state.layout,
                state.style,
            );
            self.cached_base_key = Some(base_key);
        }

        let full_update =
            !was_visible || work_changed || base_rebuilt || !self.base_synced_in_dib;

        unsafe {
            let buf = std::slice::from_raw_parts_mut(self.bits_ptr, total_px);
            let upload_dirty: Option<Rect> = if full_update {
                buf.copy_from_slice(&self.cached_base);
                self.base_synced_in_dib = true;
                let new_dirty = paint_dynamic_layer(&mut self.text_scratch, buf, w, h, state);
                self.prev_dirty_rect = new_dirty;
                None
            } else {
                if let Some(prev) = self.prev_dirty_rect {
                    restore_rect_from_base(buf, &self.cached_base, w, h, prev);
                }
                let new_dirty = paint_dynamic_layer(&mut self.text_scratch, buf, w, h, state);
                let combined = match (self.prev_dirty_rect, new_dirty) {
                    (Some(a), Some(b)) => union_rects(&[a, b]),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };
                self.prev_dirty_rect = new_dirty;
                combined
            };

            if full_update || upload_dirty.is_some() {
                let pt_dst = POINT {
                    x: state.work.left,
                    y: state.work.top,
                };
                let size = SIZE { cx: w, cy: h };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let dirty_win = upload_dirty.map(|d| d.to_win32());
                let prc_dirty = dirty_win
                    .as_ref()
                    .map(|r| r as *const RECT)
                    .unwrap_or(std::ptr::null());
                let info = UPDATELAYEREDWINDOWINFO {
                    cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                    hdcDst: HDC::default(),
                    pptDst: &pt_dst,
                    psize: &size,
                    hdcSrc: self.mem_dc,
                    pptSrc: &pt_src,
                    crKey: COLORREF(0),
                    pblend: &blend,
                    dwFlags: ULW_ALPHA,
                    prcDirty: prc_dirty,
                };
                let _ = UpdateLayeredWindowIndirect(self.hwnd, &info);
            }
        }

        let mut sorted_active: Vec<usize> = state.active_zones.iter().copied().collect();
        sorted_active.sort_unstable();
        self.last_frame_key = Some(FrameKey {
            work: state.work,
            dpi_scale_pct,
            layout: state.layout.clone(),
            style: state.style.clone(),
            grid_anchor: state.grid_anchor,
            grid_current: state.grid_current,
            active_zones: sorted_active,
            target_rect: state.target_rect,
            toast_text: state.toast_text.map(str::to_string),
        });
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        self.text_scratch.release();
        self.release_dib();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

#[inline(always)]
fn div255(v: u32) -> u32 {
    (v + 128 + ((v + 128) >> 8)) >> 8
}

#[inline(always)]
fn premul_bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let a32 = a as u32;
    let pr = div255(r as u32 * a32);
    let pg = div255(g as u32 * a32);
    let pb = div255(b as u32 * a32);
    (a32 << 24) | (pr << 16) | (pg << 8) | pb
}

#[inline(always)]
fn blend_pixel_premul(dst: u32, sa: u32, inv: u32, sr: u32, sg: u32, sb: u32) -> u32 {
    let da = (dst >> 24) & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;

    let out_a = (sa + div255(da * inv)).min(255);
    let out_r = (sr + div255(dr * inv)).min(255);
    let out_g = (sg + div255(dg * inv)).min(255);
    let out_b = (sb + div255(db * inv)).min(255);
    (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b
}

#[inline(always)]
fn blend_pixel(dst: u32, src_r: u8, src_g: u8, src_b: u8, src_a: u8) -> u32 {
    if src_a == 0 {
        return dst;
    }
    if src_a == 255 {
        return premul_bgra(src_r, src_g, src_b, 255);
    }
    let sa = src_a as u32;
    let inv = 255 - sa;
    let sr = div255(src_r as u32 * sa);
    let sg = div255(src_g as u32 * sa);
    let sb = div255(src_b as u32 * sa);
    blend_pixel_premul(dst, sa, inv, sr, sg, sb)
}

fn fill_rect(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    if a == 0 {
        return;
    }
    let x0 = rx.max(0);
    let y0 = ry.max(0);
    let x1 = (rx + rw).min(bw);
    let y1 = (ry + rh).min(bh);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    if a == 255 {
        let solid = premul_bgra(r, g, b, 255);
        for y in y0..y1 {
            let start = (y * bw + x0) as usize;
            let end = (y * bw + x1) as usize;
            buf[start..end].fill(solid);
        }
        return;
    }

    let sa = a as u32;
    let inv = 255 - sa;
    let sr = div255(r as u32 * sa);
    let sg = div255(g as u32 * sa);
    let sb = div255(b as u32 * sa);
    for y in y0..y1 {
        let start = (y * bw + x0) as usize;
        let end = (y * bw + x1) as usize;
        for px in &mut buf[start..end] {
            *px = blend_pixel_premul(*px, sa, inv, sr, sg, sb);
        }
    }
}

fn stroke_rect(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    thickness: i32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let t = thickness.max(1);
    if rw <= 0 || rh <= 0 {
        return;
    }
    fill_rect(buf, bw, bh, rx, ry, rw, t, r, g, b, a);
    fill_rect(buf, bw, bh, rx, ry + rh - t, rw, t, r, g, b, a);
    fill_rect(buf, bw, bh, rx, ry + t, t, (rh - 2 * t).max(0), r, g, b, a);
    fill_rect(
        buf,
        bw,
        bh,
        rx + rw - t,
        ry + t,
        t,
        (rh - 2 * t).max(0),
        r,
        g,
        b,
        a,
    );
}

fn fill_rounded_rect(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    radius: i32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let rad = radius.min(rw / 2).min(rh / 2).max(0);
    let x0 = rx.max(0);
    let y0 = ry.max(0);
    let x1 = (rx + rw).min(bw);
    let y1 = (ry + rh).min(bh);
    let r2 = rad * rad;

    let sa = a as u32;
    let inv = 255 - sa;
    let sr = div255(r as u32 * sa);
    let sg = div255(g as u32 * sa);
    let sb = div255(b as u32 * sa);

    for y in y0..y1 {
        let dy = if y < ry + rad {
            (ry + rad) - y
        } else if y >= ry + rh - rad {
            y - (ry + rh - rad - 1)
        } else {
            0
        };
        let row_off = (y * bw) as usize;
        for x in x0..x1 {
            if dy > 0 {
                let dx = if x < rx + rad {
                    (rx + rad) - x
                } else if x >= rx + rw - rad {
                    x - (rx + rw - rad - 1)
                } else {
                    0
                };
                if dx > 0 && dx * dx + dy * dy > r2 {
                    continue;
                }
            }
            let idx = row_off + x as usize;
            buf[idx] = blend_pixel_premul(buf[idx], sa, inv, sr, sg, sb);
        }
    }
}

/// Draw crisp anti-aliased white/tinted text onto a 32-bit premultiplied BGRA buffer
/// reusing `scratch`'s cached GDI DC, DIB section, and `HFONT`s.
fn draw_aa_text_on_bgra(
    scratch: &mut TextScratch,
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    text: &str,
    font_px: i32,
    color: [u8; 3],
) {
    if rw <= 0 || rh <= 0 || text.is_empty() {
        return;
    }
    if !scratch.ensure_buffer(rw, rh) || scratch.bits_ptr.is_null() {
        return;
    }
    unsafe {
        let scratch_w = scratch.w;
        let bits = std::slice::from_raw_parts_mut(scratch.bits_ptr, (scratch_w * scratch.h) as usize);
        for sy in 0..rh {
            let off = (sy * scratch_w) as usize;
            bits[off..off + rw as usize].fill(0);
        }

        let font = scratch.get_font(font_px);
        let old_font = SelectObject(scratch.hdc, HGDIOBJ(font.0));

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut tr = RECT {
            left: 0,
            top: 0,
            right: rw,
            bottom: rh,
        };
        DrawTextW(
            scratch.hdc,
            &mut wide,
            &mut tr,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        for sy in 0..rh {
            let dy = ry + sy;
            if dy < 0 || dy >= bh {
                continue;
            }
            let row_off = (sy * scratch_w) as usize;
            let dst_row = (dy * bw) as usize;
            for sx in 0..rw {
                let dx = rx + sx;
                if dx < 0 || dx >= bw {
                    continue;
                }
                let px = bits[row_off + sx as usize];
                let r = ((px >> 16) & 0xFF) as u32;
                let g = ((px >> 8) & 0xFF) as u32;
                let b = (px & 0xFF) as u32;
                let lum = ((r * 77 + g * 150 + b * 29) >> 8).min(255) as u8;
                if lum > 0 {
                    let dst_idx = dst_row + dx as usize;
                    buf[dst_idx] = blend_pixel(buf[dst_idx], color[0], color[1], color[2], lum);
                }
            }
        }

        SelectObject(scratch.hdc, old_font);
    }
}

fn paint_base_layer(
    scratch: &mut TextScratch,
    buf: &mut [u32],
    w: i32,
    h: i32,
    work: Rect,
    dpi_scale: f32,
    layout: &Layout,
    style: &OverlayStyle,
) {
    buf.fill(premul_bgra(12, 16, 24, 96));
    let bg_a = (style.zone_bg_opacity.clamp(0.0, 0.8) * 255.0).round() as u8;
    let scale = dpi_scale.clamp(1.0, 4.0);
    let line_1 = scale_px(1, scale);
    let line_2 = scale_px(2, scale);

    match &layout.mode {
        LayoutMode::DynamicGrid { cols, rows } => {
            let cols = (*cols).max(1);
            let rows = (*rows).max(1);
            for c in 1..cols {
                let gx = ((c as f64 * w as f64) / cols as f64).round() as i32;
                fill_rect(buf, w, h, gx, 0, line_1, h, 255, 255, 255, 42);
            }
            for r in 1..rows {
                let gy = ((r as f64 * h as f64) / rows as f64).round() as i32;
                fill_rect(buf, w, h, 0, gy, w, line_1, 255, 255, 255, 42);
            }
            stroke_rect(buf, w, h, 0, 0, w, h, line_1, 255, 255, 255, 55);
        }
        LayoutMode::CustomZones { zones } => {
            let gap = scale_px(4, scale);
            let pill_rad = scale_px(7, scale);
            let font_sz = scale_px(22, scale);
            for (idx, z) in zones.iter().enumerate() {
                if z.has_custom_trigger() {
                    continue;
                }
                let pxr = custom_zone_pixel_rect(work, z.bounds);
                let rx = pxr.left - work.left + gap;
                let ry = pxr.top - work.top + gap;
                let rw = (pxr.width() - gap * 2).max(4);
                let rh = (pxr.height() - gap * 2).max(4);

                fill_rect(buf, w, h, rx, ry, rw, rh, 255, 255, 255, bg_a);
                stroke_rect(buf, w, h, rx, ry, rw, rh, line_1, 226, 232, 240, 110);

                let num = format!("{}", idx + 1);
                let badge_w = scale_px(44, scale).min(rw);
                let badge_h = scale_px(34, scale).min(rh);
                let bx = rx + (rw - badge_w) / 2;
                let by = ry + (rh - badge_h) / 2;
                fill_rounded_rect(buf, w, h, bx, by, badge_w, badge_h, pill_rad, 15, 23, 42, 165);
                draw_aa_text_on_bgra(
                    scratch,
                    buf,
                    w,
                    h,
                    bx,
                    by,
                    badge_w,
                    badge_h,
                    &num,
                    font_sz,
                    [226, 232, 240],
                );
            }
            // Draw custom trigger drop pads on top so they sit cleanly above underlying columns
            let tr = style.trigger_color;
            let tr_alpha = style.trigger_opacity.clamp(0.05, 0.85);
            let tr_a = (tr_alpha * 255.0).round() as u8;
            // Compute badge text color against trigger pad composited over the dark overlay backdrop (12, 16, 24)
            let comp_r = (tr[0] as f32 * tr_alpha + 12.0 * (1.0 - tr_alpha)) / 255.0;
            let comp_g = (tr[1] as f32 * tr_alpha + 16.0 * (1.0 - tr_alpha)) / 255.0;
            let comp_b = (tr[2] as f32 * tr_alpha + 24.0 * (1.0 - tr_alpha)) / 255.0;
            let tr_lum = 0.2126 * comp_r + 0.7152 * comp_g + 0.0722 * comp_b;
            let badge_rgb = if tr_lum > 0.30 {
                [15, 23, 42]
            } else {
                [248, 250, 252]
            };

            for (idx, z) in zones.iter().enumerate() {
                if !z.has_custom_trigger() {
                    continue;
                }
                let pxr = custom_zone_pixel_rect(work, z.effective_trigger());
                let rx = pxr.left - work.left + gap;
                let ry = pxr.top - work.top + gap;
                let rw = (pxr.width() - gap * 2).max(4);
                let rh = (pxr.height() - gap * 2).max(4);

                fill_rect(buf, w, h, rx, ry, rw, rh, tr[0], tr[1], tr[2], tr_a);
                stroke_rect(buf, w, h, rx, ry, rw, rh, line_2, tr[0], tr[1], tr[2], 215);

                let num = format!("{}", idx + 1);
                let badge_w = scale_px(48, scale).min(rw);
                let badge_h = scale_px(36, scale).min(rh);
                draw_aa_text_on_bgra(
                    scratch,
                    buf,
                    w,
                    h,
                    rx + (rw - badge_w) / 2,
                    ry + (rh - badge_h) / 2,
                    badge_w,
                    badge_h,
                    &num,
                    font_sz,
                    badge_rgb,
                );
            }
        }
    }
}

fn clamp_and_union_dirty(
    acc: &mut Option<Rect>,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    bw: i32,
    bh: i32,
) {
    let left = rx.max(0);
    let top = ry.max(0);
    let right = (rx + rw).min(bw);
    let bottom = (ry + rh).min(bh);
    if left >= right || top >= bottom {
        return;
    }
    let next = Rect {
        left,
        top,
        right,
        bottom,
    };
    *acc = Some(match *acc {
        Some(prev) => Rect {
            left: prev.left.min(next.left),
            top: prev.top.min(next.top),
            right: prev.right.max(next.right),
            bottom: prev.bottom.max(next.bottom),
        },
        None => next,
    });
}

fn restore_rect_from_base(dst: &mut [u32], src: &[u32], bw: i32, bh: i32, r: Rect) {
    let x0 = r.left.clamp(0, bw);
    let x1 = r.right.clamp(0, bw);
    let y0 = r.top.clamp(0, bh);
    let y1 = r.bottom.clamp(0, bh);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for y in y0..y1 {
        let start = (y * bw + x0) as usize;
        let end = (y * bw + x1) as usize;
        dst[start..end].copy_from_slice(&src[start..end]);
    }
}

fn paint_dynamic_layer(
    scratch: &mut TextScratch,
    buf: &mut [u32],
    w: i32,
    h: i32,
    state: &OverlayRenderState<'_>,
) -> Option<Rect> {
    let hi = state.style.highlight_color;
    let hi_a = (state.style.highlight_opacity.clamp(0.05, 0.95) * 255.0).round() as u8;
    let bd = state.style.border_color;
    let scale = state.dpi_scale.clamp(1.0, 4.0);
    let line_1 = scale_px(1, scale);
    let line_2 = scale_px(2, scale);
    let line_3 = scale_px(3, scale);
    let mut dirty: Option<Rect> = None;

    match &state.layout.mode {
        LayoutMode::DynamicGrid { .. } => {
            if let Some(target) = state.target_rect {
                let rx = target.left - state.work.left;
                let ry = target.top - state.work.top;
                let rw = target.width();
                let rh = target.height();
                fill_rect(buf, w, h, rx, ry, rw, rh, hi[0], hi[1], hi[2], hi_a);
                stroke_rect(buf, w, h, rx, ry, rw, rh, line_2, bd[0], bd[1], bd[2], 235);
                clamp_and_union_dirty(&mut dirty, rx, ry, rw, rh, w, h);

                if let (Some(a), Some(c)) = (state.grid_anchor, state.grid_current) {
                    let span_cols = a.0.abs_diff(c.0) + 1;
                    let span_rows = a.1.abs_diff(c.1) + 1;
                    let label = format!("{span_cols} \u{00D7} {span_rows}");
                    let pill_w = scale_px(104, scale).min(rw.max(scale_px(40, scale)));
                    let pill_h = scale_px(34, scale).min(rh.max(scale_px(24, scale)));
                    let px = rx + (rw - pill_w) / 2;
                    let py = ry + (rh - pill_h) / 2;
                    fill_rounded_rect(
                        buf,
                        w,
                        h,
                        px,
                        py,
                        pill_w,
                        pill_h,
                        scale_px(8, scale),
                        15,
                        23,
                        42,
                        210,
                    );
                    draw_aa_text_on_bgra(
                        scratch,
                        buf,
                        w,
                        h,
                        px,
                        py,
                        pill_w,
                        pill_h,
                        &label,
                        scale_px(18, scale),
                        [248, 250, 252],
                    );
                    clamp_and_union_dirty(&mut dirty, px, py, pill_w, pill_h, w, h);
                }
            }
        }
        LayoutMode::CustomZones { zones } => {
            let gap = scale_px(4, scale);
            let pill_rad = scale_px(7, scale);
            let font_sz = scale_px(22, scale);
            for &idx in state.active_zones {
                let Some(z) = zones.get(idx) else {
                    continue;
                };
                let pxr = custom_zone_pixel_rect(state.work, z.bounds);
                let rx = pxr.left - state.work.left + gap;
                let ry = pxr.top - state.work.top + gap;
                let rw = (pxr.width() - gap * 2).max(4);
                let rh = (pxr.height() - gap * 2).max(4);

                fill_rect(buf, w, h, rx, ry, rw, rh, hi[0], hi[1], hi[2], hi_a);
                stroke_rect(buf, w, h, rx, ry, rw, rh, line_2, bd[0], bd[1], bd[2], 220);
                clamp_and_union_dirty(&mut dirty, rx, ry, rw, rh, w, h);

                if z.has_custom_trigger() {
                    let tr = state.style.trigger_color;
                    let tpx = custom_zone_pixel_rect(state.work, z.effective_trigger());
                    let tx = tpx.left - state.work.left + gap;
                    let ty = tpx.top - state.work.top + gap;
                    let tw = (tpx.width() - gap * 2).max(4);
                    let th = (tpx.height() - gap * 2).max(4);
                    stroke_rect(buf, w, h, tx, ty, tw, th, line_2, tr[0], tr[1], tr[2], 235);
                    clamp_and_union_dirty(&mut dirty, tx, ty, tw, th, w, h);
                } else {
                    let num = format!("{}", idx + 1);
                    let badge_w = scale_px(44, scale).min(rw);
                    let badge_h = scale_px(34, scale).min(rh);
                    let bx = rx + (rw - badge_w) / 2;
                    let by = ry + (rh - badge_h) / 2;
                    fill_rounded_rect(
                        buf, w, h, bx, by, badge_w, badge_h, pill_rad, 15, 23, 42, 215,
                    );
                    draw_aa_text_on_bgra(
                        scratch,
                        buf,
                        w,
                        h,
                        bx,
                        by,
                        badge_w,
                        badge_h,
                        &num,
                        font_sz,
                        [255, 255, 255],
                    );
                }
            }

            if let Some(target) = state.target_rect {
                let rx = target.left - state.work.left;
                let ry = target.top - state.work.top;
                let rw = target.width();
                let rh = target.height();
                if state.active_zones.len() > 1 {
                    fill_rect(
                        buf,
                        w,
                        h,
                        rx,
                        ry,
                        rw,
                        rh,
                        hi[0],
                        hi[1],
                        hi[2],
                        (hi_a as u16 * 3 / 4) as u8,
                    );
                }
                stroke_rect(buf, w, h, rx, ry, rw, rh, line_3, bd[0], bd[1], bd[2], 245);
                clamp_and_union_dirty(&mut dirty, rx, ry, rw, rh, w, h);
            }
        }
    }

    if let Some(toast) = state.toast_text {
        let min_w = scale_px(160, scale);
        let pad_w = scale_px(48, scale);
        let char_w = scale_px(11, scale);
        let pill_w = ((toast.chars().count() as i32) * char_w + pad_w)
            .clamp(min_w, (w - scale_px(40, scale)).max(min_w));
        let pill_h = scale_px(40, scale);
        let px = (w - pill_w) / 2;
        let py = scale_px(22, scale);
        fill_rounded_rect(
            buf,
            w,
            h,
            px,
            py,
            pill_w,
            pill_h,
            scale_px(10, scale),
            15,
            23,
            42,
            235,
        );
        stroke_rect(
            buf,
            w,
            h,
            px + line_2,
            py + line_2,
            (pill_w - line_2 * 2).max(4),
            (pill_h - line_2 * 2).max(4),
            line_1,
            bd[0],
            bd[1],
            bd[2],
            170,
        );
        draw_aa_text_on_bgra(
            scratch,
            buf,
            w,
            h,
            px,
            py,
            pill_w,
            pill_h,
            toast,
            scale_px(17, scale),
            [248, 250, 252],
        );
        clamp_and_union_dirty(&mut dirty, px, py, pill_w, pill_h, w, h);
    }

    dirty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cell_and_span_align_flush_with_work_area() {
        let work = Rect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        assert_eq!(grid_cell_at(work, 12, 6, 1920, 0), (0, 0));
        assert_eq!(grid_cell_at(work, 12, 6, 3839, 1039), (11, 5));

        let full = grid_span_rect(work, 12, 6, (0, 0), (11, 5));
        assert_eq!(full, work);

        let left_half = grid_span_rect(work, 12, 6, (5, 5), (0, 0));
        assert_eq!(left_half.left, 1920);
        assert_eq!(left_half.right, 2880);
        assert_eq!(left_half.top, 0);
        assert_eq!(left_half.bottom, 1040);
    }

    #[test]
    fn custom_zones_shared_border_and_union_merge() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 1000,
        };
        let zones = vec![
            CustomZone::simple([0.0, 0.0, 0.5, 1.0]),
            CustomZone::simple([0.5, 0.0, 1.0, 1.0]),
        ];

        assert_eq!(hit_test_custom_zones(work, &zones, 250, 500, 16), vec![0]);
        assert_eq!(hit_test_custom_zones(work, &zones, 750, 500, 16), vec![1]);
        assert_eq!(
            hit_test_custom_zones(work, &zones, 495, 500, 16),
            vec![0, 1]
        );

        let r0 = custom_zone_pixel_rect(work, zones[0].bounds);
        let r1 = custom_zone_pixel_rect(work, zones[1].bounds);
        assert_eq!(union_rects(&[r0, r1]), Some(work));
    }

    #[test]
    fn custom_trigger_zone_takes_priority_without_stealing_sides() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 1000,
        };
        let zones = vec![
            CustomZone::simple([0.0, 0.0, 0.5, 1.0]),
            CustomZone::simple([0.5, 0.0, 1.0, 1.0]),
            CustomZone::with_trigger([0.15, 0.0, 0.85, 1.0], [0.42, 0.25, 0.58, 0.75]),
        ];

        // Inside Center Focus output bounds (0.15..0.85), outside its trigger -> hits Left (0)
        assert_eq!(hit_test_custom_zones(work, &zones, 350, 500, 16), vec![0]);
        // Inside Center Focus trigger -> hits Center Focus (2) cleanly with no border-merge
        assert_eq!(hit_test_custom_zones(work, &zones, 500, 500, 16), vec![2]);
        assert_eq!(
            custom_zone_pixel_rect(work, zones[2].bounds),
            Rect {
                left: 150,
                top: 0,
                right: 850,
                bottom: 1000
            }
        );
        // Inside Right column -> hits Right (1)
        assert_eq!(hit_test_custom_zones(work, &zones, 650, 500, 16), vec![1]);
    }

    #[test]
    fn idle_buffer_eviction_frees_and_rebuilds_surfaces() {
        let mut overlay = OverlayWindow::new().expect("create overlay window");
        let work = Rect {
            left: 0,
            top: 0,
            right: 320,
            bottom: 200,
        };
        let layout = Layout {
            name: "Grid".to_string(),
            mode: LayoutMode::DynamicGrid { cols: 4, rows: 2 },
        };
        let style = OverlayStyle::default();
        let active = HashSet::new();
        let state = OverlayRenderState {
            work,
            dpi_scale: 1.0,
            layout: &layout,
            style: &style,
            grid_anchor: Some((0, 0)),
            grid_current: Some((1, 1)),
            active_zones: &active,
            target_rect: Some(grid_span_rect(work, 4, 2, (0, 0), (1, 1))),
            toast_text: None,
        };

        overlay.render(&state);
        assert!(overlay.is_visible());
        assert!(overlay.has_allocated_buffers());
        assert!(overlay.cached_base.capacity() > 0);

        overlay.hide();
        assert!(!overlay.is_visible());
        overlay.release_idle_buffers();
        assert!(!overlay.has_allocated_buffers());
        assert_eq!(overlay.cached_base.capacity(), 0);
        assert!(overlay.bits_ptr.is_null());

        overlay.render(&state);
        assert!(overlay.is_visible());
        assert!(overlay.has_allocated_buffers());
        overlay.hide();
    }

    #[test]
    fn scale_px_clamps_and_scales_proportionally() {
        assert_eq!(scale_px(16, 1.0), 16);
        assert_eq!(scale_px(16, 1.5), 24);
        assert_eq!(scale_px(16, 2.0), 32);
        assert_eq!(scale_px(1, 0.5), 1);
    }

    #[test]
    fn dirty_rect_restore_and_incremental_grid_render_have_zero_ghosting() {
        let base: Vec<u32> = (0..(20 * 10)).map(|i| i as u32).collect();
        let mut buf = base.clone();
        // Paint outside & inside sub-rect
        buf[0] = 0xDEAD_BEEF;
        for y in 2..6 {
            for x in 4..10 {
                buf[y * 20 + x] = 0xFFFF_FFFF;
            }
        }
        restore_rect_from_base(
            &mut buf,
            &base,
            20,
            10,
            Rect {
                left: 4,
                top: 2,
                right: 10,
                bottom: 6,
            },
        );
        // Untouched pixel outside dirty rect remains intact; inside rect matches base identically
        assert_eq!(buf[0], 0xDEAD_BEEF);
        for y in 2..6 {
            for x in 4..10 {
                assert_eq!(buf[y * 20 + x], base[y * 20 + x]);
            }
        }

        // Incremental Dynamic Grid transitions restore clean base pixels on cell move
        let mut overlay = OverlayWindow::new().expect("create overlay window");
        let work = Rect {
            left: 0,
            top: 0,
            right: 400,
            bottom: 200,
        };
        let layout = Layout {
            name: "Grid".to_string(),
            mode: LayoutMode::DynamicGrid { cols: 4, rows: 2 },
        };
        let style = OverlayStyle::default();
        let active = HashSet::new();
        let s1 = OverlayRenderState {
            work,
            dpi_scale: 1.0,
            layout: &layout,
            style: &style,
            grid_anchor: Some((0, 0)),
            grid_current: Some((0, 0)),
            active_zones: &active,
            target_rect: Some(grid_span_rect(work, 4, 2, (0, 0), (0, 0))),
            toast_text: None,
        };
        overlay.render(&s1);
        assert!(overlay.base_synced_in_dib);

        let s2 = OverlayRenderState {
            grid_anchor: Some((2, 1)),
            grid_current: Some((3, 1)),
            target_rect: Some(grid_span_rect(work, 4, 2, (2, 1), (3, 1))),
            ..s1
        };
        overlay.render(&s2);

        // Cell (0, 0) center pixel in the live DIB must match cached_base cleanly (no ghosting)
        let dib_slice = unsafe {
            std::slice::from_raw_parts(overlay.bits_ptr, (400 * 200) as usize)
        };
        let check_idx = 25 * 400 + 25;
        assert_eq!(dib_slice[check_idx], overlay.cached_base[check_idx]);
        overlay.hide();
    }
}
