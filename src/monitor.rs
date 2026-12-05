use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, DISPLAY_DEVICEW,
    HDC, HMONITOR, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

/// Physical-pixel rectangle matching Win32 RECT semantics (`right` and `bottom` exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn to_win32(self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }

    pub fn from_win32(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Information about a physical display monitor in PerMonitorV2 physical coordinates.
#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub hmonitor: isize,
    pub device_name: String,
    pub friendly_name: String,
    pub hardware_id: Option<String>,
    pub rc_monitor: Rect,
    pub rc_work: Rect,
    pub is_primary: bool,
    pub dpi_x: u32,
    pub dpi_y: u32,
}

impl MonitorInfo {
    /// Legacy profile key combining Windows device name and physical resolution.
    pub fn legacy_profile_key(&self) -> String {
        format!(
            "{}_{}x{}",
            self.device_name,
            self.rc_monitor.width(),
            self.rc_monitor.height()
        )
    }

    /// Stable profile key using hardware PnP monitor ID when available, falling back to device name.
    pub fn profile_key(&self) -> String {
        if let Some(hw) = &self.hardware_id {
            if !hw.is_empty() {
                return format!(
                    "{}_{}x{}",
                    hw,
                    self.rc_monitor.width(),
                    self.rc_monitor.height()
                );
            }
        }
        self.legacy_profile_key()
    }

    /// Return the `MONITOR_<MODEL>_` prefix if `hardware_id` identifies a PnP monitor model.
    pub fn hardware_model_prefix(&self) -> Option<String> {
        let hw = self.hardware_id.as_deref()?;
        let rest = hw.strip_prefix("MONITOR_")?;
        let (model, _instance) = rest.split_once('_')?;
        if model.is_empty() {
            None
        } else {
            Some(format!("MONITOR_{model}_"))
        }
    }

    /// Human-friendly display label for tray menus and Settings dropdowns.
    pub fn display_label(&self) -> String {
        let pri = if self.is_primary { " [Primary]" } else { "" };
        format!(
            "{} ({}x{}){}",
            self.friendly_name,
            self.rc_monitor.width(),
            self.rc_monitor.height(),
            pri
        )
    }
}

/// Convert raw Win32 device names like `\\.\DISPLAY1` into `Display 1`.
pub fn clean_device_label(device_name: &str) -> String {
    let trimmed = device_name.trim();
    if trimmed.len() > 11 && trimmed[..11].eq_ignore_ascii_case(r"\\.\DISPLAY") {
        let rest = trimmed[11..].trim();
        if !rest.is_empty() {
            return format!("Display {rest}");
        }
    }
    trimmed.to_string()
}

fn sanitize_id_segment(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Normalize a Windows `DISPLAY_DEVICEW.DeviceID` string into a stable hardware monitor ID
/// (e.g. `MONITOR\GSM5B7F\{guid}\0005` -> `MONITOR_GSM5B7F_0005`).
pub fn normalize_monitor_hardware_id(raw_device_id: &str) -> Option<String> {
    let trimmed = raw_device_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('\\').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("MONITOR") {
        let model = sanitize_id_segment(parts[1]);
        let instance = sanitize_id_segment(parts[parts.len() - 1]);
        if !model.is_empty() && !instance.is_empty() {
            return Some(format!("MONITOR_{model}_{instance}"));
        }
    } else if parts.len() >= 2 && parts[0].eq_ignore_ascii_case("MONITOR") {
        let model = sanitize_id_segment(parts[1]);
        if !model.is_empty() {
            return Some(format!("MONITOR_{model}"));
        }
    }
    let joined: Vec<String> = parts
        .into_iter()
        .map(sanitize_id_segment)
        .filter(|p| !p.is_empty())
        .collect();
    if joined.is_empty() {
        None
    } else {
        Some(joined.join("_"))
    }
}

/// Query friendly monitor name and normalized PnP hardware ID from `EnumDisplayDevicesW`.
fn query_display_device_metadata(device_name: &str) -> (String, Option<String>) {
    let base = clean_device_label(device_name);
    let w_dev: Vec<u16> = device_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut dd = DISPLAY_DEVICEW::default();
    dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
    let ok = unsafe { EnumDisplayDevicesW(PCWSTR(w_dev.as_ptr()), 0, &mut dd, 0) };
    if ok.as_bool() {
        let str_len = dd
            .DeviceString
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(dd.DeviceString.len());
        let model = String::from_utf16_lossy(&dd.DeviceString[..str_len])
            .trim()
            .to_string();
        let friendly = if !model.is_empty()
            && !model.eq_ignore_ascii_case("Generic PnP Monitor")
            && !model.eq_ignore_ascii_case("Generic Non-PnP Monitor")
        {
            format!("{base} — {model}")
        } else {
            base
        };

        let id_len = dd
            .DeviceID
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(dd.DeviceID.len());
        let raw_id = String::from_utf16_lossy(&dd.DeviceID[..id_len]);
        let hardware_id = normalize_monitor_hardware_id(&raw_id);
        (friendly, hardware_id)
    } else {
        (base, None)
    }
}

/// Query a friendly monitor name (e.g. `Display 1 — LG ULTRAGEAR`), falling back to `Display 1`.
#[allow(dead_code)]
pub fn friendly_monitor_name(device_name: &str) -> String {
    query_display_device_metadata(device_name).0
}

fn query_monitor_info(hmonitor: HMONITOR) -> Option<MonitorInfo> {
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;

    let ok = unsafe { GetMonitorInfoW(hmonitor, &mut mi as *mut MONITORINFOEXW as *mut _) };
    if !ok.as_bool() {
        return None;
    }

    let len = mi
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(mi.szDevice.len());
    let device_name = String::from_utf16_lossy(&mi.szDevice[..len]);

    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    unsafe {
        if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            dpi_x = 96;
            dpi_y = 96;
        }
    }

    const MONITORINFOF_PRIMARY_FLAG: u32 = 1;
    let (friendly_name, hardware_id) = query_display_device_metadata(&device_name);
    Some(MonitorInfo {
        hmonitor: hmonitor.0 as isize,
        device_name,
        friendly_name,
        hardware_id,
        rc_monitor: Rect::from_win32(mi.monitorInfo.rcMonitor),
        rc_work: Rect::from_win32(mi.monitorInfo.rcWork),
        is_primary: (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY_FLAG) != 0,
        dpi_x,
        dpi_y,
    })
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let monitors = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
    if let Some(info) = query_monitor_info(hmonitor) {
        monitors.push(info);
    }
    BOOL(1)
}

