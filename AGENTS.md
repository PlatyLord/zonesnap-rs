# ZoneSnap (`zonesnap-rs`) — Project & AI Agent Guide

> Point any AI coding agent to this file for full context on ZoneSnap's goals, design ethos, architecture, security boundaries, and build/release rules.

---

## 1. What ZoneSnap Is & Why It Exists

**ZoneSnap** (`v1.7.1`, GPL-3.0-only) is a lightweight, single-binary Windows 10 & 11 window snapper and window manager written in Rust.

- **Origin & dual purpose:** Originally created as a minimal, auditable window utility safe enough for corporate IT/InfoSec review and locked-down work PCs; it also serves as a fast, portable replacement for PowerToys FancyZones at home.
- **Author:** Tom (`PlatyLord`) — co-built with AI assistance.
- **Maintenance stance:** Released as-is under GPL-3.0 without active long-term maintenance overhead. Keep code self-contained, dependency-light, and straightforward to audit.

---

## 2. Core Ethos & Non-Negotiable Principles

Every change must protect these pillars:

1. **Tiny idle footprint (~1–3 MB RAM) & snappy responsiveness:**
   - Zero external DLLs or installers (statically links MSVC CRT via `.cargo/config.toml` and uses `#![windows_subsystem = "windows"]`).
   - Do **not** add features that bloat idle memory, spawn background polling loops, or introduce perceptible input latency.
2. **Zero-overhead opt-in features:**
   - Disabled features must cost nothing at runtime (for example, when `edge_resize.enabled` is `false`, ZoneSnap registers zero `SetWinEventHook` listeners, allocates zero GDI handles, and exits via a single atomic check).
