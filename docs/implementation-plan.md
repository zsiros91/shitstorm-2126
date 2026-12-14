# SHITSTORM 2126 — Full implementation plan

Status: planned, not started  
Date: 2026-12-05  
Scope: all findings from the static-analysis review of the current working tree.


### 2. Make turrets damageable and non-blocking

- `src/turret.rs`: make `Turret` `pub(crate)`.
- `src/combat.rs:206-209`: exclude turrets from the bullet-obstacle query with `Without<Turret>`.
- `src/combat.rs:261-293`: add a turret target query and include turrets in friendly-bullet target selection.
- `src/combat.rs:395-404`: remove `Without<StaticCollider>` from `apply_damage`, add `Option<&Turret>`, and handle turret death (despawn, burst, no `EnemyKilled`).
- This fixes both turret invincibility and the bug where the player's own bullets are destroyed at the muzzle. The turret is placed 40 units ahead, the muzzle is at 23, and the turret's expanded collision radius is 17 + 4 = 21.
- Add a turret-damage ECS test if feasible; otherwise verify manually.

### 3. Validate turret placement

- `src/turret.rs:92-114`: add a `TurretPlacement` resource with a maximum count (recommend 4) and cooldown (recommend 0.25s).
- Reject placement outside arena bounds or overlapping `StaticCollider`s (walls and turrets). Use a pure validity helper and unit test.
- Place the turret to the player's side instead of directly in the aim line (for example `aim.angle + FRAC_PI_2` at 36 units) so it does not absorb forward fire.
- Decide turret ammo: reduce `TURRET_MAX_AMMO` from 1000 to roughly 240.

### 4. Add turret line of sight

- `src/turret.rs:203-209,242-254`: filter `closest_target` candidates by line of sight against statics.
- Move `line_blocked` into `collision.rs` or make it `pub(crate)` so both enemy AI and turrets can use it.
- Turret bullets should pass through turrets because turrets are no longer bullet obstacles.

### 5. Fix turret head size

- `src/turret.rs:15,140`: change `TURRET_HEAD_SIZE` to `Vec2::new(38.0, 20.0)` or remove `custom_size`. The source `turret_head.png` is 38x20; the current 40x40 square stretches it.

### 6. Fix gun rendering

- `src/player.rs:19,127-164,211-219,371-407`: recommended approach is to remove the gun render target and camera and draw the gun as a direct `PlayerGun` child sprite. Update its image, flip, position, and rotation in `player_aim_visual`.
- Fallback: raise `GUN_RENDER_SIZE` to 48; the rotated 32x30 gun needs a half-diagonal of about 21.9, which exceeds the current 20.
- Verify at all aim angles, especially diagonals.

### 7. Fix reload bar layout

- `src/ui.rs:532-546,730-737`: add a 148px track node and a child fill node.
- Update the fill width with `Val::Percent(fraction * 100)` so it resolves against 148px instead of the 176px ammo panel.
- Toggle the track's display while reloading. Add a `ReloadBarFill` component if needed.

### 8. Fix weapon-switch cooldown exploit

- `src/weapon.rs:122-124`: add `WEAPON_SWITCH_DELAY = 0.2`.
- Replace `cooldown = 0.0` with `cooldown = cooldown.max(WEAPON_SWITCH_DELAY)`.
- Keep reload cancellation explicit and extend the existing switch test to assert cooldown behavior.

### 9. Fix magazine gauge mapping

- `src/ui.rs:517,689-694`: use 30 ticks with 3px width and 2px gap; this fits 148px exactly.
- Map with ceiling: `(mag * 30 + mag_size - 1) / mag_size`.
- Factor into a pure `mag_tick_count` function with tests.

## Phase 2 — Performance

### 10. Replace per-shot tracer render targets

- `src/fx.rs:170-239`, callers `src/weapon.rs:259-268` and `src/enemy.rs:720-729`.
- Replace the 64x64 render target and `Camera2d` created per shot with a direct rotated sprite using `assets.tracer`, `custom_size(length, width)`, `FadeOut`, and `DespawnOnExit`.
- Remove the `images` parameters from `spawn_tracer`, `player_fire`, `fire_floating_monster`, and `enemy_ai`; remove now-unused render imports.
- Measure FPS before and after.

### 11. Avoid per-frame HUD text layout

