use crate::hotkeys::HotkeySpec;
use crate::monitor::MonitorInfo;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq)]
pub struct CustomZone {
    pub bounds: [f32; 4],
    pub trigger: Option<[f32; 4]>,
}

impl CustomZone {
    pub fn simple(bounds: [f32; 4]) -> Self {
        Self {
            bounds,
            trigger: None,
        }
    }

    pub fn with_trigger(bounds: [f32; 4], trigger: [f32; 4]) -> Self {
        Self {
            bounds,
            trigger: Some(trigger),
        }
    }

    pub fn effective_trigger(&self) -> [f32; 4] {
        self.trigger.unwrap_or(self.bounds)
    }

    pub fn has_custom_trigger(&self) -> bool {
        self.trigger.is_some()
    }
}

impl Serialize for CustomZone {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Detailed<'a> {
            bounds: &'a [f32; 4],
            trigger: &'a [f32; 4],
        }
        match &self.trigger {
            Some(tr) => Detailed {
                bounds: &self.bounds,
                trigger: tr,
            }
            .serialize(serializer),
            None => self.bounds.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for CustomZone {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Simple([f32; 4]),
            Detailed {
                bounds: [f32; 4],
                #[serde(default)]
                trigger: Option<[f32; 4]>,
            },
        }
        match Repr::deserialize(deserializer)? {
            Repr::Simple(bounds) => Ok(Self::simple(bounds)),
            Repr::Detailed { bounds, trigger } => Ok(Self { bounds, trigger }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayoutMode {
    DynamicGrid { cols: u32, rows: u32 },
    CustomZones { zones: Vec<CustomZone> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    pub name: String,
    pub mode: LayoutMode,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GuiTheme {
    #[default]
    Dark,
    Light,
    CatppuccinMocha,
    CatppuccinMacchiato,
    CatppuccinFrappe,
    CatppuccinLatte,
    Nord,
    TokyoNight,
    GruvboxDark,
    SolarizedLight,
}

impl GuiTheme {
    pub const ALL: &'static [GuiTheme] = &[
        GuiTheme::Dark,
        GuiTheme::Light,
        GuiTheme::CatppuccinMocha,
        GuiTheme::CatppuccinMacchiato,
        GuiTheme::CatppuccinFrappe,
        GuiTheme::CatppuccinLatte,
        GuiTheme::Nord,
        GuiTheme::TokyoNight,
        GuiTheme::GruvboxDark,
        GuiTheme::SolarizedLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GuiTheme::Dark => "Dark (Default)",
            GuiTheme::Light => "Light",
            GuiTheme::CatppuccinMocha => "Catppuccin Mocha (Dark)",
            GuiTheme::CatppuccinMacchiato => "Catppuccin Macchiato (Dark)",
            GuiTheme::CatppuccinFrappe => "Catppuccin Frappé (Dark)",
            GuiTheme::CatppuccinLatte => "Catppuccin Latte (Light)",
            GuiTheme::Nord => "Nord (Dark)",
            GuiTheme::TokyoNight => "Tokyo Night (Dark)",
            GuiTheme::GruvboxDark => "Gruvbox Dark",
            GuiTheme::SolarizedLight => "Solarized Light",
        }
    }

    pub fn is_light(self) -> bool {
        matches!(
            self,
            Self::Light | Self::CatppuccinLatte | Self::SolarizedLight
        )
    }

    pub fn recommended_overlay_colors(self) -> ([u8; 3], [u8; 3], [u8; 3]) {
        match self {
            GuiTheme::Dark => ([56, 189, 248], [56, 189, 248], [245, 158, 11]),
            GuiTheme::Light => ([2, 132, 199], [2, 132, 199], [217, 119, 6]),
            GuiTheme::CatppuccinMocha => ([203, 166, 247], [180, 190, 254], [250, 179, 135]),
            GuiTheme::CatppuccinMacchiato => ([198, 160, 246], [138, 173, 244], [245, 169, 127]),
            GuiTheme::CatppuccinFrappe => ([202, 158, 230], [140, 170, 238], [239, 159, 118]),
            GuiTheme::CatppuccinLatte => ([136, 57, 239], [30, 102, 245], [254, 100, 11]),
            GuiTheme::Nord => ([136, 192, 208], [129, 161, 193], [208, 135, 112]),
            GuiTheme::TokyoNight => ([122, 162, 247], [187, 154, 247], [255, 158, 100]),
            GuiTheme::GruvboxDark => ([131, 165, 152], [142, 192, 124], [254, 128, 25]),
            GuiTheme::SolarizedLight => ([38, 139, 210], [42, 161, 152], [203, 75, 22]),
        }
    }
}

fn default_gui_scale() -> f32 {
    1.0
}

fn default_trigger_color() -> [u8; 3] {
    [245, 158, 11]
}

fn default_trigger_opacity() -> f32 {
    0.25
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OverlayStyle {
    pub highlight_color: [u8; 3],
    pub highlight_opacity: f32,
    pub border_color: [u8; 3],
    pub zone_bg_opacity: f32,
    #[serde(default = "default_trigger_color")]
    pub trigger_color: [u8; 3],
    #[serde(default = "default_trigger_opacity")]
    pub trigger_opacity: f32,
    #[serde(default = "default_gui_scale")]
    pub gui_scale: f32,
    #[serde(default)]
    pub gui_theme: GuiTheme,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            highlight_color: [56, 189, 248],
            highlight_opacity: 0.35,
            border_color: [56, 189, 248],
            zone_bg_opacity: 0.14,
            trigger_color: default_trigger_color(),
            trigger_opacity: default_trigger_opacity(),
            gui_scale: 1.0,
            gui_theme: GuiTheme::default(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionMode {
    #[default]
    BlockAll,
    AllowTitlebarSnap,
}

impl ExclusionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::BlockAll => "Block All",
            Self::AllowTitlebarSnap => "Allow Title-Bar Snap",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludedAppRule {
    pub exe: String,
    pub mode: ExclusionMode,
}

impl ExcludedAppRule {
    pub fn block_all(exe: impl Into<String>) -> Self {
        Self {
            exe: exe.into(),
            mode: ExclusionMode::BlockAll,
        }
    }

    #[cfg(test)]
    pub fn allow_titlebar_snap(exe: impl Into<String>) -> Self {
        Self {
            exe: exe.into(),
            mode: ExclusionMode::AllowTitlebarSnap,
        }
    }
}

impl Serialize for ExcludedAppRule {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Detailed<'a> {
            exe: &'a str,
            mode: ExclusionMode,
        }
        match self.mode {
            ExclusionMode::BlockAll => self.exe.serialize(serializer),
            ExclusionMode::AllowTitlebarSnap => Detailed {
                exe: &self.exe,
                mode: self.mode,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ExcludedAppRule {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Legacy(String),
            Detailed {
                exe: String,
                #[serde(default)]
                mode: ExclusionMode,
            },
        }
        match Repr::deserialize(deserializer)? {
            Repr::Legacy(exe) => Ok(Self::block_all(exe)),
            Repr::Detailed { exe, mode } => Ok(Self { exe, mode }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BehaviorConfig {
    pub restore_on_unsnap: bool,
    #[serde(default = "default_true")]
    pub drag_top_maximize: bool,
    pub excluded_apps: Vec<ExcludedAppRule>,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            restore_on_unsnap: true,
            drag_top_maximize: true,
            excluded_apps: vec![
                ExcludedAppRule::block_all("mstsc.exe"),
                ExcludedAppRule::block_all("vmconnect.exe"),
            ],
        }
    }
}

fn default_edge_handle_color() -> [u8; 3] {
    [56, 189, 248]
}

fn default_grab_padding() -> u32 {
    10
}

fn default_handle_size() -> u32 {
    20
}

/// Parse `"#RRGGBB"` or `"RRGGBB"` hex strings into `[r, g, b]`.
pub fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let hex = s.trim().strip_prefix('#').unwrap_or_else(|| s.trim());
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Format `[r, g, b]` as uppercase `"#RRGGBB"`.
pub fn format_hex_rgb(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn deserialize_rgb_or_hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; 3], D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ColorRepr {
        Rgb([u8; 3]),
        Hex(String),
    }
    match ColorRepr::deserialize(deserializer)? {
        ColorRepr::Rgb(rgb) => Ok(rgb),
        ColorRepr::Hex(s) => parse_hex_rgb(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid hex color '{s}'"))),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EdgeResizeConfig {
    pub enabled: bool,
    #[serde(default = "default_grab_padding")]
    pub grab_padding_px: u32,
    pub corners_only: bool,
    #[serde(default = "default_true")]
    pub show_handles: bool,
    #[serde(default = "default_handle_size")]
    pub handle_size_px: u32,
    #[serde(
        default = "default_edge_handle_color",
        deserialize_with = "deserialize_rgb_or_hex"
    )]
    pub handle_color: [u8; 3],
}

impl Default for EdgeResizeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            grab_padding_px: default_grab_padding(),
            corners_only: false,
            show_handles: true,
            handle_size_px: default_handle_size(),
            handle_color: default_edge_handle_color(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HotkeysConfig {
    pub activate_overlay: HotkeySpec,
    pub open_settings: HotkeySpec,
    pub move_resize_modifier: String,
    pub monitor_lock_modifier: String,
    #[serde(default = "default_corner_resize_modifier")]
    pub corner_resize_modifier: String,
    #[serde(default = "default_true")]
    pub resize_corner_default: bool,
}

fn default_corner_resize_modifier() -> String {
    "Shift".to_string()
}

impl Default for HotkeysConfig {
    fn default() -> Self {
        Self {
            activate_overlay: HotkeySpec {
                modifiers: vec!["Win".to_string(), "Alt".to_string()],
                key: "Z".to_string(),
            },
            open_settings: HotkeySpec {
                modifiers: vec!["Win".to_string(), "Alt".to_string()],
                key: "E".to_string(),
            },
            move_resize_modifier: "Alt".to_string(),
            monitor_lock_modifier: "Ctrl".to_string(),
            corner_resize_modifier: default_corner_resize_modifier(),
            resize_corner_default: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MonitorProfile {
    pub device_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware_id: Option<String>,
    pub width: i32,
    pub height: i32,
    pub active_layout_index: usize,
    pub layouts: Vec<Layout>,
}

impl Default for MonitorProfile {
    fn default() -> Self {
        Self {
            device_name: "DISPLAY".to_string(),
            hardware_id: None,
            width: 1920,
            height: 1080,
            active_layout_index: 0,
            layouts: default_layouts(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub appearance: OverlayStyle,
    pub behavior: BehaviorConfig,
    pub hotkeys: HotkeysConfig,
    #[serde(default)]
    pub edge_resize: EdgeResizeConfig,
    pub monitors: BTreeMap<String, MonitorProfile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            appearance: OverlayStyle::default(),
            behavior: BehaviorConfig::default(),
            hotkeys: HotkeysConfig::default(),
            edge_resize: EdgeResizeConfig::default(),
            monitors: BTreeMap::new(),
        }
    }
}

pub fn default_layouts() -> Vec<Layout> {
    vec![
        Layout {
            name: "Dynamic Grid (12x6)".to_string(),
            mode: LayoutMode::DynamicGrid { cols: 12, rows: 6 },
        },
        Layout {
            name: "Columns (3-Up)".to_string(),
            mode: LayoutMode::CustomZones {
                zones: vec![
                    CustomZone::simple([0.0, 0.0, 1.0 / 3.0, 1.0]),
                    CustomZone::simple([1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0]),
                    CustomZone::simple([2.0 / 3.0, 0.0, 1.0, 1.0]),
                ],
            },
        },
        Layout {
            name: "Focus + Stack".to_string(),
            mode: LayoutMode::CustomZones {
                zones: vec![
                    CustomZone::simple([0.0, 0.0, 0.65, 1.0]),
                    CustomZone::simple([0.65, 0.0, 1.0, 0.5]),
                    CustomZone::simple([0.65, 0.5, 1.0, 1.0]),
                ],
            },
        },
    ]
}

/// Strictly resolve `zones.json` in the exact directory of the running executable.
#[cfg(not(feature = "enterprise"))]
pub fn config_path() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "executable has no parent dir"))?;
    Ok(dir.join("zones.json"))
}

#[cfg(feature = "enterprise")]
fn resolve_enterprise_config_path(appdata_dir: Option<&Path>) -> io::Result<PathBuf> {
    appdata_dir
        .map(|appdata| appdata.join("ZoneSnap").join("zones.json"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not resolve Roaming AppData directory",
            )
        })
}

/// Resolve `zones.json` deterministically to `%APPDATA%\ZoneSnap\zones.json`
/// for Enterprise deployments (cached once per process for zero runtime overhead).
#[cfg(feature = "enterprise")]
pub fn config_path() -> io::Result<PathBuf> {
    static CACHED_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    if let Some(p) = CACHED_PATH.get() {
        return Ok(p.clone());
    }
    let appdata = crate::startup::roaming_appdata_dir();
    let resolved = resolve_enterprise_config_path(appdata.as_deref())?;
    let _ = CACHED_PATH.set(resolved.clone());
    Ok(resolved)
}

/// Return the last-modified timestamp of `zones.json` if accessible.
pub fn config_modified_time() -> Option<SystemTime> {
    let path = config_path().ok()?;
    std::fs::metadata(path).ok()?.modified().ok()
}

#[derive(Debug, Clone)]
pub struct ConfigLoadResult {
    pub config: Config,
    pub parse_error: Option<String>,
    pub created_new: bool,
}

impl Config {
    fn select_fallback_profile_key<'a>(
        monitors: &'a BTreeMap<String, MonitorProfile>,
        active_keys: &HashSet<String>,
        active_legacy_keys: &HashSet<String>,
        used_fallback_keys: &HashSet<String>,
        width: i32,
        height: i32,
        model_prefix: Option<&str>,
        stock_defaults: &[Layout],
    ) -> Option<String> {
        monitors
            .iter()
            .filter(|(ck, cp)| {
                if active_keys.contains(*ck)
                    || active_legacy_keys.contains(*ck)
                    || used_fallback_keys.contains(*ck)
                    || cp.width != width
                    || cp.height != height
                    || cp.layouts.is_empty()
                {
                    return false;
                }
                match model_prefix {
                    Some(prefix) => {
                        ck.starts_with(prefix)
                            || cp
                                .hardware_id
                                .as_deref()
                                .is_some_and(|id| id.starts_with(prefix))
                    }
                    None => true,
                }
            })
            .max_by(|(ka, pa), (kb, pb)| {
                let cust_a = pa.layouts != stock_defaults || pa.active_layout_index != 0;
                let cust_b = pb.layouts != stock_defaults || pb.active_layout_index != 0;
                (cust_a, pa.layouts.len(), ka.as_str()).cmp(&(
                    cust_b,
                    pb.layouts.len(),
                    kb.as_str(),
                ))
            })
            .map(|(k, _)| k.clone())
    }

    pub fn ensure_monitors(&mut self, monitors: &[MonitorInfo]) -> bool {
        let mut changed = false;
        let active_keys: HashSet<String> = monitors.iter().map(|m| m.profile_key()).collect();
        let active_legacy_keys: HashSet<String> =
            monitors.iter().map(|m| m.legacy_profile_key()).collect();
        let mut used_fallback_keys: HashSet<String> = HashSet::new();
        let stock_defaults = default_layouts();

        for m in monitors {
            let key = m.profile_key();
            let legacy_key = m.legacy_profile_key();
            let w = m.rc_monitor.width();
            let h = m.rc_monitor.height();

            if let Some(prof) = self.monitors.get_mut(&key) {
                if prof.layouts.is_empty() {
                    prof.layouts = default_layouts();
                    prof.active_layout_index = 0;
                    changed = true;
                } else if prof.active_layout_index >= prof.layouts.len() {
                    prof.active_layout_index = 0;
                    changed = true;
                }
                if prof.device_name != m.device_name {
                    prof.device_name = m.device_name.clone();
                    changed = true;
                }
                if prof.hardware_id.is_none() && m.hardware_id.is_some() {
                    prof.hardware_id = m.hardware_id.clone();
                    changed = true;
                }
                continue;
            }

            // Priority 1: Migrate exact legacy device-name profile (<device>_WxH -> hardware key).
            if legacy_key != key {
                if let Some(mut prof) = self.monitors.remove(&legacy_key) {
                    if prof.layouts.is_empty() {
                        prof.layouts = default_layouts();
                        prof.active_layout_index = 0;
                    } else if prof.active_layout_index >= prof.layouts.len() {
                        prof.active_layout_index = 0;
                    }
                    prof.device_name = m.device_name.clone();
                    prof.hardware_id = m.hardware_id.clone();
                    prof.width = w;
                    prof.height = h;
                    self.monitors.insert(key, prof);
                    changed = true;
                    continue;
                }
            }

            // Priority 2: Inherit from disconnected profile sharing hardware model prefix + resolution.
            let model_match = m.hardware_model_prefix().and_then(|prefix| {
                Self::select_fallback_profile_key(
                    &self.monitors,
                    &active_keys,
                    &active_legacy_keys,
                    &used_fallback_keys,
                    w,
                    h,
                    Some(&prefix),
                    &stock_defaults,
                )
            });

            // Priority 3: Inherit from disconnected profile with identical resolution (WxH).
            let fallback_key = model_match.or_else(|| {
                Self::select_fallback_profile_key(
                    &self.monitors,
                    &active_keys,
                    &active_legacy_keys,
                    &used_fallback_keys,
                    w,
                    h,
                    None,
                    &stock_defaults,
                )
            });

            if let Some(src_key) = fallback_key {
                if let Some(src_prof) = self.monitors.get(&src_key).cloned() {
                    let active_idx = if src_prof.active_layout_index < src_prof.layouts.len() {
                        src_prof.active_layout_index
                    } else {
                        0
                    };
                    self.monitors.insert(
                        key,
                        MonitorProfile {
                            device_name: m.device_name.clone(),
                            hardware_id: m.hardware_id.clone(),
                            width: w,
                            height: h,
                            active_layout_index: active_idx,
                            layouts: src_prof.layouts,
                        },
                    );
                    used_fallback_keys.insert(src_key);
                    changed = true;
                    continue;
                }
            }

            // Priority 4: Brand-new monitor.
            self.monitors.insert(
                key,
                MonitorProfile {
                    device_name: m.device_name.clone(),
                    hardware_id: m.hardware_id.clone(),
                    width: w,
                    height: h,
                    active_layout_index: 0,
                    layouts: default_layouts(),
                },
            );
            changed = true;
        }
        changed
    }

    pub fn load_with_status(monitors: &[MonitorInfo]) -> ConfigLoadResult {
        match config_path() {
            Ok(path) => Self::load_with_status_at(&path, monitors),
            Err(e) => {
                let mut config = Self::default();
                config.ensure_monitors(monitors);
                ConfigLoadResult {
                    config,
                    parse_error: Some(format!("Could not resolve config path: {e}")),
                    created_new: false,
                }
            }
        }
    }

    pub fn load_with_status_at(path: &Path, monitors: &[MonitorInfo]) -> ConfigLoadResult {
        if path.exists() {
            match std::fs::read_to_string(path) {
                Ok(raw) => match serde_json::from_str::<Config>(&raw) {
                    Ok(mut config) => {
                        if config.ensure_monitors(monitors) {
                            let _ = config.save_at(path);
                        }
                        return ConfigLoadResult {
                            config,
                            parse_error: None,
                            created_new: false,
                        };
                    }
                    Err(e) => {
                        let mut config = Self::default();
                        config.ensure_monitors(monitors);
                        return ConfigLoadResult {
                            config,
                            parse_error: Some(format!("Invalid JSON in zones.json: {e}")),
                            created_new: false,
                        };
                    }
                },
                Err(e) => {
                    let mut config = Self::default();
                    config.ensure_monitors(monitors);
                    return ConfigLoadResult {
                        config,
                        parse_error: Some(format!("Could not read zones.json: {e}")),
                        created_new: false,
                    };
                }
            }
        }

        let mut config = Self::default();
        config.ensure_monitors(monitors);
        let _ = config.save_at(path);
        ConfigLoadResult {
            config,
            parse_error: None,
            created_new: true,
        }
    }

    #[cfg(test)]
    pub fn load_or_create_at(path: &Path, monitors: &[MonitorInfo]) -> Self {
        Self::load_with_status_at(path, monitors).config
    }

    pub fn save(&self) -> io::Result<()> {
        let path = config_path()?;
        self.save_at(&path)
    }

    pub fn save_at(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        let write_tmp = (|| -> io::Result<()> {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&tmp, path)
        })();
        if write_tmp.is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);

        let mut file = std::fs::File::create(path)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()
    }

    pub fn excluded_map(&self) -> HashMap<String, ExclusionMode> {
        let mut map = HashMap::with_capacity(self.behavior.excluded_apps.len());
        for rule in &self.behavior.excluded_apps {
            let exe = rule.exe.trim().to_ascii_lowercase();
            if !exe.is_empty() {
                map.insert(exe, rule.mode);
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Rect;

    fn sample_monitor() -> MonitorInfo {
        MonitorInfo {
            hmonitor: 1,
            device_name: r"\\.\DISPLAY1".to_string(),
            friendly_name: "Display 1".to_string(),
            hardware_id: None,
            rc_monitor: Rect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            rc_work: Rect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1400,
            },
            is_primary: true,
            dpi_x: 96,
            dpi_y: 96,
        }
    }

    #[test]
    fn config_round_trip_and_missing_field_defaults() {
        let dir = std::env::temp_dir().join(format!(
            "zonesnap_cfg_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("zones.json");
        let _ = std::fs::remove_file(&path);

        let monitors = vec![sample_monitor()];
        let cfg = Config::load_or_create_at(&path, &monitors);
        assert!(path.exists());
        assert!(cfg.monitors.contains_key(r"\\.\DISPLAY1_2560x1440"));
        assert_eq!(
            cfg.excluded_map(),
            HashMap::from([
                ("mstsc.exe".to_string(), ExclusionMode::BlockAll),
                ("vmconnect.exe".to_string(), ExclusionMode::BlockAll),
            ])
        );

        let reloaded = Config::load_or_create_at(&path, &monitors);
        assert_eq!(cfg, reloaded);

        // Partial JSON should gracefully populate defaults
        std::fs::write(&path, r#"{"version":1}"#).unwrap();
        let partial = Config::load_or_create_at(&path, &monitors);
        assert!(partial.behavior.restore_on_unsnap);
        assert_eq!(partial.appearance.gui_theme, GuiTheme::Dark);
        assert_eq!(partial.appearance.trigger_color, [245, 158, 11]);
        assert!((partial.appearance.trigger_opacity - 0.25).abs() < 0.001);
        assert!(!partial.edge_resize.enabled);
        assert_eq!(partial.edge_resize.grab_padding_px, 10);
        assert!(partial.edge_resize.show_handles);
        assert_eq!(partial.edge_resize.handle_size_px, 20);
        assert_eq!(partial.edge_resize.handle_color, [56, 189, 248]);
        assert_eq!(partial.hotkeys.move_resize_modifier, "Alt");
        assert!(partial.hotkeys.resize_corner_default);
        assert!(partial.monitors.contains_key(r"\\.\DISPLAY1_2560x1440"));

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn config_overwrite_preserves_all_edited_settings() {
        let dir = std::env::temp_dir().join(format!(
            "zonesnap_overwrite_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("zones.json");
        let _ = std::fs::remove_file(&path);

        let monitors = vec![sample_monitor()];
        let mut cfg = Config::load_or_create_at(&path, &monitors);
        let key = monitors[0].profile_key();

        let prof = cfg.monitors.get_mut(&key).unwrap();
        prof.active_layout_index = 1;
        prof.layouts[0].mode = LayoutMode::DynamicGrid { cols: 8, rows: 4 };
        prof.layouts[1].mode = LayoutMode::CustomZones {
            zones: vec![
                CustomZone::simple([0.0, 0.0, 0.4, 1.0]),
                CustomZone::with_trigger([0.15, 0.0, 0.85, 1.0], [0.42, 0.25, 0.58, 0.75]),
            ],
        };

        cfg.appearance.highlight_color = [255, 100, 50];
        cfg.appearance.highlight_opacity = 0.6;
        cfg.appearance.border_color = [10, 200, 120];
        cfg.appearance.zone_bg_opacity = 0.25;
        cfg.appearance.trigger_color = [180, 90, 240];
        cfg.appearance.trigger_opacity = 0.45;
        cfg.appearance.gui_scale = 1.25;
        cfg.appearance.gui_theme = GuiTheme::CatppuccinMocha;
        cfg.behavior.restore_on_unsnap = false;
        cfg.behavior.drag_top_maximize = false;
        cfg.behavior.excluded_apps = vec![
            ExcludedAppRule::block_all("notepad.exe"),
            ExcludedAppRule::allow_titlebar_snap("blender.exe"),
        ];
        cfg.hotkeys.activate_overlay = HotkeySpec {
            modifiers: vec!["Ctrl".to_string(), "Alt".to_string()],
            key: "Q".to_string(),
        };
        cfg.hotkeys.move_resize_modifier = "Mouse Back".to_string();
        cfg.hotkeys.monitor_lock_modifier = "Shift".to_string();
        cfg.hotkeys.corner_resize_modifier = "Win".to_string();
        cfg.hotkeys.resize_corner_default = false;
        cfg.edge_resize.enabled = true;
        cfg.edge_resize.grab_padding_px = 14;
        cfg.edge_resize.corners_only = true;
        cfg.edge_resize.show_handles = false;
        cfg.edge_resize.handle_size_px = 26;
        cfg.edge_resize.handle_color = [250, 189, 47];

        cfg.save_at(&path).expect("save edited config");
        let reloaded = Config::load_or_create_at(&path, &monitors);
        assert_eq!(cfg, reloaded);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn custom_zone_legacy_array_and_trigger_deserialize() {
        let json = r#"[
            [0.0, 0.0, 0.5, 1.0],
            { "bounds": [0.15, 0.0, 0.85, 1.0], "trigger": [0.42, 0.25, 0.58, 0.75] }
        ]"#;
        let parsed: Vec<CustomZone> = serde_json::from_str(json).expect("deserialize mixed zones");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], CustomZone::simple([0.0, 0.0, 0.5, 1.0]));
        assert_eq!(
            parsed[1],
            CustomZone::with_trigger([0.15, 0.0, 0.85, 1.0], [0.42, 0.25, 0.58, 0.75])
        );
    }

    #[test]
    fn edge_resize_hex_color_parses_and_deserializes() {
        assert_eq!(parse_hex_rgb("#38bdf8"), Some([56, 189, 248]));
        assert_eq!(parse_hex_rgb("  FF8800 "), Some([255, 136, 0]));
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert_eq!(parse_hex_rgb("zzzzzz"), None);
        assert_eq!(format_hex_rgb([56, 189, 248]), "#38BDF8");

        let json = r##"{"enabled":true,"grab_padding_px":12,"handle_color":"#A6E3A1"}"##;
        let er: EdgeResizeConfig = serde_json::from_str(json).expect("deserialize hex handle_color");
        assert!(er.enabled);
        assert_eq!(er.grab_padding_px, 12);
        assert_eq!(er.handle_color, [166, 227, 161]);
    }

    #[test]
    fn excluded_apps_legacy_strings_and_modes_round_trip() {
        let json = r#"[
            "mstsc.exe",
            { "exe": "blender.exe", "mode": "allow_titlebar_snap" },
            { "exe": "game.exe" }
        ]"#;
        let parsed: Vec<ExcludedAppRule> =
            serde_json::from_str(json).expect("deserialize mixed excluded_apps");
        assert_eq!(
            parsed,
            vec![
                ExcludedAppRule::block_all("mstsc.exe"),
                ExcludedAppRule::allow_titlebar_snap("blender.exe"),
                ExcludedAppRule::block_all("game.exe"),
            ]
        );
        let serialized = serde_json::to_string(&parsed).expect("serialize excluded_apps");
        assert!(serialized.contains(r#""mstsc.exe""#));
        assert!(serialized.contains(r#""allow_titlebar_snap""#));
        let round_trip: Vec<ExcludedAppRule> = serde_json::from_str(&serialized).unwrap();
        assert_eq!(parsed, round_trip);
    }

    #[test]
    fn load_with_status_reports_created_new_and_malformed_json_without_overwriting() {
        let dir = std::env::temp_dir().join(format!(
            "zonesnap_status_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("zones.json");
        let _ = std::fs::remove_file(&path);

        let monitors = vec![sample_monitor()];
        let first = Config::load_with_status_at(&path, &monitors);
        assert!(first.created_new);
        assert!(first.parse_error.is_none());
        assert!(path.exists());

        let second = Config::load_with_status_at(&path, &monitors);
        assert!(!second.created_new);
        assert!(second.parse_error.is_none());

        let broken = "{ not valid json !!!";
        std::fs::write(&path, broken).unwrap();
        let failed = Config::load_with_status_at(&path, &monitors);
        assert!(!failed.created_new);
        assert!(failed.parse_error.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn ensure_monitors_migrates_legacy_key_and_inherits_fallbacks() {
        let custom_layout = Layout {
            name: "Split + Central Focus".to_string(),
            mode: LayoutMode::CustomZones {
                zones: vec![CustomZone::simple([0.15, 0.0, 0.85, 1.0])],
            },
        };

        // Priority 1: Exact legacy key migration (<device>_WxH -> hardware key)
        let mut cfg1 = Config::default();
        let mut legacy_layouts = default_layouts();
        legacy_layouts.push(custom_layout.clone());
        cfg1.monitors.insert(
            r"\\.\DISPLAY16_2560x1440".to_string(),
            MonitorProfile {
                device_name: r"\\.\DISPLAY16".to_string(),
                hardware_id: None,
                width: 2560,
                height: 1440,
                active_layout_index: 3,
                layouts: legacy_layouts.clone(),
            },
        );
        let mon_hw = MonitorInfo {
            device_name: r"\\.\DISPLAY16".to_string(),
            hardware_id: Some("MONITOR_GSM5B7F_0005".to_string()),
            ..sample_monitor()
        };
        assert!(cfg1.ensure_monitors(&[mon_hw]));
        assert!(!cfg1.monitors.contains_key(r"\\.\DISPLAY16_2560x1440"));
        let migrated = cfg1
            .monitors
            .get("MONITOR_GSM5B7F_0005_2560x1440")
            .expect("migrated hardware profile");
        assert_eq!(migrated.active_layout_index, 3);
        assert_eq!(migrated.layouts, legacy_layouts);
        assert_eq!(migrated.hardware_id.as_deref(), Some("MONITOR_GSM5B7F_0005"));

        // Priority 2: Same hardware model prefix + resolution (e.g. \0005 -> \0008)
        let mut cfg2 = Config::default();
        cfg2.monitors.insert(
            "MONITOR_GSM5B7F_0005_2560x1440".to_string(),
            MonitorProfile {
                device_name: r"\\.\DISPLAY1".to_string(),
                hardware_id: Some("MONITOR_GSM5B7F_0005".to_string()),
                width: 2560,
                height: 1440,
                active_layout_index: 3,
                layouts: legacy_layouts.clone(),
            },
        );
        let mon_reinstalled = MonitorInfo {
            device_name: r"\\.\DISPLAY16".to_string(),
            hardware_id: Some("MONITOR_GSM5B7F_0008".to_string()),
            ..sample_monitor()
        };
        assert!(cfg2.ensure_monitors(&[mon_reinstalled]));
        let inherited = cfg2
            .monitors
            .get("MONITOR_GSM5B7F_0008_2560x1440")
            .expect("model-prefix inherited profile");
        assert_eq!(inherited.active_layout_index, 3);
        assert_eq!(inherited.layouts, legacy_layouts);
        assert!(cfg2.monitors.contains_key("MONITOR_GSM5B7F_0005_2560x1440"));

        // Priority 3: Disconnected same-resolution fallback prefers customized over stock defaults
        let mut cfg3 = Config::default();
        cfg3.monitors.insert(
            r"\\.\DISPLAY9_2560x1440".to_string(),
            MonitorProfile {
                device_name: r"\\.\DISPLAY9".to_string(),
                hardware_id: None,
                width: 2560,
                height: 1440,
                active_layout_index: 0,
                layouts: default_layouts(),
            },
        );
        cfg3.monitors.insert(
            r"\\.\DISPLAY1_2560x1440".to_string(),
            MonitorProfile {
                device_name: r"\\.\DISPLAY1".to_string(),
                hardware_id: None,
                width: 2560,
                height: 1440,
                active_layout_index: 3,
                layouts: legacy_layouts.clone(),
            },
        );
        let mon_virtual_renumbered = MonitorInfo {
            device_name: r"\\.\DISPLAY16".to_string(),
            hardware_id: None,
            ..sample_monitor()
        };
        assert!(cfg3.ensure_monitors(&[mon_virtual_renumbered]));
        let res_inherited = cfg3
            .monitors
            .get(r"\\.\DISPLAY16_2560x1440")
            .expect("resolution fallback profile");
        assert_eq!(res_inherited.active_layout_index, 3);
        assert_eq!(res_inherited.layouts, legacy_layouts);
    }

    #[cfg(feature = "enterprise")]
    #[test]
    fn enterprise_config_path_uses_roaming_appdata() {
        let appdata = Path::new(r"C:\Users\Alice\AppData\Roaming");
        assert_eq!(
            resolve_enterprise_config_path(Some(appdata)).expect("appdata path"),
            PathBuf::from(r"C:\Users\Alice\AppData\Roaming\ZoneSnap\zones.json")
        );
        assert!(resolve_enterprise_config_path(None).is_err());
    }
}