3. **Two clean build targets & naming rules:**
   - **Default: `ZoneSnap` (`target\release\zonesnap.exe`)**
     - Do **not** label or refer to the default build as "Home" in docs, code, or filenames.
     - Strictly portable single-folder experience (`zones.json` always sits beside `zonesnap.exe`).
     - Includes opt-in 3-way **Start with Windows** (`Off`, `Standard (Startup Folder)`, `Administrator (Task Scheduler)`).
   - **Enterprise: `ZoneSnap Enterprise` (`target\release\zonesnap-enterprise.exe`, built with `--features enterprise --bin zonesnap-enterprise`)**
     - Built from source by IT/organizations using `--locked`; **GitHub Releases publishes `zonesnap.exe` only**, while CI verifies that the Enterprise target compiles and passes all tests.
     - Completely compiles out Administrator Task Scheduler startup, UAC elevation (`ShellExecuteExW("runas")`), `schtasks.exe` execution, and `--startup-admin-*` CLI flags.
     - Deterministically stores config in `%APPDATA%\ZoneSnap\zones.json` (cached once via `OnceLock`) and **never writes or probes** the executable directory (safe for read-only `C:\Program Files\ZoneSnap\` installs).
     - Keeps `Standard (Startup Folder)` (`shell:startup`) available for standard users.
4. **Zero-residue & safe configuration:**
   - Startup integration is strictly opt-in, defaults to `Off`, and reads live state from Windows rather than storing it in `zones.json`.
   - If `zonesnap.exe` is moved while startup is enabled, Settings warns the user and offers a one-click **Update to Current Location** action.
   - Malformed `zones.json` files must never be silently overwritten (show a tray warning and require explicit confirmation in Settings).

---

## 3. Security, Privacy & InfoSec Guarantees

Keep these invariants intact so `zonesnap-enterprise.exe` (and `zonesnap.exe`) remains straightforward for SOC/InfoSec approval:

- **Zero network / telemetry / auto-update code:** No sockets, HTTP clients, or background connections.
- **Zero Windows Registry calls or writes:** Note that `"Win32_System_Registry"` in `Cargo.toml` is only present because `windows` `0.58.0` gates `ShellExecuteExW` / `SHELLEXECUTEINFOW` (`hkeyClass`) behind it for the default build; ZoneSnap makes zero Registry calls.
- **Explicit `asInvoker` manifest:** `build.rs` embeds `<requestedExecutionLevel level="asInvoker" uiAccess="false"/>` in all builds.
- **Non-logging keyboard hook:** `WH_KEYBOARD_LL` in `src/hook.rs` passes all idle typing straight through to `CallNextHookEx` and never logs, buffers, or translates keystrokes.
- **Minimal process access:** `OpenProcess` is strictly limited to `PROCESS_QUERY_LIMITED_INFORMATION` in `src/window_ops.rs` for app exclusion checks and UIPI elevation checks.
- **No binary planting:** System binaries (`explorer.exe`, `schtasks.exe`) are resolved strictly via `SHGetKnownFolderPath` (`FOLDERID_Windows` / `FOLDERID_System`) in `src/startup.rs`.
- **Hardened elevated Task Scheduler helper (default build only):** `--startup-admin-enable` resolves its own executable via `std::env::current_exe()` (never accepts an arbitrary path via CLI), validates the Windows user ID (preserving legal `'` and `&` while rejecting path/XML delimiters and exiting `1` on invalid explicit args), and writes temporary task XMLs with unique `create_new(true)` filenames inside `%SystemRoot%\Temp`.

---

## 4. Collaboration Rules for AI Agents

- **Own the Rust toolchain:** The author is not a Rust developer—manage Cargo config, dependencies, compilation, warnings, and test verification autonomously.
- **Be honest, not a yes-man:** Push back when a requested change would hurt idle RAM, hook responsiveness, simplicity, or maintainability, and lay out the trade-offs plainly before implementing.
- **Documentation tone:**
  - Keep user-facing sections of `README.md` concise, natural (not AI-sounding), and accessible at roughly a **Year 11 reading level**.
  - Place deep technical internals, JSON schema details, and Enterprise IT/InfoSec deployment instructions inside collapsible `<details>` blocks.
- **Git & release discipline:**
  - Make clear, iterative commits.
  - **Never create or push a release tag (`vX.Y.Z`) until the user has locally tested the built binary and explicitly approved publishing.**

---

## 5. Architecture & Module Map

| File / Path | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, single-instance mutex (`Local\ZoneSnap_Daemon_Mutex`), CLI flags (`--settings`, `--startup-admin-*`), daemon message loop, orchestration of hooks, overlay, tray, and `WM_DISPLAYCHANGE`. |
| `src/hook.rs` | Dedicated `THREAD_PRIORITY_HIGHEST` thread running `WH_MOUSE_LL` and `WH_KEYBOARD_LL` hooks, gesture state machine (`Alt`/mouse-button move & resize, titlebar + Right-Click overlay, Shift/Ctrl tracking). |
| `src/hotkeys.rs` | Global `RegisterHotKey` / `UnregisterHotKey` management (`Win+Alt+Z`, `Win+Alt+E`), key/modifier parsers, and conflict detection. |
| `src/overlay.rs` | Layered GDI overlay window (`UpdateLayeredWindowIndirect` partial dirty-rect rendering, Dynamic Grid & Custom Zones with Custom Trigger pads, shared-border & `Shift` merging, 10-second idle buffer eviction). |
| `src/window_ops.rs` | Win32 window moving/resizing, `WM_GETMINMAXINFO` + `IsHungAppWindow` safety guards, second-pass `DWMWA_EXTENDED_FRAME_BOUNDS` flush border compensation, restore-on-unsnap, single-`OpenProcess` UIPI + exclusion checks. |
| `src/edge_resize.rs` | Opt-in expanded outward resize borders and floating circular grab handles via `SetWinEventHook` + occlusion guards (zero hooks/GDI when disabled). |
| `src/monitor.rs` | `EnumDisplayMonitors` + `EnumDisplayDevicesW` metadata, PerMonitorV2 DPI & work areas, friendly monitor names, and normalized PnP hardware monitor IDs (`MONITOR_<MODEL>_<INSTANCE>`). |
| `src/config.rs` | `zones.json` schema, atomic save, malformed-JSON protection, default vs Enterprise `config_path()`, and 3-tier monitor profile migration/fallback inheritance. |
| `src/gui.rs` | Separate `--settings` subprocess built with `eframe`/`egui` (Visual Zone Editor, Dynamic Grid editor, Shortcuts, 10 themes, DPI/UI scaling, startup controls, app exclusion picker, About tab). |
| `src/tray.rs` | System tray icon (`Shell_NotifyIconW`), dynamic per-monitor layout submenu, **Pause ZoneSnap**, **Open Settings**, **Reload**, and **Exit**. |
| `src/startup.rs` | Live Windows startup detection and management (`shell:startup` `.lnk` via COM `IShellLinkW`, plus hardened Task Scheduler XML + UAC helper in default builds). |
| `src/icon.rs` | Embedded procedural app icon and About author avatar bitmap data. |
| `build.rs` | Compiles Windows icon, PE `ProductName`/`FileDescription` (profile-aware), and explicit `asInvoker` manifest via `winresource`. |
| `.cargo/config.toml` | Statically links the MSVC CRT (`+crt-static`) on `x86_64-pc-windows-msvc`. |
| `.github/workflows/release.yml` | Runs `--locked` tests for both default and Enterprise targets, builds `zonesnap.exe`, extracts notes from `CHANGELOG.md`, and publishes GitHub Releases on `v*` tags. |

---

## 6. Key Engineering Invariants (Do Not Regress)

- **Subprocess Settings GUI:** Settings runs in `zonesnap.exe --settings` so closing Settings frees all `egui`/GPU memory; quitting from the tray also terminates an open Settings window.
- **10s idle buffer eviction:** `overlay.release_idle_buffers()` frees full-screen layered GDI bitmaps and cached text scratch surfaces after 10s idle so background RAM returns to ~1–3 MB.
- **Persistent monitor profiles across Windows display renumbering:** Windows periodically renumbers displays (e.g. `DISPLAY1` → `DISPLAY16` after RDP, sleep, or dock reconnects). Profiles in `zones.json` are keyed by `<hardware_id>_<width>x<height>` when PnP `DeviceID` is available, with automatic migration from legacy `<device_name>_<width>x<height>` keys and fallback inheritance by hardware model prefix or resolution—persisted immediately on startup and `WM_DISPLAYCHANGE`.
- **Trigger-modifier isolation:** Rebinding the overlay hotkey to include `Shift` must not accidentally trigger `Shift` zone-merging (`src/main.rs` / `src/hook.rs`).
- **Shared single-instance mutex caveat:** Both `zonesnap.exe` and `zonesnap-enterprise.exe` use `Local\ZoneSnap_Daemon_Mutex`; launching one while the other is already running in the tray focuses the running daemon's Settings window.

---

## 7. Build, Test & Release Commands

Always use `--locked` so builds and tests strictly follow `Cargo.lock`.

```powershell
# Run unit tests (default build)
cargo test --locked

# Run unit tests (Enterprise build)
cargo test --locked --features enterprise --bin zonesnap-enterprise

# Build standard portable release binary -> target\release\zonesnap.exe
cargo build --release --locked

# Build hardened Enterprise release binary -> target\release\zonesnap-enterprise.exe
cargo build --release --locked --features enterprise --bin zonesnap-enterprise
```

### Release Checklist
1. Update `version` in `Cargo.toml` and the `zonesnap` entry in `Cargo.lock` so `--locked` stays valid.
2. Update the release badge/examples in `README.md` and add a `## [vX.Y.Z] - YYYY-MM-DD` section at the top of `CHANGELOG.md`.
3. Run both `--locked` test suites and build/smoke-test the local release binary(ies).
4. Commit and push `main`, then create and push tag `vX.Y.Z` (only after user sign-off) to trigger `.github/workflows/release.yml`.
