# SHITSTORM 2126

Top-down post-apocalyptic pixel-art shooter built with [Bevy](https://bevy.org) 0.19.1.

## Running

```bash
cargo run --release
```

The game looks for assets in this order: `$BEVY_ASSET_ROOT/assets`, the project's
`assets/` folder (development builds), then an `assets/` folder next to the
executable. A packaged build therefore needs `assets/` beside the binary.

## Controls

| Input | Action |
| --- | --- |
| WASD / arrows | Move |
| Shift | Sprint (drains stamina) |
| Mouse | Aim |
| Mouse wheel | Zoom in / out |
| Left mouse | Fire |
| R | Reload |
| T | Place a turret |
| E / B / C | Next to a turret: repair it / recharge its battery / refill its ammo (hold) |
| H | Heal yourself; next to an injured partner heal them, next to a downed partner revive them (hold) |
| Esc | Pause |
| F10 | Toggle windowed / borderless fullscreen |
| Q | Quit (while paused) |

## Online co-op

Two-player online co-op uses direct UDP connections; there is no matchmaking,
relay, NAT traversal, or dedicated server. The host runs the authoritative
simulation and the guest sends its player input.

1. Host: `MULTIPLAYER` -> `HOST GAME`, then enter the server name, a private
   non-empty invite key (any text and length; use a long, unique passphrase),
   the IP address to advertise (LAN IP for local play, public IP for internet
   play), and the UDP port (default `7777`). Press `HOST GAME`.
2. Share the host's IP and port and the exact invite key shown in the lobby with the
   other player. Treat the key as a password. For play over the internet,
   forward that UDP port on the host's router.
3. Guest: `MULTIPLAYER` -> `JOIN GAME`, enter `IP` or `IP:PORT` (the port
   defaults to `7777`) and the invite key, then press `JOIN`. Connections use
   authenticated, encrypted Netcode transport.
4. When the lobby shows both players connected, the host presses `START MATCH`.

Only one guest can join. If the guest disconnects during a run, the host keeps
playing solo and the guest returns to the lobby. Use `RETRY CONNECTION` to
rejoin while the host is still online; the guest's player state is preserved.
If the host disconnects, the guest can retry or leave the lobby. While online,
`Esc` opens the leave-match prompt instead of pausing.

## Turrets, healing and revives

Hold `E` / `B` / `C` next to a turret to repair it, recharge its battery or refill its
ammo. Hold `H` to heal yourself, to heal an injured partner next to you, or to revive a
downed partner. Only holding counts: work is done in steps, and each finished step
restores 15% of the target's maximum (the target's bar jumps and flashes), while a grey
bar over your head shows the progress of the whole hold. A revive is a single 2 second
hold and brings the partner back with 40% health. Releasing the key or walking out of
reach cancels the unfinished step. A small prompt next to the target lists only the
keys that would help. Each shot drains a turret's battery and an empty battery stops
it. The nearest turret or injured partner in reach gets a 2px `#E0E0E0` outline
(`src/interaction/`, shader in `assets/shaders/sprite_outline.wgsl`).

## Building for Windows

### From Windows

Install Rust (MSVC toolchain) plus the Visual Studio C++ build tools, then:

```bash
cargo build --release
```

Ship `target/release/shitstorm-2126.exe` together with `assets/`.

### Cross-compiling from Linux

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt-get install gcc-mingw-w64-x86-64
cargo build --release --target x86_64-pc-windows-gnu
tools/package_windows.sh
```

The last command writes `dist/shitstorm-2126-windows-x86_64.zip`, which contains
the executable and `assets/`. Unpack it anywhere and run
`shitstorm-2126.exe`; release builds open borderless fullscreen (no console).

The renderer is configured to use DirectX 12 on Windows.

## Troubleshooting

Release builds are windowed, so there is no console to read. Every run writes a
log to `%TEMP%\shitstorm-2126.log` (`$TMPDIR/shitstorm-2126.log` on Linux),
including the selected GPU adapter, asset errors and panic messages. Attach that
file when reporting a problem.

## Development

- `cargo test` runs the game and collision unit tests.
- F1 toggles the collider overlay; F3 toggles the performance overlay (frame time,
  entity counts, network throughput); F12 saves a screenshot.
- Environment flags used by the capture harness:
  `SHITSTORM_AUTOSTART`, `SHITSTORM_DEMO_INPUT`, `SHITSTORM_SCREENSHOT`,
  `SHITSTORM_SCREENSHOT_DELAY`, `SHITSTORM_PERF` (start with the performance
  overlay visible), `SHITSTORM_HOST=ip:port` and `SHITSTORM_JOIN=ip:port` (host or
  join a session on startup; the host starts the match once the guest is in, so two
  local processes can be launched for network captures).
- `tools/gen_assets.py` regenerates every sprite procedurally (Pillow).

## Profiling

The F3 overlay shows frame time (average and worst over half a second), entity,
enemy, projectile and turret counts, and, when online, round-trip time, bandwidth and
packet loss. Frame time is capped by vsync, so a steady 16.7 ms only means "within
budget"; for real headroom and per-system timings use [Tracy](https://github.com/wolfpld/tracy):

```bash
cargo run --profile profiling --features profiling
```

Start the Tracy viewer (the version matching Bevy's `tracy-client`), then connect to the
running game. The `profiling` profile is a release build that keeps symbols.

## Collision and spatial queries

Static colliders (walls, turrets) live in one spatial grid, `StaticColliders` in
`src/collision.rs`, rebuilt only when a collider is added or removed. Movement,
enemy AI, turret line of sight and bullets query it instead of scanning every collider;
`src/spatial.rs` has the grid itself. New systems that need walls should use
`StaticColliders::collect_near` or `line_blocked`.

Projectiles are replicated once at launch (`ProjectileLaunch`); clients fly them
locally, so they cost no per-tick network traffic.

## Enemy navigation

Enemies use a navmesh generated from the arena bounds and static colliders.
When adding map geometry, tag blocking entities with `NavigationObstacle` and
provide a matching `PrimitiveObstacle`; enemy movement still uses the existing
collision and line-of-sight systems, with fallback steering while the navmesh
builds or when a route is unavailable.