- `src/ui.rs:755-765`: build each string once and assign `text.0` only when it differs.
- FPS already updates at 2 Hz; leave that as is.

### 12. Cache enemy line-of-sight

- `src/enemy.rs:503,539-545`: add `los_timer` and `los_visible` to `Enemy`; refresh visibility every ~0.2s and reuse it for `can_see` and steering.
- Avoid repeated `line_blocked` calls for all steering candidates when a navmesh path exists.
- Keep navmesh repaths staggered and measure with 40 enemies plus turret spam.

### 13. Arena startup load

- `src/arena.rs`: the LDtk project is loaded once by `bevy_ecs_ldtk` and the layout is parsed synchronously in `src/arena/map.rs` at startup.
- Measure `spawn_arena` and the first LDtk level spawn; if the hitch is noticeable, stream level spawning instead of blocking.

## Phase 3 — Caveats, docs, and polish

### 14. Remove the hard-coded DX12 backend

- `src/main.rs:63-69`: remove `backends: Some(Backends::DX12)` or set `backends: None` so wgpu selects DX12, Vulkan, or Metal.
- Test on Windows.

### 15. Fix camera scaling and zoom direction

- `src/camera.rs:11-14,76-78,91-118,166-168`.
- The current default scale is also the minimum, so the wheel can only zoom out. Allow zoom-in by lowering the minimum (for example `MIN_VIEW_SCALE = VIEW_SCALE * 0.75`) or starting at a middle scale.
- Derive the base scale from window height (for example target 240 world units) and apply a user zoom factor with clamps. Update the overlay and camera-follow code and tests.
- This also prevents 4K windows from showing outside the arena.

### 16. Add auto-pause on focus loss

- `src/states.rs:24-26`, `src/ui.rs`.
- Add a `MessageReader<WindowFocused>` system; when focus is lost while playing, set `Paused(true)`. Stay paused when focus returns until the player unpauses.
- Add an App-level test for the message handling.

### 17. Fix README mismatches

- `README.md:22`: change zoom to "Ctrl + mouse wheel".
- `README.md:58`: fix the "windowed" wording versus borderless fullscreen.
- Update weapon-switch wording if needed.

### 18. Align enemy hurtboxes and health-bar visibility

- `src/enemy.rs:179-184`, `src/combat.rs:204-226`, `src/healthbar.rs:31,49`.
- Add `Hurtbox` to enemies (for example circle 12 for the 32x32 monster) and use it for bullet targeting while keeping `Collider` for movement.
- Optionally hide hostile health bars when line of sight from the player is blocked; otherwise document that bars render above walls.

### 19. Clean up log and navmesh status tracking

- `src/logfile.rs:13-15`: rotate or truncate the log if it exceeds roughly 1MB.
- `src/enemy.rs:144-163`: prune `report_navmesh_status`'s `Local<HashMap>` entries for despawned entities.

### 20. Balance pass

- After functional fixes, tune MonsterSoldier HP, turret maximum/ammo/cooldown, and G36/AA12 damage.
- Playtest wave difficulty.

## Phase 4 — Verification

- Run `cargo fmt --check` if the repository uses rustfmt, plus `cargo check`, `cargo test`, and optional `cargo clippy`.
- Manual checks:
  - monsters take multiple shots
  - turrets take damage and die
  - the player can shoot past or at turrets
  - placement rejects walls and respects max count and cooldown
  - turret head is 38x20
  - gun is unclipped at diagonals
  - reload bar stays inside its track
  - switching weapons does not bypass fire rate
  - magazine gauge matches both weapons
  - tracer still looks correct
  - high-resolution window does not reveal outside the arena
  - alt-tab pauses the game
  - README controls match the code
- Performance checks:
  - compare FPS with tracer and casing fire
  - test 40 enemies and turret spam
  - measure startup time

## Recommended defaults

- Turrets: damageable targets, not bullet obstacles; side placement; max 4; 0.25s cooldown; 240 ammo.
- Gun: direct child sprite; fallback 48px render target.
- Monster HP: 34; keep the old 45-65% melee
- Camera: height-based base scale; allow both zoom directions.
- Auto-pause: pause on focus loss, remain paused on focus regain.
- Startup tiles: measure first; implement chunking only if the hitch is noticeable.
