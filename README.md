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
- F1 toggles the collider overlay; F12 saves a screenshot.
- Environment flags used by the capture harness:
  `SHITSTORM_AUTOSTART`, `SHITSTORM_DEMO_INPUT`, `SHITSTORM_SCREENSHOT`,
  `SHITSTORM_SCREENSHOT_DELAY`.
- `tools/gen_assets.py` regenerates every sprite procedurally (Pillow).

## Enemy navigation

Enemies use a navmesh generated from the arena bounds and static colliders.
When adding map geometry, tag blocking entities with `NavigationObstacle` and
provide a matching `PrimitiveObstacle`; enemy movement still uses the existing
collision and line-of-sight systems, with fallback steering while the navmesh
builds or when a route is unavailable.
