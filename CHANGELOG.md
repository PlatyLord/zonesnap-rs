# Changelog

All notable changes to ZoneSnap are documented in this file.

## [v1.7.1] - 2026-12-05

**Goal:** Keep custom monitor layouts persistent across Windows display renumbering (`DISPLAY1` → `DISPLAY16`, RDP, sleep/wake, or dock reconnects) with zero extra dependencies or runtime overhead.

### Fixed
- **Hardware-Stable Monitor Profile Keys:** Monitor profiles in `zones.json` now use each display's normalized PnP hardware ID from `EnumDisplayDevicesW` (e.g. `MONITOR_GSM5B7F_0005_2560x1440`), falling back to `<device_name>_<width>x<height>` only when Windows does not expose a hardware ID.
- **Automatic 3-Tier Profile Migration & Auto-Save:** When a monitor's key is missing, `Config::ensure_monitors` automatically migrates exact legacy `<device>_WxH` profiles, or inherits layouts and active selection from a disconnected profile matching the same hardware model prefix or resolution (preferring customized layouts over stock defaults). Migrated profiles are persisted immediately on startup and on live `WM_DISPLAYCHANGE` events while preserving malformed-JSON protection.

---

## [v1.7.0] - 2026-12-05

**Goal:** Harden Windows startup and process-launch security across all builds and introduce an opt-in hardened **Enterprise** binary target (`zonesnap-enterprise.exe` via `--features enterprise`) tailored for corporate code-signing and read-only deployment—with zero impact on runtime performance, idle RAM (~1–3 MB), or the single-folder portable ZoneSnap experience.

