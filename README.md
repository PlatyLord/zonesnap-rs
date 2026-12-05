<div align="center">
  <img src="docs/icon.png" alt="ZoneSnap Icon" width="112" height="112" />
  <h1>ZoneSnap</h1>
  <p>
    <strong>A lightweight, portable window snapper and window manager for Windows 10 &amp; 11 — built in Rust.</strong>
  </p>

  <p>
    <a href="https://github.com/PlatyLord/zonesnap-rs/releases">
      <img src="https://img.shields.io/badge/release-v1.7.1-38bdf8?style=flat-square" alt="Release v1.7.1" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-GPL--3.0-a6e3a1?style=flat-square" alt="License GPL-3.0" />
    </a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0284c7?style=flat-square" alt="Windows 10 and 11" />
    <img src="https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square" alt="Built with Rust" />
    <img src="https://img.shields.io/badge/idle%20RAM-~1--3%20MB-cba6f7?style=flat-square" alt="Idle RAM ~1-3 MB" />
  </p>

  <p>
    <a href="#why-zonesnap">Why ZoneSnap?</a> &middot;
    <a href="#how-zonesnap-compares">Compare</a> &middot;
    <a href="#screenshots">Screenshots</a> &middot;
    <a href="#quick-start">Quick Start</a> &middot;
    <a href="#controls--shortcuts">Controls</a> &middot;
    <a href="#troubleshooting--faq">FAQ</a> &middot;
    <a href="#technical-details--configuration">Technical &amp; Config</a> &middot;
    <a href="CHANGELOG.md">Changelog</a>
  </p>

  <br />

  <img src="docs/zonesnap-hero.png" alt="ZoneSnap Overlay with Custom Trigger Areas" width="100%" />
  <p>
    <em>Drop a window onto one of the smaller amber <strong>Custom Trigger Areas</strong> to snap it into a larger overlapping zone.</em>
  </p>
</div>

> **Note, Status & License:** Built with AI assistance (Antigravity) and released as-is under the [GNU General Public License v3.0 (GPL-3.0)](LICENSE). This project is not actively maintained—forks and community improvements are welcome, as long as derivative works stay open source under GPL-3.0.

---

## Why ZoneSnap?

Windows already has basic window snapping, and tools like PowerToys FancyZones add custom layouts. ZoneSnap keeps things simple, portable, and fast:

- **One file, no install:** Drop `zonesnap.exe` (~4 MB) into any folder or onto a USB stick. All settings stay in a single `zones.json` file beside it, and Windows startup stays off unless you choose it.
- **Tiny memory footprint:** Uses around 1–3 MB of RAM in the background—light enough that you never notice it running.
- **Two ways to snap:** Stretch a window across cells on a **Dynamic Grid**, or build reusable **Custom Zones** with smaller drop pads (`Trigger` areas), `Shift` / border merging, and `1`–`9` keyboard snapping.
- **Move and resize from anywhere:** Hold `Alt` and left-drag anywhere inside a window to move it, or right-drag to resize from the nearest corner (or switch to edge/corner resizing in Settings). You can also swap `Alt` for `Mouse Back`, `Forward`, or `Middle Click` to do everything one-handed.
- **Clean multi-monitor alignment:** Windows snap flush edge-to-edge without the invisible Windows 10/11 border gaps, even across monitors with different zoom levels. Hold `Ctrl` while dragging to keep your mouse on one screen, and pull a snapped window away to restore its previous size.
- **Optional wider resize borders:** Turn on **Expanded Resize Borders** to widen the hard-to-grab edges of your active window, with optional floating circular handles (zero overhead when off).
- **Visual editor & quick tray controls:** Left-click the tray icon for the visual editor (with percentage coordinates, `Ctrl + Z` undo, shortcut settings, and 10 themes), or right-click to switch layouts per monitor or **Pause ZoneSnap** anytime.

---

## How ZoneSnap Compares

