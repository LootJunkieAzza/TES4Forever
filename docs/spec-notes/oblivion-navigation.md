# Oblivion: runtime navigation modes, 2.5D navmesh and steering

Game: *The Elder Scrolls IV: Oblivion*. Covers the engine-side navigation infrastructure
built atop `PGRD` path grids and Rapier physics in `crates/fnv-nav/src/{pathgrid,runtime_navmesh}.rs`
and `engine/nvf-oblivion/src/{nav,navmesh,steering}.rs`. The `PGRD` record format itself
is documented in [oblivion-pathgrid.md](oblivion-pathgrid.md), where the original game's
routing behaviour remains `[hypothesis]`.

Everything in this note is engine `[design]` infrastructure; none of it claims parity with
the unmeasured original Oblivion executable. `OblivionNavMode` defaults to `ClassicPgrd`
(preserving `main`'s exact `PathGrids::route_guided` baseline) and is wired into
`nvf_oblivion::pilot::route_with_active_mode` (called by `engine/nvforever/src/pilot.rs`),
selectable via `--oblivion-nav-mode`, `NVF_OBLIVION_NAV_MODE`, or `TES4Forever.ini`.
No player-facing settings row is exposed until live NPC AI consumes the mode.

## 1. `PathGrids` helpers (`crates/fnv-nav/src/pathgrid.rs`)

- `PathGrids::route_guided` keeps `main`'s nearest-point snapping (`512` u, then `1024` u)
  unchanged so live routing behaviour is unaffected.
- `PathGrids::connect` records portal transitions (`doors` and `transitions`) only after
  both source and destination endpoints snap onto the path grid (`door.to` valid), so
  `portals()`, `portal_edges()`, and `outgoing()` never expose unroutable `to: 0` entries
  [design].
- `PathGrids::local_approach`, `nearest_point_any`, and `nearest_connected_in_space` are
  decoupled helpers that prefer connected nodes (and same-floor connected nodes within
  `72` u / `128` u vertically in a generic two-storey interior, with `0.25` vertical weight
  fallback) and retain the closest reachable point on disconnected islands [design].

## 2. Cell-local 2.5D Runtime NavMesh (`crates/fnv-nav/src/runtime_navmesh.rs`, `engine/nvf-oblivion/src/navmesh.rs`)

- `RuntimeNavMesh` samples live static collision columns into 2.5D walkable spans, links
  cardinal neighbors within step/drop/headroom limits, runs A* with mild wall-hug penalty,
  and string-pulls paths [design].
- `OblivionRuntimeNavCache` caches interior bakes per cell and exterior bakes per chunk,
  re-baking on loaded-cell-set change or explicit reset (never rebaking on dynamic
  clutter `refs_built` bumps). `invalidate_shared_space` and `rebake_local_box` are helper
  APIs not yet automatically wired to live door/wall state changes. Exterior
  `route_in_space` queries reject endpoints outside the baked chunk bounds instead of
  snapping across an unbaked seam [design].
- `BakeConfig` defaults (`[design]`):
  - `cell_size = 48.0` (overridden to `36.0` in interiors and `64.0` in exteriors)
  - `max_step_up = 44.0` (scaled up to `72.0` if `cell_size` expands to fit `max_columns`)
  - `max_drop_down = 64.0` (scaled up to `96.0` if `cell_size` expands)
  - `min_headroom = 96.0` (overridden to `80.0` in `OblivionRuntimeNavCache`)
  - `min_walkable_normal_z = 0.62`, `merge_z_eps = 16.0`, `floor_bevel_eps = 8.0`
  - `max_columns = 4096` (`12_288` interior, `3_072` exterior)
  - `snap_radius_horiz = 384.0`, `snap_radius_vert = 112.0`,
    `fallback_snap_radius_horiz = 768.0`, `wall_hug_penalty = 1.18`

## 3. Navigation mode configuration (`engine/nvf-oblivion/src/nav.rs`, `engine/nvf-oblivion/src/pilot.rs`)

- `OblivionNavMode` defines three enum variants (`ClassicPgrd`, `Hybrid`,
  `RuntimeNavMesh`) persisted under `[Oblivion] oblivion_nav_mode` in `TES4Forever.ini`
  (writes guarded by `fnv_install::guard_write`) and overridable at startup via
  `--oblivion-nav-mode` or `NVF_OBLIVION_NAV_MODE` (precedence: CLI > env > INI >
  `ClassicPgrd`). No player-facing settings row is shown because only `--pilot` currently
  reads the mode (`docs/design/settings-page.md` §0) [design].
- `nvf_oblivion::pilot::route_with_active_mode` (called by `engine/nvforever/src/pilot.rs`)
  dispatches on `current_oblivion_nav_mode()`: `ClassicPgrd` runs pure `PGRD` routing
  (`pilot::route`), `Hybrid` applies `steering::shortcut_waypoints` over walkable physics
  ground and falls back to `OblivionRuntimeNavCache::route_multi_space` when `PGRD` cannot
  route, and `RuntimeNavMesh` routes via `OblivionRuntimeNavCache::route_multi_space`
  [design].

## 4. Physics obstacle steering (`engine/nvf-oblivion/src/steering.rs`)

- `steer_around_obstacles` probes forward and angled knee/chest rays against static
  colliders and blends soft nearby-actor crowd separation [design].
- `WhiskerParams` and attenuation defaults (`[design]`):
  - `reach = 68.0`, `knee_z = 26.0`, `chest_z = 74.0`, `max_step_up = 36.0`,
    `min_walkable_normal_z = 0.62`, `crowd_radius = 56.0`
  - `NEAR_GOAL_RAMP_DIST = 96.0`, `NEAR_GOAL_DIRECT_DIST = 48.0`

## 5. To settle

- Extend `OblivionNavMode` consumption to live NPC AI routing as well once AI pathing
  changes land.
- Compare `PGRD` snapping and door-transition behaviour against the running original
  Oblivion executable when captures are available ([oblivion-pathgrid.md](oblivion-pathgrid.md) §4).
