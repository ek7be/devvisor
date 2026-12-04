# Devvisor

A cross-platform menu-bar utility that answers "what is running on my machine right now?" for web development — and lets you act on it safely.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Platform: macOS · Linux · Windows](https://img.shields.io/badge/Platform-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-blue.svg)](#platform-support)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](#contributing)
[![Website](https://img.shields.io/badge/website-live-brightgreen.svg)](https://ek7be.github.io/devvisor/)

> **Hosted at `https://ek7be.github.io/devvisor/`.** The site source lives in
> `docs/` and is deployed by `.github/workflows/pages.yml`. The first time you
> push, set the repository's **Pages → Build and deployment → Source** to
> **GitHub Actions**.

Devvisor is free and open source under the [MIT License](LICENSE). There are no
accounts, no telemetry, and no elevated privileges — it only inspects and signals
processes you own, locally.

## Contents

- [What it does](#what-it-does)
- [Platform support](#platform-support)
- [Supported frameworks](#supported-frameworks)
- [Install](#install)
- [Get started](#get-started)
- [Layout](#layout)
- [Build and run](#build-and-run)
- [Local development loop (macOS)](#local-development-loop-macos)
- [Data-driven IPC](#data-driven-ipc)
- [Settings](#settings)
- [Shortcuts, palette and surfaces](#shortcuts-palette-and-surfaces)
- [Project metadata, exports and profiles](#project-metadata-exports-and-profiles)
- [Local CLI and deep links](#local-cli-and-deep-links)
- [Theming](#theming)
- [Safety model](#safety-model)
- [Phase status](#phase-status)
- [Releasing](#releasing)
- [Contributing](#contributing)
- [License](#license)

## What it does

- **Live inventory** of the dev servers and containers on your machine, refreshed every 2 seconds. Both Docker and Podman are supported; stopped containers stay in their stack with a red dot and a Start action instead of disappearing.
- **Stacks** that group a dev server with the containers related to it, so you can see a project as one unit.
- **Real actions** — open a server's URL, copy it, stop or restart a process tree, stop/restart containers, and prune container data from the container-engine section of the Cleanup page.
- **Health at a glance** — adapters declare a local status route, which a background worker probes on a configurable interval. The result colors the row's status dot and appears in its details. "Status" and "Logs" actions run the adapter's read-only command, capture a bounded tail, and show the output in the expanded row. Health probes are part of the **Monitoring** switch in Settings → General.
- **Monitoring & history** — the Activity view answers "what changed?" with a session timeline of server start/stop, health transitions, sustained CPU/memory breaches, orphaned children and custom actions. Entries are grouped by day, filterable by kind, exportable as JSON and clearable from the UI; a compact **Recent activity** disclosure sits at the bottom of Home. With at least two samples, an expanded server row shows an inline CPU sparkline fed by the 2-second poll. Opt-in desktop alerts only fire after a health change is confirmed by two consecutive probes; nothing is sent off the machine.
- **Dependencies, ports and processes** — expanded rows list named outbound ports (Postgres, Redis, MySQL, MongoDB, …) and child PIDs; stack rows label an edge when a dependency belongs to another service in the same stack. The Activity → Ports segment lists every listening socket with its owner and framework, flags a port held by more than one PID, and offers a stop-by-port action that reuses the full target validation. A `Start…` action is derived from the project manifest when possible, and compose rows expose a copyable restore command. User-defined, allowlisted custom actions attach to rows by project root.
- **Targeted cleanup** — preview how much each container-engine category would reclaim (stopped containers, dangling or all unused images, networks, build cache, volumes), filter by age, set a build-cache budget, then prune one category or everything safe at once.
- **Dev-environment sweeper** — scan configured project roots for stale `node_modules`, `.next`, `target`, venvs and Python caches, plus global tool caches (npm, pnpm, Yarn, bun, uv, pip, Cargo, Homebrew) and Xcode DerivedData on macOS. Select targets, preview, then clean; project data goes to the native Trash on macOS, Linux and Windows. Manual runs keep a bounded JSON manifest with a per-path Undo for recovered Trash items.
- **Scheduled cleanup** — the low-storage worker can also run daily or weekly at a chosen local hour, on top of its threshold trigger. Cooldown, dry-run, the monitoring gate and every target revalidation still apply.
- **Volume manifest** — the container-engine Volumes disclosure lists names, sizes, drivers and attached containers, can export a JSON manifest to app-data, and writes one automatically before a double-confirmed volume prune. Volume *data* is not backed up: keeping a volume is done through its name in Cleanup exclusions.
- **Safety by default** — PID re-checks against reuse, a runtime allowlist, confirmation sheets for destructive actions, a 24-hour default age filter for cleanup, and no signals sent to your shell or editor.
- **Machine metrics** — memory usage and free storage in the footer, with a warning icon and color when either nears its limit. Both open the Cleanup page with the matching section selected (container engine and disk health respectively).
- **Break reminders** — native notifications every 20 minutes to look about 20 feet away (the 20-20-20 rule) and every hour to stand up and walk it off. Both intervals are editable, each reminder has its own toggle, and quiet hours plus pause/snooze live in Settings → Wellness and the tray menu. Breaks due within two minutes of each other are merged: only the longer one pops up, so an eye break and a walk never arrive back-to-back. Each break has an editable length (20 seconds for the eyes, 5 minutes for the walk by default); while a break runs the macOS menu bar replaces the eye icon with an `M:SS` countdown. A reminder that comes due while a longer break is still counting down is skipped instead of cutting that break short. A walk holds the eye break for its whole duration — it never fires or takes over the menu bar — and the eye timer starts a fresh interval when the walk ends, whether it counts down or you dismiss it early. Click the countdown to stop it and open Devvisor, or pause/snooze to cancel it. An opt-in sound plays a short chime with each delivered reminder — a soft two-note bell for the eyes and a three-note triad for the walk — with preview buttons beside each toggle. Nothing leaves the machine.
- **Launch at login** — optionally register Devvisor with the OS so it starts when you sign in and waits in the menu bar. Off by default, with a toggle in Settings → General.
- **Menu bar icon hiding (macOS only)** — collapse other apps' status icons from the tray menu or Settings → Menu bar. Choose which apps are hidden by bundle id; system items (clock, Wi-Fi, Control Center) and Devvisor's own eye icon always stay. Needs no Accessibility permission. Two engines: the classic Hidden Bar separator trick on macOS 11–26, and macOS 27's native menu-bar visibility restriction (resolved at runtime, so it degrades safely). See [Menu bar icon hiding](#menu-bar-icon-hiding).
- **Detailed hints** — hovering a bold Settings title (including cleanup categories) reveals a longer, themed explanation, with no extra icon in the UI. Hovering its description or the control itself does nothing. The short description stays visible; nothing is persisted for this.
- **Segmented sections** — the Cleanup and Settings pages use a compact segmented switch under the header; selecting a segment shows just that section. Cleanup groups free-space diagnostics and the background cleaner into one **Disk health** screen; Dev environment and Container engine stay separate because both are action-heavy. Settings has **five** segments on macOS — General, Cleanup, Appearance, Wellness and Menu bar — and four elsewhere, where Menu bar is hidden. The **Cleanup** segment unifies both cleanup modes on one page — shared scope and safety, a category matrix showing what the manual sweeper and the automatic one may each remove, manual age filters, the low-storage policy and the optional daily/weekly schedule. Changes **autosave** after a short pause; there is no separate Save action. Live auto-cleanup status stays on Disk health.
- **Storage snapshot** — a cached, read-only view on the Disk health screen: free space and the safe-to-clean total (eligible targets plus container data) on one line, a single stacked category bar, and the auto-cleanup state with the last pass folded into its detail. The **Details** disclosure lists per-project eligible bytes alongside the larger "found" figure — only idle, clean, non-excluded projects count as eligible — plus worktrees, run history and audit manifests. No filesystem walk happens on the UI thread.
- **Low-storage auto cleanup** — when free storage stays at or below a configurable threshold (default 1 GB), a background worker removes only reproducible artifacts with each tool's own prune command or permanent deletion, records every removed path in an audit manifest, keeps a bounded run history, and can show a native notification when a pass finishes on macOS, Linux and Windows. Worktrees are never auto-removed. Disabled by default and blocked while dry-run is on.
- **Recognisable icons** — framework and container rows show brand marks; when a dev server's project has its own favicon or app icon, that is used instead. Everything falls back to a coloured letter tile.
- **Privacy** — everything stays on your machine; no outbound network calls. The only sockets opened are loopback health probes and the local Engine socket when Docker or Podman is present; both are controlled by the single **Monitoring** switch in Settings. Project icons are read from local files only.

### How stacks are inferred

Stacks are formed automatically, with no configuration. Devvisor correlates a
dev server's project identity (project name and folder) with each container's
name, compose project, service, bind mounts, networks and volumes. A dev server
running with hot reload therefore joins the containers that belong to its
project even when those containers come from **different compose projects** and
there is no live connection to them at scan time. Loopback-port links,
bind-mounted source paths and shared networks are supporting evidence; a
container that bridges two networks is grouped by its own identity, not by the
infrastructure it happens to join. No labels, manifests or other metadata need
to be supplied.

### Container engines

Devvisor speaks the Docker Engine API directly — it never invokes the `docker`
CLI — and can talk to **Docker and Podman at the same time**. Docker is found
through `DOCKER_HOST` or the platform socket; Podman uses `CONTAINER_HOST` or,
when that is unset, its rootless (`$XDG_RUNTIME_DIR/podman/podman.sock`),
rootful (`/run/podman/podman.sock`) and Podman-machine sockets. Each engine's
rows carry its own icon and actions, so a Podman prune never touches Docker.
When both engines resolve to the same socket, only one is registered and each
container is listed once. `podman-compose` labels (`io.podman.compose.*`) are
understood alongside Docker Compose labels, so stacks form with either tool.

### User adapters (TOML)

Built-in adapters keep priority. Additional, data-only adapters can be dropped
as `*.toml` files into the `adapters/` folder beside `settings.json` in app-data
(an example is in `docs/adapters/example.toml`). The file may declare `id`,
`display_name`, `icon`, `default_ports`, `markers` (dependency names),
`command_tokens` (command-line substrings), `score`, an optional
`health { path, expect_status }` and an optional `lifecycle { status, logs }`.
Health paths must be loopback-relative (`/healthz`, never a full URL), and the
only lifecycle values accepted are the fixed names `node-version` and
`python-version` — a downloaded adapter file cannot supply argv, use a shell or
execute an arbitrary program. Files are capped at 25 entries of 64 KB each;
parse errors are reported as an `adapter-error` activity entry and never stop
the app.

The UI lives in the menu bar — the system tray on Linux and Windows —
**left-click** the eye icon to toggle the current surface (the popover; while
the wide window is open, the click focuses it instead), **right-click** for the
native menu. Clicking anywhere outside the
popover dismisses it. Inside the popover, right-clicking a server or container
row opens a quick-actions menu with the same actions as its expanded details
(Open, Restart, Stop, …). Right-clicking a stack header offers Restart stack /
Stop stack, which act on every service in that stack. Destructive actions still
ask for confirmation. The app starts hidden.

## Platform support

| Platform | Status |
| --- | --- |
| macOS | Supported (real process inspection via `lsof`/`ps`, native tray, menu-bar icon hiding) |
| Linux | Implemented and build-tested; desktop behaviour awaiting the [manual checklist](#manual-linux-checklist). No menu-bar hiding. The dev-environment sweeper now runs here with XDG Trash, alongside the low-storage auto sweeper, health alerts, activity, ports and Podman native pods |
| Windows | Implemented and build-tested; desktop behaviour awaiting the [manual checklist](#manual-windows-checklist). No menu-bar hiding. The dev-environment sweeper uses the native Recycle Bin here too |

`devvisor-menubar` is a macOS-only crate: on Linux and Windows it is a stub that
reports the feature as unsupported, no Settings segment is shown, and no tray
item is added. The same settings file can still move between machines.

Release builds are **local-only** (no code signing or notarization). The
Homebrew cask clears the quarantine flag automatically; direct DMG downloads may
require the usual Gatekeeper "Open Anyway" step. See [Install](#install) for the
pre-built bundles.

## Supported frameworks

Framework adapters score a process from its package manifest and command line;
a generic fallback covers everything else. Adding a new adapter never requires a
change to the UI.

| Ecosystem | Frameworks |
| --- | --- |
| JavaScript / TypeScript | Next.js, Vite, Nuxt, SvelteKit, Astro, Angular |
| Python | Django, FastAPI (uvicorn) |
| Anything else | Generic fallback (port, cwd, and argv detection) |

Fixtures under `tests/fixtures/` keep adapter overlap honest (for example,
Astro/Nuxt/SvelteKit vs Vite, and `next-server` vs `next dev`).

## Install

Pre-built bundles are attached to each [GitHub release](https://github.com/ek7be/devvisor/releases).

### macOS

```bash
brew tap ek7be/devvisor https://github.com/ek7be/devvisor
brew trust ek7be/devvisor   # required by recent Homebrew
brew install --cask devvisor
```

The cask installs to `/Applications` and removes the Gatekeeper quarantine flag
so the unsigned build opens on first launch. Two DMGs are published (Apple
Silicon and Intel); the cask picks the right one. You can also download a DMG
directly and allow it once via **System Settings → Privacy & Security → Open
Anyway**, or run `xattr -dr com.apple.quarantine /Applications/Devvisor.app`.
The private menu-bar hiding API means Devvisor will never be on the App Store.

The cask lives in a third-party tap, so it is not listed in the search on
[brew.sh](https://brew.sh/) or `formulae.brew.sh` — those index only Homebrew's
official taps. After the tap is added, `brew search devvisor` finds it.
Recent Homebrew releases also refuse to load a third-party tap until it is
trusted; `brew trust ek7be/devvisor` records that in `~/.homebrew/trust.json`.

### Linux

An x86_64 AppImage is published for each release. The helper installs it
rootlessly under `~/.local`, verifies it against `checksums.txt`, adds a desktop
entry and icon, and never touches `/usr`:

```bash
curl -fsSL https://raw.githubusercontent.com/ek7be/devvisor/main/scripts/install-linux.sh -o install-linux.sh
bash install-linux.sh
```

The AppImage still needs WebKitGTK 4.1 and an AppIndicator library on the host,
and a tray-capable desktop (GNOME needs the AppIndicator extension):

```bash
# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1
# Fedora
sudo dnf install webkit2gtk4.1 libappindicator-gtk3
# Arch
sudo pacman -S webkit2gtk-4.1 libappindicator-gtk3
```

If FUSE is unavailable, run `~/.local/bin/devvisor --appimage-extract-and-run`.
Remove the install with `bash install-linux.sh --uninstall`.

The AppImage is currently a **preview**: the Linux platform is build-tested and
unit-tested but has not been through the manual desktop checklist in
[Phase 7 validation](#phase-status). Run that checklist on your desktop before
depending on it.

### Windows

No installer is published yet. The Windows port is implemented and build-tested
in CI, but it has not been through the [manual Windows
checklist](#manual-windows-checklist), so for now it is build-from-source:

```bash
pnpm install && pnpm build
cargo build -p devvisor --release   # target/release/devvisor.exe
```

Windows bundles (NSIS installer + updater artifacts) are planned for a later
release.

### Updates

Both install paths self-update through the Tauri updater; new versions are
checked automatically, so you do not need to reinstall for upgrades.

## Get started

To build from source instead, see [Build and run](#build-and-run). In short:

```bash
git clone https://github.com/ek7be/devvisor.git
cd devvisor
pnpm install
pnpm build
cargo build -p devvisor
./target/debug/devvisor
```

Then look for the eye icon in the menu bar. Keep test targets disposable — the
actions Devvisor offers are real (TERM/KILL and Docker prune).

**Locked Phase 0 inputs:** name **Devvisor** · local-only build (no signing/notarization) · Docker via **direct Engine API** (socket / `DOCKER_HOST`) · full v1 adapter set + generic fallback.

> The Docker choice intentionally differs from the original plan's "require the `docker` CLI" assumption. `crates/integrations/docker` speaks HTTP/1.1 to the Engine socket or TCP host directly; the CLI is never invoked.

## Layout

```
crates/
  core/                  traits, registries, domain types, versioned settings, Scanner, ActionExecutor
  platform-macos/        lsof / ps / cwd / process tree / TERM→KILL
  platform-linux/        /proc sockets, process metadata, metrics, TERM→KILL
  platform-windows/      WMI/PowerShell metadata, taskkill, metrics
  adapters/              scored framework adapters + generic fallback
  integrations/docker/   Docker/Podman Engine API client, disk usage, prune
  integrations/cleanup/  Project discovery, cache/tool targets, safety, execution
  app/                   Tauri builder, commands, tray, events, poller, local config
src-tauri/               Tauri config, capabilities, generated icons
src/                     React + TypeScript popover
tests/fixtures/          captured package/requirements files for adapter tests
scripts/gen_icons.py     regenerates src-tauri/icons/*
docs/                    GitHub Pages landing page (source for the website)
.github/workflows/       GitHub Actions (GitHub Pages deployment)
```

## Build and run

Prerequisites: Rust (stable), Node 20+, pnpm. macOS also needs Xcode command-line
tools; Linux needs the WebKitGTK and appindicator development packages listed in
`.github/workflows/build.yml`; Windows needs the MSVC build tools and the WebView2
runtime (both present on current Windows CI runners).

```bash
pnpm install
pnpm build                 # frontend -> dist/
cargo build -p devvisor    # binary -> target/debug/devvisor
./target/debug/devvisor
```

The app starts hidden. Both menus are shown on demand rather than replaced on a
timer, so they stay open until dismissed. Polling runs every 2 seconds and emits
`inventory_updated`, `action_finished` and `tray_counts_changed`.

## Building for other platforms

The platform implementation is selected at compile time in `crates/app/src/lib.rs`:
`MacosPlatform`, `LinuxPlatform` or `WindowsPlatform`. Build **on the target OS**
— cross-compiling the Tauri webview and tray stack is not supported here. The
platform-only crates are check-built from macOS for Linux and Windows
(`cargo check -p devvisor-platform-{linux,windows} --target …`), but that does
**not** validate tray, webview or desktop behaviour; the Linux GTK/WebKit and
Windows MSVC SDKs are needed for a full cross-build.

```bash
pnpm build
cargo build -p devvisor --release   # target/release/devvisor (or devvisor.exe)
pnpm tauri build --bundles dmg,app  # macOS (the `app` target carries the updater signature)
pnpm tauri build --bundles appimage # Linux
```

Bundling produces signed **update** artifacts, so `TAURI_SIGNING_PRIVATE_KEY`
must be set (to the contents of the key file) before running `pnpm tauri build`.
Tagging a `v*.*.*` release runs `.github/workflows/release.yml`, which builds the
DMGs and AppImage, attaches `checksums.txt` and `latest.json`, and opens a draft
release. See [Releasing](#releasing) for the full checklist.

Docker Engine discovery is also platform-aware. `DOCKER_HOST` always wins;
otherwise macOS/Linux use a Unix socket discovered by the platform (default
`unix:///var/run/docker.sock`) and Windows uses `npipe:////./pipe/docker_engine`.
Podman uses `CONTAINER_HOST` (or `PODMAN_HOST`), then its rootless, rootful and
machine sockets. The Engine client accepts `unix://`, `tcp://` and `npipe://`
endpoints.

`.github/workflows/build.yml` runs `pnpm build`, `pnpm test`, `cargo test --workspace` and a release build
on Ubuntu, macOS and Windows. Those jobs verify that each platform compiles and
that its parser unit tests pass; they do **not** replace a manual desktop check
of the tray, process inspection and termination behaviour.

## Local development loop (macOS)

Use **native macOS** for iterative work — no VM or container. The menu bar
(`NSStatusBar`) and the `lsof`/`ps` process inspection this app relies on only
behave correctly on the real desktop.

The Tauri CLI comes from `pnpm install`: it is a devDependency
(`@tauri-apps/cli`), so `pnpm tauri` — and every VS Code task — runs the
version pinned in `pnpm-lock.yaml`, the same one CI uses. `cargo tauri` still
works if you prefer a cargo-installed CLI, but it is no longer required.

Then pick the fastest layer that answers your question:

| Layer | Command | What it covers | Turnaround |
| --- | --- | --- | --- |
| Safety/unit tests | `cargo test -p devvisor-core` | PID-reuse, whitelist, tree signalling with a fake platform (no real signals) | seconds |
| Frontend tests | `pnpm test` | Vitest: format helpers, cleanup IPC bindings, snapshot/auto UI and settings | seconds |
| Scanner (no UI) | `cargo run -p devvisor-app --example scan` | raw inventory/detection output | seconds |
| UI layout only | `pnpm dev` → http://localhost:5173 | React HMR; IPC data is empty outside the webview | instant |
| **Full app (main loop)** | `pnpm tauri dev` | React HMR + Rust rebuild with app auto-restart, real tray and IPC | seconds |
| Local `.app` | `pnpm tauri build` | final validation against the Phase 7 checklist | minutes |

Because `beforeDevCommand` is `pnpm dev`, `pnpm tauri dev` starts Vite for you
from `tauri.conf.json` — no separate frontend terminal needed.

The app starts hidden. After launch, look for the eye icon in the menu bar:
**left-click** toggles the popover, **right-click** opens the native menu.
Clicking outside the popover closes it.
Actions it offers are real — it sends TERM/KILL and can prune Docker — so keep
test targets disposable. A ready-to-run set of sample dev servers lives in
`~/dev/test-apps/` (see its README).

## Data-driven IPC

The webview calls only small, data-driven commands:

| Command | Returns |
| --- | --- |
| `list_inventory()` | `Inventory` (servers, items, counts, container-engine state, per-server metric history) |
| `get_activity(limit, kind)` | `ActivityEvent[]` (bounded local history, newest last) |
| `clear_activity()` | `ActionResult` (clears the in-memory log and `activity.jsonl`) |
| `list_sockets()` | `SocketView[]` (listening ports, owner and framework for the Ports segment) |
| `stop_pid(pid)` | `ActionResult` — stop by port after full `validate_target` re-checks; no raw kill path |
| `describe_actions(item_id)` | `Vec<ActionSpec>` |
| `execute_action(item_id, action_id, params, force)` | `ActionResult` |
| `get_disk_usage()` | `DiskUsage` (quick engine disk totals) |
| `get_system_metrics()` | `SystemMetrics` (machine-wide RAM and free storage) |
| `get_cleanup_snapshot()` | `CleanupSnapshot` (cached plans + report, pure in-memory read) |
| `refresh_cleanup(params)` | Starts a background refresh and returns immediately; results arrive by event |
| `preview_cleanup(params)` | `CleanupPlan` (explicit preview, runs off the UI thread) |
| `scan_projects(force)` | `ProjectScan` (explicit report, runs off the UI thread) |
| `get_settings()` / `update_settings(settings)` | Full versioned settings envelope (one JSON file in the app-data folder) |
| `get_ui_environment()` | OS name and native light/dark hint, used once at startup to pick the default theme |
| `get_cleanup_config()` / `update_cleanup_config(config)` | Compatibility view of the cleanup policy inside that same file |
| `execute_cleanup(target_ids, dry_run)` | `ActionResult` with `freed_bytes` and `failures` |
| `get_storage_snapshot()` | `StorageSnapshot` (cached disk/category/project/worktree view) |
| `get_auto_cleanup_status()` | `AutoCleanupStatus` (armed, cooling down, blocked reason, last report) |
| `get_auto_cleanup_history()` | `AutoCleanupReport[]` (bounded audit history) |
| `run_auto_cleanup()` | One manual pass through the same path as the background worker |
| `get_wellness_state()` | Session-only pause/snooze state of the reminder worker |
| `set_wellness_paused(paused)` | Pause or resume reminders for this session |
| `snooze_wellness()` | Snooze reminders for one hour |
| `send_test_notification()` / `preview_reminder_sound(kind)` | Send a sample notification (with sound when enabled; development builds only) / audition one of the two reminder chimes |

Adding a framework or integration never requires a React change: adapters produce `Item`s carrying `ActionSpec` metadata, and the UI renders buttons and confirmation sheets from that data. Cleanup follows the same rule — `CleanupCategory` rows and `CleanupTarget`s carry their own labels, reasons, source engine and risk. Opening container cleanup or Cleanup reads a cached snapshot instantly and requests a refresh; the actual scans run in `spawn_blocking` and publish results with `cleanup_plan_updated` / `cleanup_scan_updated` events. The UI never blocks on a filesystem walk, and a generation counter discards stale results when views or options change quickly.

## Settings

Everything persisted lives in a single versioned file, `settings.json`, in
Tauri's app-data directory:

```json
{
  "version": 1,
  "general": {
    "scan_interval_ms": 2000,
    "port_whitelist": [],
    "allowed_runtimes": ["node", "python", "uvicorn"],
    "default_sort": "port",
    "health_interval_ms": 5000,
    "monitoring_enabled": true,
    "launch_at_login": false
  },
  "cleanup": { "...": "sweeper policy; exclusions may be substrings or glob patterns" },
  "auto_cleanup": {
    "enabled": false,
    "schedule_mode": "off",
    "schedule_hour": 3,
    "threshold_gb": 1.0,
    "reclaim_target_gb": 5.0,
    "low_ticks_required": 2,
    "cooldown_hours": 12,
    "recent_mtime_guard_minutes": 30,
    "notify_on_complete": true,
    "allowed_categories": { "cache": true, "artifact": true, "python": true, "ide-cache": true }
  },
  "wellness": {
    "enabled": true,
    "eye_break_enabled": true,
    "eye_interval_minutes": 20,
    "move_enabled": true,
    "move_interval_minutes": 60,
    "eye_break_seconds": 20,
    "move_break_minutes": 5,
    "sound_enabled": false,
    "quiet_hours_enabled": false,
    "quiet_start_minute": 1320,
    "quiet_end_minute": 420
  },
  "ui": { "preset": "auto", "mode": "system" },
  "menu_bar": {
    "enabled": false,
    "hidden_bundles": []
  },
  "monitoring": {
    "notify_on_health_change": false,
    "cpu_threshold_pct": null,
    "mem_threshold_mb": null,
    "sustained_seconds": 60
  },
  "integrations": { "podman_native": false },
  "custom_actions": [],
  "ux": { "onboarding_seen": false, "pinned_first": true },
  "projects": {
    "/Users/me/dev/app": {
      "pinned": true, "label": "Payments", "color": "teal", "note": "staging replica"
    }
  }
}
```

`monitoring`, `integrations`, `custom_actions`, `ux` and `projects` are additive: older files get
these defaults without a version bump. Notification switches and thresholds are
off until you set them. Custom actions are data, not code: the program must be
in the runtime allowlist, argv may not contain shell metacharacters, and the
project root must be under your home directory or a configured cleanup root.

- A file with a **newer** version is refused in favour of safe defaults rather
  than half-interpreted. An old `cleanup.json` or an unversioned flat object is
  migrated into the envelope on load; the legacy file is kept as a backup.
- Every value is clamped and de-duplicated both on load and before each save:
  the refresh interval is 500–60 000 ms, ports must be valid and unique,
  runtimes must be executable base names, and an unknown sort key falls back to
  `port`. An empty runtime list is treated as a broken config and falls back to
  the built-in allowlist.
- Changes apply live: the scan interval is re-read on each poll tick, the port
  and runtime lists on the next scan/action, and `default_sort` on the next
  session. A settings save also forces an immediate rescan.
- `monitoring_enabled` is an additive, default-on master switch, like Wellness
  and menu-bar hiding. Off stops every background scan — dev servers, health
  probes, project icons, tray refreshes and Docker/Podman sockets — publishes
  one empty inventory so Home clears immediately, and hides every container
  entry point (Home panel, header count, Cleanup segment and engine refresh
  tasks). The memory readout then opens Disk health instead. Health probes follow
  this one switch, so there is no separate Health toggle. Automatic cleanup is
  blocked until monitoring is on again. Settings files written with the older
  two-switch layout are folded into this single flag on load.
- `auto_cleanup.schedule_mode` and `schedule_hour` are additive and default to
  `"off"` and `3`. `daily`/`weekly` add a local-hour slot on top of the
  low-storage trigger; an unknown mode is sanitised back to `off` and the hour
  is clamped to 0–23. A scheduled pass still refuses to run during cooldown,
  dry-run or a live pass, and still revalidates every target.
- `cleanup.exclusions` accepts plain substrings (the old behaviour) or glob
  patterns such as `projects/**/keep*`. `*` does not cross a path separator and
  `**` does; both `/` and `\` spellings match on every OS. Negation is not
  supported. Empty and overly long entries are dropped on load and save.
- `launch_at_login` is an additive, opt-in field. Saving it registers or removes
  the OS login entry (LaunchAgent, Windows Run key or XDG autostart file) through
  `tauri-plugin-autostart`. The OS entry is reconciled with the saved flag at
  every start, so a login item removed by hand is restored or cleaned up.
- `menu_bar` is additive and macOS-only in effect. Bundle ids are trimmed,
  de-duplicated case-insensitively and capped at 100 entries on load and save.
  Hiding is off by default, so existing settings files never change the menu bar
  after an upgrade.
- The runtime list gates which servers actions may target. Each platform keeps
  its own built-in allowlist for deciding which *parent* processes join a tree
  stop, so widening the setting cannot weaken that safety floor.
- The Wellness **Send test** action is a development convenience for verifying
  notification (and chime) delivery and is hidden in production builds. The
  reminder-sound preview buttons are available in every build.

## Shortcuts, palette and surfaces

The app is a menu-bar utility first: the 440px popover remains the default surface. Two **fixed** global shortcuts are registered on macOS with no plugin: **⌘⇧D** toggles the popover and **⌘K** opens the command palette. On Linux and Windows the same keys work whenever a Devvisor window has focus; the tray menu offers both actions on every platform. Shortcuts are fixed in v1 — there is no configuration UI for them.

Inside any surface: `1`/`2`/`3` switch Home/Activity/Cleanup when no control has focus, `/` focuses the Home search, `Escape` closes overlays, and `⌘/Ctrl+K` opens the palette with navigation commands plus every item's own `ActionSpec`s. The palette orders pinned projects first, fuzzy-matches their labels and notes, and hands destructive actions back to the same confirmation sheet used by rows and the tray. It reuses cached inventory data — no new IPC.

Only one surface is visible at a time. **Detach** in the header (or *Open wide
window* in the tray menu) is a mode switch: it reveals a resizable 960×720
window loading the same React bundle with `?surface=detached` and hides the
popover. Its left column is the same inventory list, its right column shows
details, streamed output and recent activity from the same views and
primitives. Settings edits broadcast `settings_updated`, so the surfaces never
hold stale drafts. The wide window's **Back to menu bar** header button
collapses back to the popover — hiding the window rather than closing it, so
its detail and log state survive — and the native close button remains the only
real close. While the wide window is open, the tray click, the global
shortcuts, deep links and `devvisor-cli open` all bring that window to the
front instead of raising a second popover. The popover still follows the tray
icon. On macOS the wide window also promotes Devvisor from an accessory app to
a regular one, so it appears in ⌘-Tab (and the Dock) only while that window is
open; **Back to menu bar** or the native close button returns it to
menu-bar-only.

A first run shows four short onboarding cards (status dots, stacks, actions/confirmations, dry-run and Trash). Dismissal writes `ux.onboarding_seen`; *Show welcome again* lives in Settings → General. The `?` button in the Home toolbar opens a status legend built from the same `Hint` and `StatusDot` primitives as the rows it explains. Motion respects the OS reduced-motion preference.

## Project metadata, exports and profiles

Right-click a row to **Pin** it or **Edit label and note** — UI-only entries kept visibly separate from backend actions. Pins bring a project to the top of Home and into a dedicated **Pinned** panel; labels and colours decorate its row and notes are searchable. All of it lives in the additive `projects` section of `settings.json`, keyed by a normalised `/`-separated project root, bounded to 200 entries with an 80-character label, a 2000-character note and a fixed colour palette. The Settings → General section edits the same map.

**Export** appears in Disk health, Dev environment and Settings → General: JSON, CSV and Markdown are built in the webview from data already cached in memory (inventory, cleanup plan, project scan, audit history and settings), downloaded through the browser, plus *Copy summary*. Nothing is uploaded and no new IPC is involved.

Settings → General → **Configuration** exports the versioned bundle, previews an import before applying it (with an explicit confirmation and a warning that workers restart), and saves/loads named profiles under app-data `profiles/<name>.json`. Malformed or newer-version files are refused; profile names are restricted to letters, numbers, `-`, `_` and a 64-character limit so they cannot escape that folder.

## Local CLI and deep links

`devvisor-cli` is a read-only companion for the running app. It is **not yet
shipped in release bundles** — build it from source alongside the app:

```bash
cargo build -p devvisor-cli          # target/debug/devvisor-cli
cargo build -p devvisor-cli --release   # target/release/devvisor-cli
```

It speaks newline-delimited JSON over a local Unix socket in app-data, guarded by a per-run token in a `0600` file. It is deliberately limited to `list`, `describe`, `status`, `export`, `open` and `view`:

```bash
devvisor-cli list                          # id, title, kind, status and action ids
devvisor-cli describe server:4242:3000     # one full item
devvisor-cli status                        # counts, engine state, cleanup status
devvisor-cli export --out ~/devvisor.json  # cached inventory, plans and audit history
devvisor-cli view cleanup                  # navigate; never executes
devvisor-cli open                          # reveal the current surface
```

There is no `execute`, `cleanup` or `stop` command: destructive work must still pass through the UI's confirmation, allowlist and audit rules, so the CLI cannot bypass them and needs no new audit path. On Windows the CLI reports the socket as unavailable; the app itself is unaffected.

`devvisor://open`, `devvisor://view/<section>` and `devvisor://item/<id>` are validated in the app crate and delivered as a `deep_link` event. They only navigate or reveal the popover and never carry an action id. Desktop scheme registration is declared in `tauri.conf.json`; URLs passed as launch arguments are handled on every desktop OS.

## Theming

The popover is a webview, so "native" styling means a CSS theme per platform —
not OS widgets. Three presets ship, each with a light and a dark variant:

| Preset | Light | Dark |
| --- | --- | --- |
| `macos` | sleek indigo, 8px controls — the reference look | deep charcoal, indigo accent |
| `linux` | Ubuntu-warm greys, orange accent, tighter corners | Omarchy-inspired aubergine with peach |
| `windows` | Fluent-like light grey, blue accent, Segoe UI | near-black with cyan accent |

`Settings → Appearance` chooses a **brightness** (`System`, `Light` or `Dark`).
Development builds also expose a **style** picker (`Auto` follows the OS the app
was built for, or force macOS/Linux/Windows) so every preset can be reviewed
from one machine. Production builds hide that picker and always use `Auto`: a
Windows build cannot be switched to the Linux look, and even an explicit preset
left over from a development build is ignored and rewritten to `Auto` on save.
`Auto` + `System` is the default. The OS hint comes from `get_ui_environment()`;
the native light/dark preference is also watched live while the mode is
`System`. Unknown or missing values fall back safely to `Auto`/`System`, so
older settings files keep working.

All visual values are CSS custom properties in `src/styles.css`; component rules
only reference tokens. At startup `src/theme.ts` writes
`data-theme="<preset>-<mode>"` to the root element and the matching token block
takes over. Adding a preset is two token blocks plus an option in the Appearance
settings — no React changes to views. See
[`src/components/ui/DESIGN_GUIDE.md`](src/components/ui/DESIGN_GUIDE.md). Tray
icons are build-time assets (`src-tauri/icons`) and are not affected by CSS.

## Menu bar icon hiding

Settings → **Menu bar** (macOS only) collapses the icons of other apps. The
switch *is* the persisted state: turning it on hides the icons immediately and
restores that hidden state on every launch; turning it off reveals them.
Off by default; Devvisor's right-click menu offers the same hide/show action and
saves it too. The eye icon always stays visible, so there is always a way back.

Hiding is per app, keyed by bundle id. The Settings view lists the running apps
with a bundle identifier; selecting one adds it to `menu_bar.hidden_bundles`,
and a selection for an app that is not running is kept until you forget it.
Turning the switch on with no selection seeds the list with the apps running at
that moment (excluding Devvisor), so the switch never sits on doing nothing;
those apps can then be deselected individually. If the eye icon ends up
off-screen, Devvisor reveals everything and turns the switch off with a notice.

Two engines are selected automatically:

- **Native (macOS 27+)** — holds the menu-bar visibility restriction from the
  private `MenuBarClientCore` framework. The allow-list is rebuilt from the
  running apps each time the bar collapses, and again when an app launches
  while it is collapsed, so a newly launched app is not hidden by accident.
  The framework is resolved at runtime: if Apple removes or renames it, the
  engine reports itself unavailable instead of crashing at launch.
  macOS 27 only keeps icons of apps it knows by bundle id; a Devvisor launched
  from a build folder (rather than `/Applications`) may have its own eye icon
  hidden too. Quitting Devvisor releases the restriction and restores the full
  bar — this is the same limitation the original Hidden Bar documents.
- **Length (macOS 11–26)** — the classic Hidden Bar trick. A separator status
  item with a visible vertical rule widens to 10,000 pt, pushing every icon to
  its left off-screen; collapsing sets it back to 20 pt. The rule is a template
  image generated by `scripts/gen_icons.py`, so macOS tints it to match the
  other status items, and its tooltip explains the boundary. This needs no
  permission and no private API. Icons that appear to the right of the separator
  stay visible, which is why the per-app selection only takes effect on macOS 27
  and later.

Neither engine needs Accessibility permission or reads another app's data. The
native restriction is released when Devvisor expands the bar or quits. If a
macOS update breaks the native API, Devvisor fails open: the bar is shown in
full rather than leaving icons hidden with no way to restore them.

> This is inherently a workaround. macOS has no supported API for hiding another
> app's status item, so the native path depends on a private framework that can
> change in any macOS release. It is a local-only, unsigned build — an App Store
> build could not use either engine.

## Safety model

- Runtime allowlist (`node`, `bun`, `python`, `uvicorn`, …; editable in Settings); per-platform PID floor; never another user's process (filtered while scanning *and* before signalling).
- Before every signal: re-read PID, start time and command line; refuse on mismatch (PID reuse).
- Descendants signalled deepest-first; an allowed parent may be included, the user's shell/editor never is.
- SIGTERM, 5 s grace, SIGKILL only for survivors; Force uses an explicit action.
- Destructive actions require confirmation; volume prune is double-confirmed.
- Cleanup previews before acting, defaults to a 24-hour age filter, and only counts container data the Engine reports as unused; the quick disk readout is deliberately conservative (unreferenced images + reclaimable build cache).
- The sweeper only touches configured roots, uses each tool's own cache command, and moves project data to Trash. Project artifacts require an idle window and a clean git tree; worktrees additionally require a merged branch with no unpushed commits. Targets are re-validated immediately before execution and a running dev server blocks cleanup of its project. Dry-run mode is on by default.
- Auto cleanup is off by default and refuses to run while dry-run is on. It requires two consecutive low-storage checks, respects a cooldown, and stops once its reclaim target is met. Only the four reviewed categories can be enabled; worktrees and every high-risk target are excluded even if a settings file is hand-edited. Targets are re-validated twice (at selection and immediately before deletion), artifacts modified in the last 30 minutes are skipped, symlinks are refused, and paths must stay under a configured root or inside the home directory.
- Auto deletions are permanent but audited: each run appends a JSONL record with disk free before/after, estimated and actual bytes freed, failures, and the full manifest of removed paths. The file is bounded to the last 200 runs and survives restarts.
- Manual cleanup moves project data to the native Trash and appends a separate JSONL history (last 100 runs). Each entry records the target, path, category and action kind; only `Trash` entries offer **Undo**, which moves the item back only if it is still in Trash, the original path is free and neither side is a symlink. `Native`, `Delete`, `WorktreeRemove` and `GitGc` are recorded but marked non-restorable.
- A volume prune is double-confirmed and writes a timestamped JSON manifest of every volume the Engine reported to app-data before it runs. The manifest records metadata only — volume data is never backed up by Devvisor.
- No telemetry, no accounts, no elevated privileges. The only persisted files in app-data are the local settings envelope, the activity log, the two bounded cleanup histories and the optional volume manifests.

`cargo test -p devvisor-core` exercises these rules with a fake platform (no real signals sent).

## Phase status

- [x] Phase 0 — inputs confirmed, scaffold built, tray/popover/Quit wired
- [x] Phase 1 — four traits, generic registry, domain types, IPC skeleton, mocked-capable UI
- [x] Phase 2 — macOS sockets, process metadata, cwd, project detection, process trees, TERM→KILL
- [x] Phase 3 — 2-second poller, scoring pipeline, events, generic rendering
- [x] Phase 4 — v1 adapters with fixture-driven overlap tests (Astro/Nuxt/SvelteKit vs Vite, `next-server`)
- [x] Phase 5 — executor with PID re-check, whitelist, confirmations, tray + UI on one path
- [x] Phase 6 — Docker Engine API inventory, disk usage, stop/restart, scoped prune
- [x] Phase 7 — Linux (`/proc`) and Windows (PowerShell/Win32) platforms, cross-platform Docker client, per-OS CI
- [ ] Phase 7 validation — manual desktop checklists and local bundle builds on macOS, Linux and Windows
- [x] Phase 9 — Dev-environment sweeper: project discovery, tool caches, Trash-based project cleanup, git worktree hygiene, local policy + Settings view. First shipped on macOS; now cross-platform (see [Known limitations](#known-limitations)).
- [x] Phase 10 — Storage snapshot and low-storage auto cleanup: declarative stack registry, audit history, background worker, settings and UI
- [x] Phase 8 — TOML adapter loader: data-only schema, fixed health paths and lifecycle vocabulary, app-data folder, example file
- [x] Monitoring & history — bounded activity log, health transitions, metric history and thresholds, timeline, dependencies, process trees, ports, Start/Restore and custom actions
- [x] Podman — Docker-compatible Engine client shared with Docker, socket discovery, per-engine rows and prune actions; opt-in native libpod pods
- [x] Health & lifecycle — loopback-only probe worker with TTL cache, row status, and bounded `status`/`logs` output
- [x] Wellness — 20-20-20 eye and hourly move reminders, quiet hours, tray pause/snooze, Settings section
- [x] Cleanup transparency — plan-owned totals, per-target action/path/source details, scan/storage errors, protected projects and all-run failure disclosures
- [x] Glob exclusions — pattern-capable protected paths with substring fallback, plus a reveal action for `.devvisor-keep` roots
- [x] Manual cleanup history — bounded JSONL, full manifests and Trash-only undo
- [x] Scheduled cleanup — opt-in daily/weekly local-hour slots behind every existing safety gate
- [x] Volume inspector — read-only listing, JSON manifest export and automatic pre-prune manifest
- [x] Cross-platform sweeper — Linux/Windows cache paths and native Trash, plus the Cargo registry cache rule

### Known limitations

- Podman uses its Docker-compatible API by default. With **Settings → General → Integrations → Podman native pods** enabled, Devvisor additionally probes `/v4.0.0/libpod/pods/json` and lists pods as separate `pod` rows when it answers; the compatibility path remains the fallback. Some compatibility endpoints ignore Docker-only options (notably the build-cache `keep-storage` budget), so an estimate can differ slightly from what the Engine finally reclaims. On macOS/Windows the Podman machine socket must be running for its containers to appear.
- The **dev-environment sweeper** and the **low-storage auto sweeper** both run on macOS, Linux and Windows. Cache locations follow each OS's conventions (XDG on Linux, AppData on Windows); tools without a cache on a platform are skipped. Xcode DerivedData is macOS-only. Trash uses `~/.Trash` on macOS and the native Recycle Bin through the `trash` crate elsewhere. Cargo's registry cache has no official prune command, so its re-downloadable `.crate` archives are moved to Trash as a `safe` cache target; `registry/src` and `registry/index` are never touched so offline builds keep working. Dart's global pub cache is pruned non-interactively with `dart pub cache clean --force`; note that globally activated `pub` tools must be re-activated afterwards.
- Auto cleanup deletes reproducible artifacts permanently (with an audit manifest, not a Trash copy). If a project needs files that cannot be regenerated — for example an offline build — exclude it with `.devvisor-keep` or an exclusion string in Settings (either `\` or `/` works as a folder separator on every OS), or leave dry-run on. Stack rules live in `crates/integrations/cleanup/src/stacks.rs`: adding a new stack there makes its projects, artifacts and global caches visible to discovery, the snapshot and both cleanup modes without further code changes.
- A volume manifest is a record, not a backup: it lists metadata only, so a pruned volume's data cannot be restored from it. To protect a volume, add its name to Cleanup exclusions (plain substring or glob) before pruning. Podman's compatibility `/volumes` endpoint omits `UsageData` on some versions, in which case the inspector shows 0 bytes and says so through the engine's message.
- Undo only works for `Trash` actions and only while the item is still in the OS trash and its original path is empty. On macOS a cross-volume restore uses a plain rename and fails with a notice if the volumes differ; Finder-trashed cross-volume items are not restorable through Devvisor.
- Tray icons are generated by `scripts/gen_icons.py` into `src-tauri/icons/tray/`; regenerate them after changing the eye glyph. The bundle/Cmd+Tab icons (`src-tauri/icons/icon.*`) reuse that same eye glyph, drawn white on an indigo gradient rounded square with Apple's 50px transparent padding (on a 512px canvas) so they match the visual size of other macOS app icons. `scripts/gen_icons.py` regenerates both icon sets together.
- Restart reconstructs inline `PORT=`-style assignments and reuses cwd/argv, but cannot recover the full inherited environment; it refuses when the command can no longer be resolved.
- Project icons are discovered from a fixed list of common paths (`app/icon.png`, `public/favicon.ico`, `static/favicon.svg`, …) and cached by path + modification time. Unusual icon locations or filenames are not detected and fall back to the framework's brand mark.
- Health probes are plain-HTTP GETs to loopback addresses only; an adapter's status route must answer with the expected code (or any 2xx when it declares none). Servers whose adapter declares no route keep a `running` dot with no Health field. `status`/`logs` actions exist only for adapters that declare a command; output streams as `log_chunk` events into a bounded 1000-line tail, stops after 30 seconds or on demand, and the final snapshot remains as a fallback when a command exits at once.
- Break reminders run only while Devvisor is running and their countdowns restart on launch, on a settings save and after a snooze — last-fired times are deliberately not persisted. When an eye break and a walk are due within two minutes of each other, only the one with the longer configured break length is shown; the other is skipped for that cycle rather than replayed shortly afterwards. Equal lengths keep the walk. The same rule applies to a break that comes due while another is already on the menu bar: a shorter (or equal) break does not interrupt the running countdown — compared against the time left on it — and its notification is skipped too; a longer break may still take over. A walk is the exception: while one is on the menu bar the eye break is held regardless of the configured lengths, so it cannot fire or replace the walk, and its interval is re-anchored on every tick of the walk. That makes the eye timer start a full fresh interval when the walk finishes — on expiry or on an early dismiss — instead of firing just as the walk ends. A reminder that was due while paused, snoozed or in quiet hours is skipped rather than queued, so no backlog arrives when the gate opens. The menu-bar countdown is session-only too: it starts when the notification fires, runs for the configured break length, and ends on expiry, on a click, or when reminders are paused/snoozed. Tauri renders tray titles on macOS; Windows does not support them, so there the eye icon stays visible. The notification plugin reports permission as granted on desktop; macOS may still require allowing notifications for Devvisor in System Settings after the first display.
- Linux assumes `CLK_TCK = 100` when converting `/proc/<pid>/stat` start ticks to a wall-clock time, and reports `cpu_pct = 0.0`. Sockets whose inode cannot be mapped to a pid (permissions, kernel-owned) are skipped.
- Windows reports `cpu_pct = 0.0`, leaves `cwd` empty (restart inherits our working directory), and uses the pid as a stand-in for `pgid` (Windows has no POSIX process groups). Command-line splitting is quote-aware but does not handle `\"`/caret escapes.
- Windows process ownership comes from WMI `GetOwner`; if that call fails the process is treated as unverifiable and actions are refused. PID 4 (`System`) is never signalled.
- The Linux and Windows implementations are build-verified and unit-tested on macOS, but have **not** been run on real Linux or Windows desktops. Tray behaviour, PowerShell scripts, `taskkill` and socket attribution still need the manual checks below.

## Manual macOS checklist (Phase 7)

1. Start two Next.js apps — expect ports 3000 and 3001; stop one and confirm the other survives with no orphaned `next-server`.
2. Start a Vite app whose esbuild worker outlives its parent; stop it and confirm no worker remains.
3. Start a Nuxt app; stop it through its tree, not just the proxy.
4. Leave a stopped Docker container present; verify counts and the prune dry-run summary.
5. Confirm the terminal/editor session is never signalled.

#### Manual feature-switch checklist

1. In Settings → **General**, turn **Monitoring** off: every Home row disappears, the tray icon goes idle, the interval controls grey out, the Containers panel/header count/Cleanup segment disappear, and the memory readout opens Disk health. Disk health reports automatic cleanup as blocked.
2. Turn it back on and confirm the list refreshes immediately and the container entry points return.

#### Manual auto-cleanup checklist

1. In Settings → **Cleanup**, turn **Automatic cleanup** on with a threshold just above current free storage, set the cooldown to 1 hour and leave dry-run on (the warning beside **Dry-run mode** says automatic passes are simulated too): the Disk health status card should say it is blocked by dry-run.
2. Turn dry-run off, add a disposable project with an old `node_modules` under a configured root, and press **Run now (safe targets)**. The audit history should list the deleted path and the freed bytes, and the path should be gone (not in Trash).
3. Mark the disposable project dirty (`git status --porcelain` non-empty) and run again: it must be skipped, with the reason in the report.
4. Create a nested path from a new stack rule (for example `android/app/build`) and confirm the snapshot lists it under the right stack and the sweeper can remove it.
5. Confirm a clean, merged worktree shows in the Worktrees section but is never selected in an auto run, even if `git:worktrees` is enabled for manual cleanup.

#### Manual schedule checklist

1. In Settings → Cleanup → Automatic sweeper, choose **Daily** and a time a few minutes ahead. Confirm the Disk health status shows the next scheduled time and that nothing runs early while storage is high.
2. Let that minute pass with dry-run on: the run must be simulated and the history must say `schedule` rather than delete anything. Turn dry-run off and repeat with a disposable target to see a real scheduled pass.
3. Set the cooldown long, then force a second scheduled slot: the status must report cooling down and no second pass may start. Turn Monitoring off at a scheduled minute and confirm no pass starts until it is back on.
4. Choose **Weekly** and confirm the next scheduled time is a week later, not the next day. Set the schedule back to **Off** and confirm the next-scheduled readout disappears.

#### Manual cleanup history & undo checklist

1. Select a disposable artifact under a configured root, preview it, then clean it for real. **Cleanup → Disk health → Details → Manual runs** should show the run with a full manifest listing the path, category and action kind.
2. Expand **Full manifest** and press **Undo** on the Trash entry: the path must reappear in the project and a second Undo must fail with a notice because the original location is occupied.
3. Run a cleanup that includes a git worktree or git maintenance and confirm those entries are recorded but have no Undo button and are marked "not restorable".
4. Restart Devvisor and confirm the manual run history is still there, bounded to 100 entries with the newest first.
5. Mark a project with `.devvisor-keep`, refresh and confirm it appears under **Protected projects** in the project report, with a **Reveal** button that opens its folder in the file manager.

#### Manual volume manifest checklist

1. Open **Cleanup → Container engine → Volumes** and confirm names, drivers and sizes match `docker volume ls` / `podman volume ls`. Press **Download manifest** and verify a `volumes-manifest-<timestamp>.json` file appears in app-data listing every volume.
2. Add a volume name to Cleanup exclusions and confirm the Volumes disclosure still lists it but no prune button targets it through that exclusion path.
3. Double-confirm a volume prune with a disposable unused volume and confirm the result message names a freshly written manifest, and that the manifest lists the volume that was removed.

## Manual Podman checklist

1. With a rootless Podman socket running (or `CONTAINER_HOST` pointing at it), confirm its containers appear with the Podman mark and that stopped containers keep their row.
2. Start a `podman-compose` project; confirm its containers join the same stack as the dev server.
3. Stop and restart a container from its row and from the right-click menu.
4. Open **Cleanup** — the container-engine section heading should read "Podman cleanup", and prune previews/actions must target Podman only.
5. With Docker also running, confirm no container is listed twice and that each engine's prune only affects its own data.
6. Create a Podman pod (`podman pod create --name demo` plus a container in it). With **Settings → General → Integrations → Podman native pods** off, confirm no pod row appears. Turn it on; the pod should appear under **Home → Pods** with stop/start/restart actions and must not increment the container count. Stop a container inside the pod through its container row and confirm the pod row stays in sync.

### Manual monitoring & history checklist

1. Start and stop a dev server twice: **Activity → Timeline** should show `server-started` / `server-stopped` entries with the port, grouped by day. **Home** should show the same entries under **Recent activity**.
2. With a healthy adapter route, stop responding on that port for a few seconds: the first unhealthy probe adds an activity entry but no notification; a second consecutive one adds a health entry and, with **Notify on health change** enabled, one OS notification. A one-probe dip and recovery must not notify.
3. Set a CPU threshold of 1% for 5 seconds under Settings → General and keep a server busy: expect one `threshold` entry after the window, no repeats while it holds, and one recovery entry when it drops. Clear the thresholds afterwards.
4. Expand a server with a local Postgres/Redis dependency: **Depends on** should name it, and inside a stack the same port becomes a labelled edge. Child PID chips copy to the clipboard.
5. Open **Activity → Ports** while several servers run: the list should show port, address, owner and framework. Ask a second process to bind the same port and confirm the **conflict** badge. Use **Stop by port** on a dev server: confirm first, then verify the process is gone and that a PID whose command changed since the scan is refused.
6. Stop a server, then use **Start…** from its manifest-derived action: confirm the message states only inline `PORT=`-style environment is available, and that a project with no lockfile, known Python command or Makefile target offers no Start action.
7. Add a custom action in Settings → General with program `node`, a project root under your home directory and one argument. Confirm it appears only on servers under that root, asks for confirmation when configured, runs through the allowlist and writes a `custom-action` entry. Add an action for `sh` and confirm it is dropped on save.
8. Export activity as JSON and then **Clear local history**: the file `activity.jsonl` in app-data should be removed, the timeline empty, and new entries should start a fresh log.
9. Place a valid `*.toml` adapter in `adapters/` under app-data (see `docs/adapters/example.toml`) and restart: it should match a project by marker/command token and probe its health path. Put a file with a full URL in `health.path` or an argv array in `lifecycle` in the same folder: Devvisor must still start and record an `adapter-error` activity entry.

### Manual wellness checklist

1. In Settings → Wellness, set the eye interval to 20 minutes and the move interval to 55 minutes; confirm each arrives as its own OS notification. Then set the move interval to 61 minutes, so a walk lands one minute after an eye break: only the walk should appear, with no separate eye pop-up just before it. Set both intervals to 1 minute so they become due together: exactly one notification should appear, the walk. The eye break is skipped that cycle and nothing is replayed a minute later.
2. Set quiet hours to cover the current minute and confirm no notification appears. Wait past the window — no backlog should fire; the next nudge arrives a full interval later.
3. Use **Snooze 1 hour** from the tray, then reopen the menu: the item reads "Reminders snoozed · 1 h" and is disabled. **Pause reminders** likewise flips to **Resume reminders**.
4. Change an interval while a countdown is running and confirm the first nudge arrives a full new interval later, not immediately.
5. Restart the app and confirm the countdowns begin from the new intervals.
6. In Settings → Wellness, turn on **Notification sound** and use the two speaker buttons to preview the eye-break and move chimes. **Send test** (development builds only) should show the sample notification and play the move chime. Turn the sound back off, send another test, and confirm no chime plays.
7. Set **Eye rest** to 20 s and **Walk break** to 5 min. Trigger an eye break: the menu bar should show `0:20` instead of the eye icon and count down to `0:01`, then restore the eye icon. Trigger a walk and confirm `5:00`. Click the countdown mid-break: it should disappear, the eye icon should return, and the popover should open. Repeat with **Pause** and **Snooze 1 hour** to confirm both cancel a running countdown.
8. With the default 20-minute eye interval and a 5-minute walk, let a walk fire and watch its full countdown: no eye break should appear or take over the menu bar while it runs. When the walk ends — either at `0:01` or by clicking the countdown early — no eye break should follow straight away; the next one arrives about 20 minutes later.

### Manual menu-bar hiding checklist (macOS)

1. In Settings → Menu bar, pick one running app, then turn hiding on: that app's status icon disappears while Devvisor's eye icon and the system items stay. Turning the switch off brings the icons back.
2. Right-click the eye icon and confirm the menu reads **Show other menu bar icons**; selecting it restores every icon.
3. Turn hiding on, restart Devvisor and confirm the bar starts collapsed with the switch still on — the icons must not reappear just because the app was reopened. Turn hiding off in Settings and confirm the icons return immediately.
4. With the bar collapsed, launch an app that was not running when you collapsed it: its icon should stay visible after the resync.
5. On macOS 27, confirm the status strip reports the `native` engine; on macOS 11–26 it should report `length`, and the per-app note should explain that hiding is by position.
6. Choose at least one app to hide, restart, and confirm the eye icon remains visible and clickable, and that right-clicking it offers **Show other menu bar icons**. Devvisor checks its own status-item frame after collapsing and reveals everything if the icon left the screen.
7. Turn hiding on with an empty app selection and confirm the running apps are seeded into the list so icons actually disappear; deselect one and confirm its icon returns after the next resync.
8. ⌘-drag Devvisor's eye icon to the left of the bar separator, then try to hide the icons: the collapse must be refused with a notice explaining that the eye icon is on the hidden side, and the eye icon must stay visible. The explanation is delivered as a system notification as well as an in-app toast, so it is visible even when the popover is closed. Drag the eye back to the right and hiding works again. Devvisor also watches this while the bar is collapsed and restores the full bar if the icon is dragged into the hidden zone.
9. With hiding on, play a video full screen (any full-screen app will do) and wait at least 10 seconds. macOS hides the menu bar itself while the app is full screen — that is expected — but Devvisor must not send an "eye icon left the visible part of the menu bar" notice or turn the hiding switch off. Leave full screen and confirm the other icons are still hidden.

### Manual Linux checklist

1. With a Next.js and a Vite app running, confirm both appear with the right ports and project names.
2. Stop one and check its `next-server`/esbuild workers are gone while the other keeps running.
3. Verify a stopped Docker container is listed and that prune shows a dry-run summary.
4. Confirm processes owned by another user are not listed.
5. Confirm the tray icon, left-click popover and right-click menu behave correctly on the target desktop environment.
6. Add a disposable project under a configured root with an old `node_modules` and an npm cache. In **Cleanup → Dev environment**, confirm both targets appear with action descriptions and that cleaning a project target moves it to `~/.local/share/Trash/files` rather than deleting it permanently.
7. Press **Undo** on that manual run's Trash entry and confirm the folder returns to the project; press again and confirm the refusal notice.
8. In Settings → Cleanup, confirm Cargo, npm, pnpm, uv, pip and Go chips are available, that no Xcode DerivedData chip is shown, and that a `cache:pnpm` target resolves under `~/.local/share/pnpm/store`.

### Manual Windows checklist

1. Start a Next.js and a Vite app; confirm both appear with ports, cwd-independent names and owner names.
2. Stop one and confirm `taskkill` removed the whole tree without touching the other app.
3. With Docker Desktop running, confirm containers are discovered over `\\.\pipe\docker_engine` (or via `DOCKER_HOST`).
4. Confirm PID 4 and other-user processes are never signalled and never listed.
5. Confirm the tray icon, popover positioning and native menu work, and that no console window flashes during polling.
6. Add a disposable project under a configured root with an old `node_modules`. In **Cleanup → Dev environment**, confirm the target appears and a real clean moves it to the Windows Recycle Bin rather than deleting it permanently.
7. Press **Undo** on that manual run's Trash entry and confirm the folder returns to the project from the Recycle Bin; press again and confirm the refusal notice.
8. In Settings → Cleanup, confirm cache chips resolve under `AppData\Local` and that no Xcode/Homebrew chips are shown. Verify a glob exclusion such as `projects/**/keep*` protects a nested project folder.

## Releasing

Before the first release:

1. Generate an updater key pair with `pnpm tauri signer generate -w ~/.tauri/devvisor.key`
   and add the **private** key as the repository secret `TAURI_SIGNING_PRIVATE_KEY`
   (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if you used a password). The public
   key already in `tauri.conf.json` must match; never commit the private key.
2. Run the [manual Linux checklist](#manual-linux-checklist) on a real desktop —
   the release ships an AppImage for Linux.

For each release:

1. Bump `version` in `Cargo.toml` (workspace), `src-tauri/tauri.conf.json` and
   `package.json` (cosmetic, but it shows in build logs). Leave
   `Casks/devvisor.rb` alone: `bump-cask.yml` bumps it after the release is
   published. The cask check in *Build and Test* requires the DMGs it points at
   to exist, so a cask bumped ahead of its release would 404 and block the tag
   gate.
2. Push a `v*.*.*` tag. `release.yml` builds both macOS DMGs and the AppImage,
   then publishes `checksums.txt` and `latest.json` into a **draft** release.
3. Smoke-test the artifacts: install the DMG on a clean Mac and the AppImage on
   Ubuntu 22.04 plus one other distro, check the tray/popover/actions, and
   verify the updater against a fake patch release.
4. Publish the draft. `bump-cask.yml` then opens a PR to bump the cask.

### Manual shortcuts, surfaces and power-tool checklist (macOS)

1. With the popover hidden, press **⌘⇧D** — it opens; press again — it hides. Right-click the eye icon and confirm both *Command palette* and *Open wide window* are present.
2. Press **⌘K**: the palette opens, `⌘K` again closes it. Type a fragment of a project label and confirm pinned rows come first; arrow keys + Enter run a safe action, while Stop opens the existing confirmation sheet instead of running immediately.
3. With no text field focused press **1**, **2**, **3** to switch Home/Activity/Cleanup, then `/` to jump back to Home and focus its search. Click inside a text field and type `1` — the character must appear normally. `Escape` closes every overlay.
4. Open the wide window from the header; confirm the list and detail columns share the same rows, tokens and actions. Pin a row in the popover and verify the wide window shows it after the `settings_updated` broadcast. Confirm ⌘-Tab lists Devvisor only while the wide window is open: opening it adds a Dock icon and switcher entry, ⌘-Tab switches away and back to Devvisor, and both *Back to menu bar* and the native close button remove them again. Close both windows with their own buttons.
5. Run `devvisor-cli list`, `describe`, `status` and `export --out /tmp/devvisor.json`. Confirm `devvisor-cli stop`, `execute` and `cleanup` are refused, and that an unauthorised token gets an error. Open `devvisor://view/cleanup` and `devvisor://item/<id>` from a terminal and confirm they navigate without running an action.
6. In Settings → General, export a bundle, paste it into *Import*, preview the changed sections and cancel; then save a `work` profile, change a setting, load the profile, preview and confirm. A malformed file and a version-99 file must both be refused with a clear message. Workers restart after an applied import.
7. Keyboard-only pass: from the tray icon use Tab/Shift+Tab through views, rows, palette and sheets; every interactive element must show the focus ring and have an accessible name. With *Reduce motion* on at the OS level, transitions must not animate.

## Contributing

Contributions are welcome — bug reports, framework adapters, safety fixes, and
docs all help. There are no special rights required: fork, branch, and open a
pull request.

Useful starting points:

- Read the [safety model](#safety-model) before changing process signalling.
- Run `cargo test --workspace` for Rust tests and `pnpm test` for frontend tests;
  `cargo run -p devvisor-app --example scan` for an end-to-end inventory check.
- See the [local development loop](#local-development-loop-macos) for the full
  set of commands.
- Add a fixture under `tests/fixtures/` when adding or changing a framework
  adapter, so overlap stays covered.

Please keep changes focused, describe the behaviour you verified, and note that
actions run against real processes — test against disposable targets only.

## License

Devvisor is licensed under the [MIT License](LICENSE). You are free to use,
copy, modify, merge, publish, distribute, sublicense, and/or sell copies of it,
provided the copyright notice and permission notice are included. See
[LICENSE](LICENSE) for the full text.