| Feature                                            | ZoneSnap | PowerToys FancyZones | WindowGrid | AltSnap | Windows 11 Snap |
| -------------------------------------------------- | :------: | :------------------: | :--------: | :-----: | :-------------: |
| **Single portable `.exe` (no install)**            |    ✅    |          ❌          |     ✅     |   ✅    |    Built-in     |
| **Idle RAM**                                       | ~1–3 MB  |     ~100–300+ MB     |  ~5–15 MB  | ~2–5 MB |   OS built-in   |
| **Custom Zones**                                   |    ✅    |          ✅          |     ❌     | Partial |  Fixed presets  |
| **Drag-to-Span Grid**                              |    ✅    |          ❌          |     ✅     |   ❌    |       ❌        |
| **Separate Drop Target & Snap Size**               |    ✅    |          ❌          |     ❌     |   ❌    |       ❌        |
| **Move & Resize Anywhere (`Alt` or Mouse Button)** |    ✅    |          ❌          |     ❌     |   ✅    |       ❌        |
| **Wider Resize Borders & Grab Handles (optional)** |    ✅    |          ❌          |     ❌     |   ❌    |       ❌        |
| **Scroll-Wheel Layout Cycling**                    |    ✅    |          ❌          |     ❌     |   ❌    |       ❌        |
| **Lock Cursor to One Monitor (`Ctrl`)**            |    ✅    |          ❌          |     ❌     |   ❌    |       ❌        |
| **Open Source & Free**                             | GPL-3.0  |         MIT          |   Closed   | GPL-3.0 |   Proprietary   |

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/zonesnap-editor-multipanel.png" alt="Custom Zones and Custom Trigger Area Editor" width="100%" /><br />
      <strong>Custom Zones &amp; Trigger Area Editor</strong><br />
      <sub>Draw color-coded zones with percentage coordinates, undo, and optional drop pads.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/zonesnap-editor-grid.png" alt="Dynamic Grid Editor" width="100%" /><br />
      <strong>Dynamic Grid Editor</strong><br />
      <sub>Set up per-monitor grids from 2&times;2 up to 24&times;16 with a live preview.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/zonesnap-shortcuts-and-modifiers.png" alt="Shortcuts and Modifiers Reference" width="100%" /><br />
      <strong>Shortcuts &amp; Modifiers</strong><br />
      <sub>Change hotkeys and drag keys alongside a built-in cheat sheet.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/zonessnap-behaviour.png" alt="Appearance, Themes, Scaling and Behavior" width="100%" /><br />
      <strong>Themes, Scaling &amp; Behavior</strong><br />
      <sub>Pick from 10 themes, set up Start with Windows, tweak overlay colors, and scale text size.</sub>
    </td>
  </tr>
</table>

---

## Quick Start