/// Enumerate all active monitors with PerMonitorV2 physical pixel coordinates and work areas.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let ptr = &mut monitors as *mut Vec<MonitorInfo> as isize;
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor_proc),
            LPARAM(ptr),
        );
    }
    monitors
}

/// Resolve the monitor containing `(x, y)` (or nearest monitor if out of bounds).
pub fn monitor_from_point(x: i32, y: i32) -> Option<MonitorInfo> {
    let hmonitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if hmonitor.0 == std::ptr::null_mut::<c_void>() {
        return None;
    }
    query_monitor_info(hmonitor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };

    #[test]
    fn enumerates_at_least_one_monitor_with_valid_work_area() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let monitors = enumerate_monitors();
        assert!(!monitors.is_empty(), "expected at least one display monitor");
        for m in &monitors {
            assert!(m.rc_monitor.width() > 0);
            assert!(m.rc_monitor.height() > 0);
            assert!(m.rc_work.width() > 0);
            assert!(m.rc_work.height() > 0);
            assert!(!m.device_name.is_empty());
            assert!(!m.friendly_name.is_empty());
            assert!(m.profile_key().contains('x'));
        }
        assert_eq!(clean_device_label(r"\\.\DISPLAY1"), "Display 1");
        assert_eq!(clean_device_label(r"\\.\display2"), "Display 2");
        let primary = monitors.iter().find(|m| m.is_primary).unwrap_or(&monitors[0]);
        let found = monitor_from_point(primary.rc_work.left + 10, primary.rc_work.top + 10);
        assert!(found.is_some());
    }

    #[test]
    fn normalize_hardware_id_and_stable_profile_key() {
        assert_eq!(
            normalize_monitor_hardware_id(
                r"MONITOR\GSM5B7F\{4d36e96e-e325-11ce-bfc1-08002be10318}\0005"
            ).as_deref(),
            Some("MONITOR_GSM5B7F_0005")
        );
        assert_eq!(
            normalize_monitor_hardware_id(
                r"MONITOR\GSM5B7F\{4d36e96e-e325-11ce-bfc1-08002be10318}\0006"
            ).as_deref(),
            Some("MONITOR_GSM5B7F_0006")
        );
        assert_eq!(
            normalize_monitor_hardware_id(r"MONITOR\DELA123").as_deref(),
            Some("MONITOR_DELA123")
        );
        assert_eq!(normalize_monitor_hardware_id("   "), None);

        let mon1 = MonitorInfo {
            hmonitor: 1,
            device_name: r"\\.\DISPLAY1".to_string(),
            friendly_name: "Display 1".to_string(),
            hardware_id: Some("MONITOR_GSM5B7F_0005".to_string()),
            rc_monitor: Rect { left: 0, top: 0, right: 2560, bottom: 1440 },
            rc_work: Rect { left: 0, top: 0, right: 2560, bottom: 1400 },
            is_primary: true,
            dpi_x: 96,
            dpi_y: 96,
        };
        let mon16 = MonitorInfo {
            device_name: r"\\.\DISPLAY16".to_string(),
            ..mon1.clone()
        };
        assert_eq!(mon1.profile_key(), "MONITOR_GSM5B7F_0005_2560x1440");
        assert_eq!(mon1.profile_key(), mon16.profile_key());
        assert_eq!(mon16.legacy_profile_key(), r"\\.\DISPLAY16_2560x1440");
        assert_eq!(
            mon16.hardware_model_prefix().as_deref(),
            Some("MONITOR_GSM5B7F_")
        );
    }
}
