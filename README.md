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
| 1 / 2 | Take weapon slot 1 / 2 in hand |
| Mouse wheel | Switch to the other weapon |
| Ctrl + mouse wheel | Zoom in / out |
| Left mouse | Fire |
| R | Reload |
| T | Place a turret |
| Q | Pick up the nearest item or weapon (outlined, with a `Q` prompt) |
| Tab / I | Open or close the inventory (2 weapon slots + 6x5 slots) |
| G | Inventory open: drop the hovered / selected stack or weapon (Shift+G: one item) |
| E / B / C | Next to a turret: repair it / recharge its battery / refill its 5.56 ammo (hold) |
| H | Heal yourself; next to an injured partner heal them, next to a downed partner revive them (hold; uses Medkits) |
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

## Items and inventory

`src/items/` (definitions, ground items, scattering), `src/inventory/` (the 6x5 grid and
its panel) and `src/pickup/` (nearest item, `Q`, outline, prompt, "inventory full"
message). Forty items (metal scrap common, battery and the three ammo calibers medium,
medkit rare) are scattered per match on the host and replicated to the guest; a guest's `Q`
goes to the host, which decides what is picked up. The ammo calibers have equal spawn odds:
5.56x45mm, .45 ACP and 12 gauge. Stack limits live in `ItemDefs` (`src/items/defs.rs`).
Set `SHITSTORM_ITEM_SEED=<number>` for a reproducible layout. Item icons are generated
placeholders (16x16); put the final art in `assets/sprites/item_medkit.png`,
`item_battery.png`, `item_metal_scrap.png`, `item_ammo_556.png`, `item_ammo_45acp.png`
and `item_ammo_12gauge.png` and it is picked up automatically.
`G` drops the stack under the cursor (or the selected slot) and `Shift+G` drops a single item.
A dropped item merges into a matching, not-full stack lying next to it; at most 100 dropped
items exist at once (the oldest disappears). Every 45 seconds the host tops the ground back
up to forty items if fewer than 24 are left, far from the players (off-screen).
The host rate-limits each player's pickups, inventory moves and drops (`src/rate_limit.rs`).

The inventory opens as a side panel on the right, a third of the screen wide (`Tab` / `I`);
the view stops following the mouse and shooting/aiming is disabled while it is open, so the
cursor only works the panel. The slots use the largest whole-number pixel scale that fits.
Drag a slot to move a stack (onto an empty slot, a matching stack to merge, or another item to
swap); drag with the right button to move half; drop it outside the panel to throw it on the
ground. Everything is host-authoritative (a guest's moves and drops go through the same
`PlayerAction` channel as other actions). The panel is built from sections in
`src/inventory/ui.rs::spawn_panel`; add new information there.

### Weapons

A player carries two weapons (`Inventory::weapons`, slot indices 30 and 31 after the grid)
and fires the one in hand. Everyone starts with a G36 (in hand), a Kriss Vector, 5 medkits,
10 boxes of 5.56x45mm and 10 boxes of .45 ACP. An AA-12 lies at each `Item` entity
whose `type` is `Rifle` in the LDtk map. `Q` on a weapon puts it in a free weapon slot, or swaps it
for the weapon in hand, which is left where the new one was. The two weapon slots can be
swapped by dragging; weapons cannot go into the grid. A weapon can be dropped like an item,
except the last one. A weapon keeps the rounds in its magazine when switched, dropped or
picked up. Each weapon reloads only from its own caliber: the G36 uses 5.56x45mm, the Kriss
Vector uses .45 ACP and the AA-12 uses 12 gauge. A 5.56 or .45 box holds 30 rounds; a 12
gauge box holds 20 shells. Reloading draws the missing rounds from matching boxes, leaving
partially used boxes as loose rounds, and the HUD reserve shows the active weapon's remaining
inventory rounds. `src/weapon.rs::change_loadout` keeps the weapon in hand (`Weapon`) in step
with the slots.

## Turrets, healing and revives

Place a turret with `T`; it comes with a fixed G36 and eight 5.56x45mm ammo boxes (240
rounds). The turret picks the nearest enemy in range with line of sight, turns its head at
a limited rate and fires using the G36's damage, fire rate, spread and pellet count, with
its range capped by the turret's own maximum. Each shot consumes one round and some battery
charge; an empty battery or ammo pool stops it until serviced.

Hold `E` / `B` / `C` next to a turret to repair it, recharge its battery or refill its
ammo using one scrap, battery or 5.56x45mm box at a time from the player's inventory. Other
calibers do not feed a turret. Each battery item adds 25 charge and each 5.56 box adds 30
rounds, both capped at the turret's maximum; the holds stop when the turret is full.
Destroyed turrets drop three stacks of two metal scrap.

Hold `H` to heal yourself, to heal an injured
partner next to you, or to revive a downed partner. Turret repair progresses in steps of
15% of the target's maximum; healing progresses in steps of 30%. One Medkit is spent from
the healer's inventory for each completed healing step. A revive is a single 2 second hold
that spends one Medkit and brings the partner back with 40% health. Without a Medkit,
healing and revives make no progress and the partner prompt shows `NEED MEDKIT`. The
target's bar jumps and flashes when a step completes, while a grey bar over your head shows
the progress of the whole hold. Releasing the key or walking out of reach cancels the
unfinished step. A small prompt next to the target lists only the keys that would help.
The nearest turret or injured partner in reach gets a 2px `#E0E0E0` outline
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

- `cargo test` runs the game and collision unit tests. The network tests run a real host and
  guest over local UDP, including the guest's pickup, drag & drop, drop and "inventory full"
  paths.
- `cargo clippy --all-targets` should stay warning-free. `type_complexity` and
  `too_many_arguments` are allowed crate-wide (`src/main.rs`) because Bevy systems take
  their dependencies as parameters.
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

## Arena map

`assets/ldtk/survival_level_1.ldtk` is the source of truth for the arena. `bevy_ecs_ldtk`
renders the `Default_floor` and `Custom_floor` tilemaps; `src/arena/map.rs` reads the same
file at startup for gameplay data:

- every nonzero `Collisions` IntGrid cell becomes a static wall collider and a navmesh obstacle;
  the `Collisions` auto-layer tiles (wall faces and shadows, with their LDtk alpha) are also
  drawn as y-sorted sprites,
- `Wall_tops` tiles are drawn as y-sorted sprites so actors can pass in front of and behind walls,
- `Player` entities are the two spawn points (the left-most is the host),
- `Item` entities with `type = Rifle` are the AA-12 spots.

To change the map, open the `.ldtk` file in LDtk, edit the level, save, and restart the game.
The tileset path is stored relative to the project, so the atlas stays in `assets/ldtk/`.
Runtime decals (blood, scorch marks) remain sprites at `Z_DECAL`.

## Enemy navigation

Enemies use a navmesh generated from the arena bounds and static colliders.
When adding map geometry, tag blocking entities with `NavigationObstacle` and
provide a matching `PrimitiveObstacle`; enemy movement still uses the existing
collision and line-of-sight systems, with fallback steering while the navmesh
builds or when a route is unavailable. Obstacles must not move: any change to an
obstacle's `GlobalTransform` (including from animated children) rebuilds the navmesh.
That is why a turret's obstacle is a separate static entity (`TurretNavObstacle`)
rather than the turret with its rotating head.