1. **Download:** Grab `zonesnap.exe` from [Releases](https://github.com/PlatyLord/zonesnap-rs/releases) (see [CHANGELOG.md](CHANGELOG.md) for what's new).
2. **Run it anywhere:** Put `zonesnap.exe` in any folder (or on a USB drive) and double-click it. On first launch it creates `zones.json` in the same folder and opens **Settings & Visual Zone Editor** automatically; after that, it runs quietly in your system tray (and double-clicking `zonesnap.exe` again simply focuses Settings).
3. **Start snapping:**
   - Drag any window's title bar and tap **Right-Click** (while still holding Left-Click) to show the zone overlay, move over a zone, and let go of **Left-Click** to snap.
   - Or press **`Win + Alt + Z`** to open the overlay for your current window, then click/drag across Dynamic Grid cells, click a Custom Zone, or press **`1`–`9`** / **`Enter`**.

> **Tip:** **Left-click** the tray icon anytime to open **Settings & Zone Editor**, or **right-click** it to switch layouts per monitor, **Pause ZoneSnap**, reload `zones.json`, or exit.

---

## Controls & Shortcuts

| Action                              | Default Input                              | Notes                                                                           |
| ----------------------------------- | ------------------------------------------ | ------------------------------------------------------------------------------- |
| **Show Overlay While Dragging**     | Drag title bar + tap `Right-Click`         | Release `Left-Click` to snap (won't pop up the right-click menu)                |
| **Move Window Anywhere**            | `Alt + Left-Drag`                          | Swap `Alt` for `Ctrl`, `Shift`, `Win`, or `Mouse Back`/`Forward`/`Middle Click` |
| **Drag-to-Top Maximize**            | `Alt + Left-Drag` to top edge              | Shows a Maximize preview; release `Left-Click` to maximize                      |
| **Switch Move to Zone Snapping**    | Tap `Right-Click` during `Alt + Left-Drag` | Opens the zone overlay mid-drag                                                 |
| **Resize from Nearest Corner**      | `Alt + Right-Drag`                         | Resizes from whichever corner is closest (can be switched to 3×3 edge/corner default in Settings) |
| **Resize from Nearest Edge/Corner** | `Alt + Shift + Right-Drag`                 | Switches to single-edge or corner resize (`Shift` can be changed or flipped with the default)     |
| **Lock Cursor to Active Monitor**   | Hold `Ctrl` while dragging                 | Stops your mouse from slipping onto another screen                              |
| **Switch Layouts on Monitor**       | `Mouse Wheel` (overlay open)               | Cycles layouts live with a small on-screen label                                |
| **Merge Custom Zones**              | Hold `Shift` or hover a shared border      | Combines zones into one larger area                                             |
| **Cancel Overlay**                  | `Esc` or a 2nd `Right-Click`               | Closes the overlay without moving the window                                    |
| **Keyboard Overlay Trigger**        | `Win + Alt + Z`                            | Click/drag across Grid cells, click a Custom Zone, or press `1`–`9` / `Enter`   |
| **Open Settings & Zone Editor**     | `Win + Alt + E` or Tray Left-Click         | Opens the visual editor and settings window                                     |
| **Pause / Resume ZoneSnap**         | `Tray Right-Click → Pause ZoneSnap`        | Temporarily disables all hooks and hotkeys without closing ZoneSnap             |
| **Save in Settings Editor**         | `Ctrl + S` or **Save & Apply**             | Saves `zones.json` and applies changes immediately (`Ctrl + Z` undoes layout edits) |

<details>
<summary><strong>More Tips &amp; Feature Details</strong></summary>

- **One-handed mouse controls:** In **Shortcuts & Modifiers**, change `move_resize_modifier` to `Mouse Back`, `Mouse Forward`, or `Middle Click` so you can hold a mouse button instead of `Alt` to move, resize, maximize at the top edge, or trigger zones. Quick clicks without dragging still work normally.
- **Wider resize borders & grab handles:** Turn on **Expanded Resize Borders** under **Appearance & Behavior** to add a wider invisible grab ring around your active window (or corners only), plus an optional floating circular handle with custom size and color.
- **Custom Trigger Areas & zone merging:** In Custom Zones mode, give a zone a smaller **Trigger** drop pad separate from its full snap area—great for placing a small Center Focus pad over side columns. Hover near a shared border (`16px`, scaled by monitor zoom) to auto-merge neighbouring zones, or hold `Shift` across multiple zones.
- **Dynamic Grid, keyboard snap & scroll cycling:** When triggered mid-drag, Dynamic Grid (`2×2` to `24×16`, default `12×6`) anchors at your pointer and stretches to where you drop. When opened with `Win + Alt + Z`, hover to preview any cell and **click-and-drag** to span cells (or single-click for one cell)—and in Custom Zones mode, press **`1`–`9`** or **`Enter`**. Scroll the mouse wheel while the overlay is open to cycle layouts on that monitor.
- **Start with Windows (Opt-In):** Under **Appearance & Behavior**, choose **Off** (default), **Standard (Startup Folder)** (`shell:startup`), or **Administrator (Task Scheduler)** (starts elevated at login with no UAC popup so you can snap Admin windows too). If you later move `zonesnap.exe`, Settings warns you and offers a one-click **Update to Current Location** button.
- **Visual editor & themes:** Manage layouts per monitor using friendly display names (Add, Duplicate, Copy to Monitor, Presets, Split V/H, zone selector chips, `Delete` key, `Ctrl + Z` undo, percentage coordinates, and an unsaved-changes close check), pick from **10 themes** (`Dark`, `Light`, `Catppuccin Mocha/Macchiato/Frappé/Latte`, `Nord`, `Tokyo Night`, `Gruvbox Dark`, `Solarized Light`), click **Match Overlay Colors**, scale text from `85%` to `175%`, and click the folder icon next to `Config:` to open the folder containing `zones.json`.

</details>

---

## Troubleshooting & FAQ

- **An Administrator window won't snap or move:** Windows blocks normal apps from moving elevated (Admin) programs. When running normally, ZoneSnap safely passes clicks straight through Admin windows so they aren't interrupted. To manage Admin windows too, run `zonesnap.exe` as Administrator or enable **Start with Windows → Administrator (Task Scheduler)** under **Appearance & Behavior**.
- **Remote Desktop, fullscreen games, or apps using `Alt`/mouse shortcuts:** Add the `.exe` filename (like `mstsc.exe` or `blender.exe`) under **Appearance & Behavior → Excluded Applications** (or pick from **Pick Running App...**), or use **Pause ZoneSnap** in the tray menu for quick temporary toggling. Choose **Block All** to ignore the app completely, or **Allow Title-Bar Snap** to block in-window `Alt`/mouse gestures while keeping title-bar drag + Right-Click snapping working.
- **Hotkey conflict or broken `zones.json` warning:** If another app already owns one of your shortcuts—or if a hand-edited `zones.json` has a syntax error—ZoneSnap shows a tray warning instead of failing silently or overwriting your file. Settings also asks you to confirm before saving over a malformed `zones.json`.
- **Windows SmartScreen warns that the `.exe` is unrecognized:** ZoneSnap is free and open source, so it isn't signed with a paid code-signing certificate. You can double-check your download against the `sha256` hash listed next to `zonesnap.exe` on the GitHub Release page:
  ```powershell
  Get-FileHash -Algorithm SHA256 .\zonesnap.exe
  ```
- **Where are my settings saved?** Always in `zones.json`, in the same folder as `zonesnap.exe` (or `%APPDATA%\ZoneSnap\zones.json` in Enterprise builds).
- **How do I cleanly remove ZoneSnap (and any startup entry)?** If you turned on **Start with Windows**, switch it back to **Off** under **Appearance & Behavior** before deleting `zonesnap.exe` and `zones.json`. If you already deleted `zonesnap.exe`, open `Win + R` → `shell:startup` and delete `ZoneSnap.lnk` (for Standard mode), or run `schtasks /Delete /TN "ZoneSnap" /F` in an Administrator terminal (for Administrator mode).

---

## Technical Details & Configuration

Most people never need to touch any of this—the visual Settings window handles layouts, shortcuts, themes, and behavior automatically. Expand any section below if you want to see how ZoneSnap works under the hood, edit `zones.json` by hand, or compile it yourself.

<details>
<summary><strong>Under the Hood (Performance &amp; Windows Internals)</strong></summary>

- **Zero-dependency single executable:** Statically links the MSVC CRT via `.cargo/config.toml` and uses `#![windows_subsystem = "windows"]` so no console window flashes and no external DLLs, installer, registry entries, or `%APPDATA%` folders are created.
- **~1–3 MB idle RAM & fast dirty-rect overlay updates:** Starts near ~1 MB, evicts full-screen layered GDI overlay buffers and cached text scratch surfaces after 10 seconds of idle time, restores only changed pixels from the cached base layer, and submits partial dirty rectangles via `UpdateLayeredWindowIndirect` (`prcDirty`) with zero-allocation no-op checks.
- **Separate Settings GUI process:** Opening Settings spawns `zonesnap.exe --settings` using `egui` / `eframe`. Closing the editor exits that subprocess completely, freeing all UI/GPU memory; clicking **Save & Apply** writes `zones.json` and sends a reload signal to the background daemon.
- **Mixed-DPI & flush snapping:** Runs with `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`, scales live overlay badges, pills, strokes, and shared-border merge thresholds by monitor DPI, snaps strictly inside each monitor's `rcWork` (never overlapping the taskbar), performs a second-pass `DWMWA_EXTENDED_FRAME_BOUNDS` adjustment across DPI boundaries to eliminate Windows 10/11 drop-shadow gaps, clamps the cursor with `ClipCursor` when holding `Ctrl`, queries friendly display names via `EnumDisplayDevicesW`, and keeps monitor profiles keyed by hardware monitor ID + resolution with automatic fallback migration across Windows display renumbering.
- **Smooth resizing & responsive hooks:** The low-level hook thread (`WH_MOUSE_LL`) runs at `THREAD_PRIORITY_HIGHEST`, avoids process queries on ordinary clicks, uses a single-`OpenProcess` exclusion + UIPI elevation check on modifier gestures, queries real `WM_GETMINMAXINFO` limits with a non-blocking timeout (plus `IsHungAppWindow` guards), and paces resize updates with a final settle pass on mouse-up.
- **Zero-overhead opt-in resize borders:** When `edge_resize.enabled` is `false`, ZoneSnap registers zero `SetWinEventHook` listeners, allocates zero GDI handles, and bails out with a single atomic check in the mouse hook. When enabled, it uses `SetWinEventHook` with integer bounding-ring math, UIPI checks, and occlusion guards so neighbouring windows stay interactive.
- **Opt-in Windows startup:** Standard startup uses COM `IShellLinkW` to manage `ZoneSnap.lnk` inside `FOLDERID_Startup` (`shell:startup`) with zero Registry writes; Administrator startup registers a `HighestAvailable` Task Scheduler logon task (`ExecutionTimeLimit=PT0S`, battery limits disabled) via a one-time UAC-elevated helper (`--startup-admin-enable` / `--startup-admin-disable`). State is read live from Windows rather than stored in `zones.json`.

</details>

<details>
<summary><strong>Example <code>zones.json</code></strong></summary>

`zones.json` lives in the same folder as `zonesnap.exe` and hot-reloads automatically when saved.

```json
{
  "version": 1,
  "appearance": {
    "highlight_color": [56, 189, 248],
    "highlight_opacity": 0.35,
    "border_color": [56, 189, 248],
    "zone_bg_opacity": 0.14,
    "trigger_color": [245, 158, 11],
    "trigger_opacity": 0.25,
    "gui_scale": 1.0,
    "gui_theme": "dark"
  },
  "behavior": {
    "restore_on_unsnap": true,
    "drag_top_maximize": true,
    "excluded_apps": ["mstsc.exe", "vmconnect.exe"]
  },
  "hotkeys": {
    "activate_overlay": { "modifiers": ["Win", "Alt"], "key": "Z" },
    "open_settings": { "modifiers": ["Win", "Alt"], "key": "E" },
    "move_resize_modifier": "Alt",
    "monitor_lock_modifier": "Ctrl",
    "corner_resize_modifier": "Shift",
    "resize_corner_default": true
  },
  "edge_resize": {
    "enabled": false,
    "grab_padding_px": 10,
    "corners_only": false,
    "show_handles": true,
    "handle_size_px": 20,
    "handle_color": [56, 189, 248]
  },
  "monitors": {
    "\\\\.\\DISPLAY1_2560x1440": {
      "device_name": "\\\\.\\DISPLAY1",
      "width": 2560,
      "height": 1440,
      "active_layout_index": 0,
      "layouts": [
        {
          "name": "Dynamic Grid (12x6)",
          "mode": { "type": "dynamic_grid", "cols": 12, "rows": 6 }
        },
        {
          "name": "Columns (3-Up)",
          "mode": {
            "type": "custom_zones",
            "zones": [
              [0.0, 0.0, 0.5, 1.0],
              [0.5, 0.0, 1.0, 1.0],
              {
                "bounds": [0.15, 0.0, 0.85, 1.0],
                "trigger": [0.42, 0.25, 0.58, 0.75]
              }
            ]
          }
        }
      ]
    }
  }
}
```

</details>

<details>
<summary><strong>Full <code>zones.json</code> Field Reference</strong></summary>

| Section       | Field                    | Default                          | Description                                                                                                                                     |
| ------------- | ------------------------ | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| `appearance`  | `highlight_color`        | `[56, 189, 248]`                 | RGB fill color of active/hovered zones                                                                                                          |
| `appearance`  | `highlight_opacity`      | `0.35`                           | Opacity of active zone fill (`0.05`–`0.85`)                                                                                                     |
| `appearance`  | `border_color`           | `[56, 189, 248]`                 | RGB border color of active zone outline                                                                                                         |
| `appearance`  | `zone_bg_opacity`        | `0.14`                           | Opacity of inactive custom zone cards (`0.0`–`0.50`)                                                                                            |
| `appearance`  | `trigger_color`          | `[245, 158, 11]`                 | RGB color of Custom Trigger drop pads                                                                                                           |
| `appearance`  | `trigger_opacity`        | `0.25`                           | Opacity of Custom Trigger pad fill (`0.05`–`0.85`)                                                                                              |
| `appearance`  | `gui_scale`              | `1.0`                            | Settings GUI text/UI scale multiplier (`0.85`–`1.75`, on top of Windows DPI scaling)                                                            |
| `appearance`  | `gui_theme`              | `"dark"`                         | Settings GUI theme (`dark`, `light`, `catppuccin_mocha`/`macchiato`/`frappe`/`latte`, `nord`, `tokyo_night`, `gruvbox_dark`, `solarized_light`) |
| `behavior`    | `restore_on_unsnap`      | `true`                           | Restore original window size when dragged away                                                                                                  |
| `behavior`    | `drag_top_maximize`      | `true`                           | Maximize window when Move + Left-Drag reaches the top edge of a monitor                                                                         |
| `behavior`    | `excluded_apps`          | `["mstsc.exe", "vmconnect.exe"]` | List of `"app.exe"` (blocks everything) or `{ "exe": "app.exe", "mode": "allow_titlebar_snap" }` (blocks in-window move/resize gestures & expanded borders while keeping title-bar drag + Right-Click snapping and the overlay hotkey) |
| `hotkeys`     | `activate_overlay`       | `Win+Alt+Z`                      | Global hotkey to open overlay for focused window                                                                                                |
| `hotkeys`     | `open_settings`          | `Win+Alt+E`                      | Global hotkey to open Settings & Zone Editor                                                                                                    |
| `hotkeys`     | `move_resize_modifier`   | `"Alt"`                          | Modifier for Move & Resize (`Alt`, `Ctrl`, `Shift`, `Win`, `Mouse Back`, `Mouse Forward`, `Middle Click`)                                       |
| `hotkeys`     | `monitor_lock_modifier`  | `"Ctrl"`                         | Modifier to clamp cursor to monitor (`Ctrl`, `Shift`, `Alt`, `Win`)                                                                             |
| `hotkeys`     | `corner_resize_modifier` | `"Shift"`                        | Extra modifier held during Move/Resize + `Right-Drag` to switch between 2×2 and 3×3 resize modes (`Shift`, `Ctrl`, `Alt`, `Win`, `Disabled`)   |
| `hotkeys`     | `resize_corner_default`  | `true`                           | Use 2×2 nearest-corner resize by default (`true`) or 3×3 edge/corner resize (`false`); holding `corner_resize_modifier` switches to the other  |
| `edge_resize` | `enabled`                | `false`                          | Enable outward-expanded resize hit-boxes around the foreground window (zero hooks/overhead when `false`)                                        |
| `edge_resize` | `grab_padding_px`        | `10`                             | Outward grab ring thickness outside the window's visible DWM bounds in logical pixels (`4`–`32`)                                                |
| `edge_resize` | `corners_only`           | `false`                          | Restrict expanded resize hit-boxes and handles to the four corners (`true`) or allow all 8 edges and corners (`false`)                          |
| `edge_resize` | `show_handles`           | `true`                           | Show a floating circular visual grab handle when hovering an eligible expanded edge/corner                                                      |
| `edge_resize` | `handle_size_px`         | `20`                             | Diameter of the floating circular grab handle in logical pixels (`12`–`36`)                                                                     |
| `edge_resize` | `handle_color`           | `[56, 189, 248]`                 | RGB color `[R, G, B]` of the floating grab handle (synced via hex picker or **Match Overlay Colors** in **Appearance & Behavior**)              |
| `monitors`    | `active_layout_index`    | `0`                              | 0-based index of the active layout for that monitor                                                                                             |
| `monitors`    | `layouts`                | 3 starter layouts                | List of `dynamic_grid` (`cols`, `rows`) or `custom_zones` (`[x1, y1, x2, y2]` or `{ bounds, trigger }`)                                         |

Supported hotkey `key` values: `A`–`Z`, `0`–`9`, `F1`–`F12`, `Space`, `Tab`, `Enter`, `Escape`, `Left`, `Right`, `Up`, `Down`. Global hotkeys require at least one modifier (`Win`, `Alt`, `Ctrl`, or `Shift`).

</details>

<details>
<summary><strong>Building from Source (Rust)</strong></summary>

Requires the Rust toolchain (`x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools:

```powershell
cargo test --locked
cargo build --release --locked
```

The standalone GUI executable is written to `target\release\zonesnap.exe` (statically linking the MSVC CRT via `.cargo/config.toml`). Pushing a version tag (e.g. `v1.7.1`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to run `cargo test --locked`, build `zonesnap.exe`, extract release notes from [CHANGELOG.md](CHANGELOG.md), and publish a GitHub Release automatically.

</details>

<details>
<summary><strong>Enterprise &amp; Business Deployment (Hardened Build)</strong></summary>

For corporate environments where `zonesnap-enterprise.exe` is reviewed by InfoSec, signed with an internal code-signing certificate, and deployed to standard-user workstations, build the dedicated **Enterprise** profile using `--features enterprise --bin zonesnap-enterprise`.

#### How to Build for Enterprise

Requires the Rust toolchain (`x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools:

```powershell
# 1. Verify tests against the locked dependency graph
cargo test --locked --features enterprise --bin zonesnap-enterprise

# 2. Build the hardened Enterprise release binary
cargo build --release --locked --features enterprise --bin zonesnap-enterprise
```

The compiled standalone executable is written to `target\release\zonesnap-enterprise.exe` (shown as `v1.7.1 (Enterprise)` in **About & Credits** and `ZoneSnap — Enterprise Windows Window Manager` in PE FileDescription metadata). Sign this binary internally with your organization's certificate and deploy it to a read-only, Admin-protected directory such as `C:\Program Files\ZoneSnap\zonesnap-enterprise.exe`.

> **Note:** Pre-built GitHub Releases publish the standard `zonesnap.exe` build only. Organizations should build `zonesnap-enterprise.exe` directly from a pinned commit using `--locked` so every dependency matches the audited `Cargo.lock`.

#### Why Use ZoneSnap Enterprise at Work?

Both builds share the exact same window-snapping engine, zero external DLLs, ~1–3 MB idle RAM, and zero network/telemetry footprint, while ZoneSnap Enterprise removes privilege-escalation and EDR-friction surfaces that businesses typically disallow:

| Capability / Security Property | ZoneSnap (Default) | ZoneSnap Enterprise (`--features enterprise`) |
| --- | --- | --- |
| **Performance, idle RAM (~1–3 MB), snapping & Visual Editor** | Full | Identical (zero overhead) |
| **Network, telemetry, auto-updater, Registry writes** | None | None |
| **Administrator (Task Scheduler) Startup & UAC `runas` helper** | Included (opt-in) | **Compiled out completely** |
| **`schtasks.exe` subprocess & `--startup-admin-*` CLI flags** | Included (hardened) | **Compiled out completely** |
| **Standard (Startup Folder) `shell:startup` shortcut** | Included (opt-in) | Included (opt-in, standard-user only) |
| **`zones.json` location** | Strictly beside `.exe` | **Always `%APPDATA%\ZoneSnap\zones.json`** |
| **Application manifest & Registry APIs** | Explicit `asInvoker`, zero Registry writes | **Explicit `asInvoker`, zero Registry writes** |
| **Signed-binary / EDR risk profile** | May trigger EDR alerts if Admin Startup is used | Minimal — no elevation or scheduled-task code in binary |

Key benefits for business approval & InfoSec review:
- **No elevated persistence or signed-binary abuse surface:** Completely removes Task Scheduler registration, `ShellExecuteExW("runas")`, `schtasks.exe` execution, and `--startup-admin-*` flags from the compiled binary, and embeds an explicit `asInvoker` (`uiAccess="false"`) manifest—preventing elevated scheduled tasks from ever pointing at user-writable paths and eliminating common EDR persistence alerts.
- **Safe read-only deployment:** IT/MDM can install the signed binary into `C:\Program Files\ZoneSnap\` (read-only for standard users) so non-admin processes cannot tamper with the executable. Enterprise builds **always** store each user's settings in `%APPDATA%\ZoneSnap\zones.json` and never probe or write to `Program Files`.
- **Transparent Win32 APIs for SOC/EDR allowlisting:** ZoneSnap has zero networking/socket code, zero Windows Registry API calls or writes, is **not** a keylogger (`WH_KEYBOARD_LL` passes all normal typing straight through when idle and never logs, buffers, or translates keystrokes), and uses `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` strictly for app exclusion rules and UIPI elevation checks.

</details>

---

## Credits & License

- **Author:** Tom (`PlatyLord`)
- **Co-Built With:** Antigravity (Google DeepMind)
- **Hero Screenshot Wallpaper:** ["Pigeon Council" (Nº 70)](https://wallhalla.com/wallpaper/df43ad5f-380b-4f00-b2a8-b50f545699d8) from [Wallhalla](https://wallhalla.com) (AI Hybrid, used under [Wallhalla's Free terms](https://wallhalla.com/terms); excluded from the project's GPL-3.0 license).
- **License:** [GNU General Public License v3.0 (GPL-3.0)](LICENSE) — free to use, modify, and fork; derivative works must remain open source under GPL-3.0. Provided as-is with no warranty or active maintenance.