### Added
- **Hardened Enterprise Binary Target (`zonesnap-enterprise.exe`):** Compile a dedicated business-ready binary via `cargo build --release --locked --features enterprise --bin zonesnap-enterprise` that completely compiles out Administrator Task Scheduler startup, UAC elevation (`ShellExecuteExW("runas")`), `schtasks.exe` spawning, and `--startup-admin-*` CLI flags, labels itself `v1.7.0 (Enterprise)` in **About & Credits** (and PE file metadata), and keeps **Standard (Startup Folder)** available for standard users.
- **Predictable Per-User AppData Config (Enterprise Only):** When built with `--features enterprise`, `zonesnap-enterprise.exe` deterministically stores `zones.json` in `%APPDATA%\ZoneSnap\zones.json` (cached once per process) without probing or writing to the executable directory (e.g., `C:\Program Files\ZoneSnap\`). The default `zonesnap.exe` build continues to keep `zones.json` strictly beside `zonesnap.exe`.

### Security
- **Explicit `asInvoker` Application Manifest:** Embedded an explicit `requestedExecutionLevel level="asInvoker" uiAccess="false"` Windows application manifest via `build.rs` so Windows UAC and InfoSec scanners see that ZoneSnap never requests elevation at launch.
- **Eliminated Arbitrary Task-Path CLI Argument (`--startup-admin-enable`):** The elevated Task Scheduler helper in default `zonesnap.exe` builds now always resolves its own path via `std::env::current_exe()` instead of accepting an executable path from CLI arguments, strictly validates the target Windows user identifier (rejecting invalid explicit arguments), and preserves legal characters such as `'` and `&`.
- **Prevented System Binary Planting:** Resolved `schtasks.exe` strictly from `%SystemRoot%\System32` (`FOLDERID_System`) and `explorer.exe` strictly from `%SystemRoot%` (`FOLDERID_Windows`) instead of relying on bare executable names that search the portable application directory first.
- **Hardened Task Scheduler Temp XML Creation:** Admin Task XML imports in default `zonesnap.exe` builds now create unique, non-predictable filenames inside `%SystemRoot%\Temp` using `CREATE_NEW` (`create_new(true)`), eliminating predictable `%TEMP%` race and symlink-overwrite risks.
- **Hardened Release Workflow:** Updated [`.github/workflows/release.yml`](.github/workflows/release.yml) to enforce `--locked` builds/tests against `Cargo.lock`, run Enterprise test/compile verification (`cargo test --locked --features enterprise --bin zonesnap-enterprise` and `cargo check --release --locked --features enterprise --bin zonesnap-enterprise`), and pass `GITHUB_REF_NAME` / `GITHUB_REPOSITORY` via environment variables rather than inline PowerShell interpolation (continues publishing the standard `zonesnap.exe` release binary only).

### Documentation
- Added a collapsible **Enterprise & Business Deployment (Hardened Build)** guide in [README.md](README.md) covering how to compile, verify, and deploy `zonesnap-enterprise.exe` alongside its security benefits for corporate environments.

---

## [v1.6.0] - 2026-11-29

**Goal:** Polish the first-time and daily user experience across onboarding, tray controls, HiDPI overlay rendering, Dynamic Grid responsiveness, Visual Zone Editor ergonomics, and safety guards—while keeping idle RAM around ~1–3 MB and zero external dependencies.

### Added
- **First-Run Onboarding & Single-Instance Focus:** Automatically opens **Settings & Visual Zone Editor** on first launch when `zones.json` is created; launching `zonesnap.exe` again when already running focuses or opens Settings instead of exiting silently.
- **Tray Left-Click & Pause Toggle:** Single left-clicking the tray icon opens Settings, while right-clicking opens the context menu with a new **Pause ZoneSnap** toggle (bypasses mouse/keyboard hooks, unregisters hotkeys, suspends expanded resize borders, and updates the tray tooltip).
- **Keyboard `1`–`9` & `Enter` Zone Snapping:** When the overlay is opened with `Win + Alt + Z`, press `1`–`9` (top row or numpad) to snap immediately to Custom Zones 1–9, or `Enter` to confirm the highlighted selection.
- **Zone Editor Undo, Cursors & Selection Chips:** Added bounded `Ctrl + Z` undo (`25` snapshots) and a toolbar **Undo** button, directional resize/grab/crosshair hover cursors, `Delete`/`Backspace` removal for the selected zone, `[1] [2] ...` zone selector chips, and percentage (`0.0%–100.0%`) labels and numeric inputs.
- **Unsaved Changes Close Prompt:** Closing Settings with `X` while edits are unsaved now prompts to **Save & Close**, **Discard & Close**, or **Cancel**.
- **Running-App Picker & `.exe` Normalization:** Added an on-demand **Pick Running App...** dropdown, `Enter`-to-add, and automatic `.exe` suffix normalization under **Excluded Applications**.
- **Friendly Monitor Names:** Tray menus and Settings now display clean monitor labels (e.g. `Display 1 — <Model>`) while keeping `zones.json` profile keys 100% backwards-compatible.
- **Hotkey Conflict & Malformed Config Alerts:** Warns via tray balloon when Windows rejects a global hotkey registration or when `zones.json` has invalid JSON (with a Settings warning banner and explicit overwrite confirmation before replacing a malformed file).

### Performance
- **Faster Dynamic Grid Sweeps:** Added dirty-rectangle DIB restoration (`restore_rect_from_base`), partial DWM surface uploads via `UpdateLayeredWindowIndirect` (`prcDirty`), a zero-allocation `render()` early-out check, and a single-`OpenProcess` combined exclusion + UIPI elevation check.

### Fixed & Changed
- **Click-and-Drag Dynamic Grid (`Win + Alt + Z`):** Opening Dynamic Grid via hotkey now previews the cell under your cursor and lets you click-and-drag to span any rectangle (or single-click for one cell) instead of locking the anchor on open.
- **Smooth Standard-Drag Unsnap:** Restores pre-snap window dimensions as soon as a standard title-bar drag starts rather than jumping on mouse release.
- **HiDPI Overlay Scaling & Trigger Badge Cleanup:** Scaled overlay fonts, pills, strokes, gaps, and the shared-border merge threshold by monitor DPI (`dpi_x / 96.0`), added dark backing pills behind standard zone numbers for contrast, and removed the redundant center badge on Custom Trigger zones.
- **UIPI Elevation Guard & Hotkey Safety:** Elevated windows are cleanly ignored on `Alt+Drag`, `Alt+Resize`, and `Win+Alt+Z` when running as Standard; modifier-less global hotkeys are disallowed and duplicate bindings show a warning.
- **UI & Copy Polish:** Replaced the missing `●` footer glyph with a painted indicator dot, aligned the **Grab Padding** slider (`4`–`32` px) with documentation, interpolated the active `move_resize_modifier` into the Drag-to-Top checkbox label, and avoided corner-tag overlap with zone pills.

---

## [v1.5.0] - 2026-11-29

**Goal:** Add per-app granular exclusion modes so you can block `Alt`/mouse gestures in specific apps (like creative tools) while still snapping them by their title bar, with zero added memory overhead.

### Added
- **Per-App Exclusion Modes (`Block All` vs. `Allow Title-Bar Snap`):** Under **Appearance & Behavior → Excluded Applications**, each excluded app can now be set to **Block All** (completely hands-off—best for fullscreen games and Remote Desktop) or **Allow Title-Bar Snap** (blocks in-window `Alt`/mouse-button Move & Resize gestures and expanded resize borders while keeping title-bar drag + Right-Click snapping and the overlay hotkey working).
- **Backwards-Compatible `zones.json` Rules:** Existing string entries like `"mstsc.exe"` continue to load as `Block All`; partial rules save cleanly as `{ "exe": "app.exe", "mode": "allow_titlebar_snap" }`.

---

## [v1.4.1] - 2026-11-29

**Goal:** Fix stuck `Shift` zone-merging when remapping the overlay hotkey to `Shift`, harden modifier state tracking across remapped hotkeys, and make `2×2` nearest-corner resizing the toggleable default.

### Changed
- **Default `2×2` Nearest-Corner Resize with Toggleable `3×3` Preference:** `Move/Resize + Right-Drag` now defaults to **Nearest Corner (`2×2`)** resizing, while holding the alternate resize modifier (default `Shift`) switches to **Edge & Corner (`3×3`)**. Added a **Default Right-Drag Resize** toggle under **Shortcuts & Modifiers** (`hotkeys.resize_corner_default` in `zones.json`, default `true`) and made all modifier labels and the live shortcuts reference table adapt dynamically.

### Fixed
- **Stuck `Shift` Zone-Merge on Remapped Hotkeys:** Opening the zone overlay via a hotkey containing `Shift` (or handing off from a `Shift`-based Move drag) no longer latches `Shift` merge mode on launch. Once `Shift` is released, pressing `Shift` fresh while the overlay is open still merges zones normally.
- **Modifier Key-Up & Pre-Held Sync:** Fixed the low-level keyboard hook's `WM_KEYUP` detection for Left/Right `Shift`, `Ctrl`, `Alt`, and `Win` pairs, synced modifier states on drag/overlay entry (preventing stuck `Ctrl` monitor-lock when held before dragging or false locks from hotkey key-repeat), and avoided immediately locking the cursor if Move/Resize and Monitor-Lock share the same key.

---

## [v1.4.0] - 2026-11-28

**Goal:** Add opt-in Windows startup support (Standard or Administrator), make the Visual Zone Editor clearer and easier to use on launch, and rewrite the README in plain English.

### Added
- **3-Way Start with Windows (Opt-In):** Added an **Off / Standard (Startup Folder) / Administrator (Task Scheduler)** toggle under **Appearance & Behavior**. Standard mode creates `ZoneSnap.lnk` in `shell:startup` with zero Registry writes and includes an **Open Startup Folder** button; Administrator mode registers a `HighestAvailable` logon task (with 72-hour and laptop battery limits disabled) so ZoneSnap can also snap Admin windows with no UAC popup at login. State is read live from Windows (not stored in `zones.json`) and shows a warning with a one-click **Update to Current Location** button if you move `zonesnap.exe`.
- **Quick Config Folder Button:** Added a vector folder icon button right beside the `Config:` line in the Settings footer to open Windows Explorer directly to `zones.json`.
- **Distinct Zone Colors, Highlighted Dimensions & Corner Coordinates:** Overlapping unselected zones now use distinct theme-matched colors, the selected zone's dimensions pill is highlighted on top, unselected trigger pads are muted in the background, and live `(X1, Y1)` / `(X2, Y2)` coordinate tags appear at the corners of whichever shape you're editing.

### Changed
- **Larger Default Settings Window & Clearer Button Hierarchy:** Enlarged the default Settings window to `1060 × 800` (clamped safely to smaller screens), centered the Zone Editor and Dynamic Grid canvases, moved Presets onto their own row, and gave **`+ Add Zone`**, **`+ Add Layout`**, and **Delete** buttons distinct visual hierarchy.
- **Plain-English README & Updated Screenshots:** Simplified [README.md](README.md) into everyday language, moved technical/configuration details into collapsible sections, and refreshed the `docs/` screenshots.

### Fixed
- **Close Settings When Exiting From Tray:** Clicking **Exit** in the system tray now automatically closes any open Settings & Zone Editor window instead of leaving it running.
- **Stable Zone Editor Canvas Size:** Clicking a Custom Trigger Area pad no longer shifts the canvas height under your cursor.

---

## [v1.3.0] - 2026-11-27

**Goal:** Eliminate pixel-hunting on thin Windows 11 DWM borders by adding opt-in outward-expanded resize hit-boxes and optional floating circular grab handles around the active foreground window—with zero idle CPU or memory overhead when disabled.

### Added
- **Expanded Resize Borders (Phase 1):** Opt-in outward resize hit-ring around the active foreground window (`edge_resize.enabled`, default `false`), supporting configurable outward padding (`grab_padding_px`, `4`–`32` px), a corners-only mode (`corners_only`), native directional resize cursors, and smooth resize reuse via ZoneSnap's existing `AltResize` session (no extra window-moving path).
- **Optional Visual Grab Handles (Phase 2):** Floating circular layered GDI grab handle (`edge_resize.show_handles`) that appears when hovering an eligible outer edge or corner, with configurable diameter (`handle_size_px`, `12`–`36` px) and customizable RGB/hex color (`handle_color`).
- **Low-Overhead Architecture:** Zero WinEvent hooks, zero GDI handle allocation, and an immediate lock-free atomic bailout in the low-level mouse hook when disabled; when enabled, uses `SetWinEventHook` + integer bounding-ring math (`O(1)` per `WM_MOUSEMOVE`) plus UIPI/elevation checks and occlusion guards so neighboring windows stay interactive.
- **Settings Editor Integration:** Added the **Expanded Resize Borders & Grab Handles** section to the **Appearance** tab (including a hex color picker and **Match Overlay Colors** sync).

### Documentation
- Updated [README.md](README.md) (`Why ZoneSnap?`, `How ZoneSnap Compares`, `Highlights & Workflow Notes`, `Configuration (zones.json)`, and release badge) to highlight the opt-in Expanded Resize Borders & Grab Handles feature.

## [v1.2.1] - 2026-11-27

**Goal:** Make active window snapping, dragging, and resizing noticeably snappier and smoother—matching or beating AltSnap under load—while keeping idle memory under ~2 MB and eliminating resize artifacts.

### Performance
- **SIMD-Optimized Release Profile:** Switched `[profile.release]` to `opt-level = 3` (enabling LLVM SIMD auto-vectorization for faster 1440p/4K overlay blending while keeping the single-file `.exe` around ~4 MB and ~1.5 MB idle RAM).
- **Zero-Stall Mouse Hook:** Raised the `zonesnap-hook` thread priority to `THREAD_PRIORITY_HIGHEST` and removed `OpenProcess` / `QueryFullProcessImageNameW` from normal Windows left- and right-clicks in `WH_MOUSE_LL`.
- **Cached Daemon State:** Cached the active `MonitorInfo` list, window `can_maximize` state, and `zones.json` path in `DaemonState`, eliminating per-move syscalls and synchronous disk `stat` calls when opening the overlay.
- **Reusable Overlay Text Scratch:** Cached the GDI scratch DC, 32-bit DIB section, and `HFONT`s (`TextScratch`) across overlay badge draws (released cleanly on the 10s idle eviction timer).

### Fixed
- **Smoother, Artifact-Free Resizing:** Queried each window's real `WM_GETMINMAXINFO` minimum track size (`30 ms` non-blocking timeout) to stop Left/Top-edge jitter when shrinking apps past their minimum dimensions, added `IsHungAppWindow` safety guards, and added an `8 ms` (~120 Hz) resize ceiling with a 1-shot flush timer (`TIMER_RESIZE_FLUSH`) plus `RightUp` final settle while keeping synchronous back-pressure so slower apps like File Explorer never build up laggy queues.

### Added
- **About & Credits Avatar:** Embedded a compact `10 KB` circular author avatar (`assets/avatar.bin`) loaded lazily in the **About & Credits** tab.

---

## [v1.2.0] - 2026-11-26

### Added
- **Configurable Trigger Pad Colors & Opacity:** Added `trigger_color` and `trigger_opacity` to `OverlayStyle` (`zones.json` and **Appearance & Behavior → Overlay & Editor Colors**) so decoupled trigger/launchpad pads can be themed in both the Zone Editor and live overlay.
- **Full Theme Color Matching:** **Match Overlay Colors** now updates Zone Fill, Zone Border, and Trigger Pad colors together across all 10 built-in themes.
- **Live Color Swatch Icons:** Replaced hardcoded "(Blue)" / "(Amber)" labels in the Zone Editor with live color swatch icons beside **Snap Output**, **Trigger Pad**, and the coordinate controls.

### Changed
- **Zone Editor Readability Overhaul:** Rebuilt the Custom Zones and Dynamic Grid canvas rendering for crisp contrast across all light and dark themes—added subtle 4×4 alignment guides, distinct selected vs. unselected fills, high-contrast rounded label pills with anti-collision placement, luminance-aware `Trigger N` badges, and topmost resize handles.
- **Documentation:** Updated `docs/` screenshots to match the refreshed editor theming and documented `trigger_color` / `trigger_opacity` in `README.md`.

---

## [v1.1.0] - 2026-11-26

### Added
- **Mouse-Button Move & Resize Modifier:** `move_resize_modifier` can now be mapped to `Mouse Back`, `Mouse Forward`, or `Middle Click` in **Shortcuts & Modifiers** (and `zones.json`) for one-handed mouse-only Move (`+ Left-Drag`), Resize (`+ Right-Drag`), Drag-to-Top Maximize, and Zone Overlay hand-off (`+ Left-Drag + Right-Click`). Quick taps without dragging pass through normally on release.

### Changed
- **Documentation:** Revamped and streamlined `README.md` with app icon hero banner, screenshots, visual feature comparison table, and hero screenshot wallpaper attribution.

---

## [v1.0.0] - 2026-11-26

### Added
- **10 Built-In GUI Themes:** Added `Dark`, `Light`, `Catppuccin Mocha`, `Catppuccin Macchiato`, `Catppuccin Frappé`, `Catppuccin Latte`, `Nord`, `Tokyo Night`, `Gruvbox Dark`, and `Solarized Light`, plus a **Match Overlay Colors** action.
- **Idle Overlay Memory Eviction:** Automatically frees full-screen overlay surfaces after 10 seconds of idle time to keep idle memory footprint around ~1–3 MB.
- **Public Release Metadata:** Added GPL-3.0 `LICENSE` and repository metadata.

### Fixed
- Fixed GUI text scale slider/numeric input behavior and centered the **About & Credits** tab layout.

---

## [v0.1.4] - 2026-11-26

### Added
- **Custom Trigger Areas:** Decouple a custom zone's drop target (`trigger`, amber) from its final snap rectangle (`bounds`, blue) so overlapping center/side layouts remain easy to target.
- **Center Focus + Sides Preset:** Added preset in the Visual Zone Editor showcasing decoupled trigger pads.
- **DPI-Friendly GUI Scaling:** Added Settings Window Text Scale (`85%–175%` and `Ctrl +`/`-`/`0`).

---

## [v0.1.3] - 2026-11-26

### Added
- **Expanded Shortcuts Reference:** Added a live 14-row **Complete Controls & Shortcuts Reference** table in **Shortcuts & Modifiers**.
- **About & Credits Tab:** Added **About & Credits** tab and license documentation.

---

## [v0.1.2] - 2026-11-26

### Added
- **Embedded `.exe` Icon Resource:** Generated and embedded multi-resolution Windows icon resources via `build.rs`.
- **Drag-to-Top Maximize:** Dragging a window to the top edge of any monitor during Move shows a Maximize preview and maximizes on release (`drag_top_maximize`).

---

## [v0.1.1] - 2026-11-26

### Added
- **Nearest-Corner Resize Modifier:** Added `corner_resize_modifier` (default `Shift`, i.e. `Alt + Shift + Right-Drag`) to force 2×2 quadrant corner resizing regardless of cursor start position.

### Fixed
- Resolved system tray context menu crash and optimized overlay rendering.

---

## [v0.1.0] - 2026-11-26

### Added
- **Initial Portable Release:** Single-binary Rust Windows 10/11 window manager (`zonesnap.exe`) with `PerMonitorV2` DPI awareness and portable `zones.json` storage beside the executable.
- **Two Snapping Modes:** **Dynamic Grid** (`2×2`–`24×16` anchor-to-cursor spanning) and **Custom Zones** (normalized rectangles with `Shift` multi-zone merge and `±16px` shared-border merge), triggered via Title Bar Drag + `Right-Click` or `Win + Alt + Z`.
- **Alt Move/Resize & Monitor-Lock:** `Alt + Left-Drag` to move from anywhere, `Alt + Right-Drag` for 3×3 edge/corner resize, `Ctrl` cursor clamping (`ClipCursor`), scroll-wheel layout cycling with toast indicator, and `excluded_apps` process blacklist.
- **DWM Flush Snapping & Unsnap Restore:** `DWMWA_EXTENDED_FRAME_BOUNDS` border compensation (including mixed-DPI second-pass verification) and automatic pre-snap window size restoration on unsnap.
- **Visual Zone Editor & System Tray:** `egui` layout/settings editor (`Win + Alt + E`) with multi-monitor layout copy/duplicate, tray layout submenu, and automated GitHub Release workflow.
