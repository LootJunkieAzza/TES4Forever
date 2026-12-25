# Oblivion: player body, first-person sleeves, stance clips and scabbards

Game: *The Elder Scrolls IV: Oblivion*. How the engine selects first-person arm
and sleeve geometry from TES4 upper-body equipment, resolves weapon stance and
idle animation layers, keeps the unseen third-person body casting shadows, and
controls scabbard visibility and holster sockets. Code:
`engine/nvf-oblivion/src/combat_render/arms.rs`,
`engine/nvf-oblivion/src/combat_render.rs`,
`engine/nvf-oblivion/src/oblivion_options.rs`,
`engine/nvforever/src/player_body.rs`,
`engine/nvforever/src/weapons.rs`.

## 1. First-person sleeve selection by joint ancestry and skin weights

- TES4 upper-body meshes do not share Fallout's dismemberment body-part
  partition scheme or consistent shape-name conventions (`UpperBody:0`,
  translated names, or unnamed shapes may hold both torso and sleeve triangles)
  `[hypothesis]`.
- **Arm joint ancestry `[design]`:** `oblivion_arm_joint` walks parent links on
  the loaded `PreparedSkeleton` and marks a bone as an arm joint when it is, or
  descends from, one of the six canonical arm nodes:
  `Bip01 L UpperArm`, `Bip01 R UpperArm`, `Bip01 L Forearm`, `Bip01 R Forearm`,
  `Bip01 L Hand`, `Bip01 R Hand`. Those six bone names are standard Gamebryo
  `Bip01` rig nodes `[hypothesis]`.
- **Per-triangle sleeve classification `[design]`:** `oblivion_arm_only_mesh`
  and `oblivion_arm_shape` classify each triangle of a skinned mesh by dominant
  positive vertex joint weight (ties resolve to non-arm). A triangle belongs to
  the arm/sleeve subset when at least two of its three vertices are dominated by
  an arm joint.
  - All arm triangles -> `ArmMesh::All`.
  - Mixed arm and torso triangles -> `ArmMesh::Mixed { arms, body }`. On the
    first-person rig (`tes4_arm_draws(..., true)`), only the `arms` subset is
    kept; on the third-person rig (`tes4_arm_draws(..., false)`), the shape is
    split into a torso draw (`body`) and an independent sleeve draw (`arms`) so
    both halves keep their own layer visibility.
  - No arm triangles or cap partition -> `ArmMesh::NoArm`.
  - Unskinned rigid attachments are kept only when attached to a resolved arm
    node; unreadable, non-triangle, or invalid-weight/index meshes fail closed
    (`ArmMesh::Unreadable`).
- **First-person body option and shadow casting `[design]`:** `ShowFirstPersonBody`
  in `oblivion_options.rs` toggles the registered `first-person-body` setting.
  When the first-person body is off (`seen.body == false`), `show_rigs` moves
  third-person meshes to `SHADOW_LAYER` while leaving `third.root` at
  `Visibility::Inherited`, so the unseen third-person body stays out of the
  first-person camera yet continues casting a shadow.

## 2. Weapon-drawn stance and locomotion clip selection

- **Moving weapon stance `[design]`:** when the player is moving in Oblivion
  without blocking/aiming and locomotion layers (`TAG_MOVE..TAG_MOVE + 4`) are
  active, `pose_rig` suppresses the standing hold clip (`moving_stance`) so the
  moving weapon locomotion clip supplies the pose.
- **Dropping redundant base idle `[design]`:** when a full-body weapon stance
  clip (`TAG_AIM..TAG_AIM + 3` with positive weight) is active in Oblivion,
  `should_drop_base_idle_for_stance` drops `TAG_IDLE` from `want` so two
  full-body idles do not blend. If a custom rig provides no stance clip,
  `TAG_IDLE` stays.
- **Active main-clip reporting `[design]`:** `select_main_body_clip` picks the
  rig's `active_clip` in priority order: highest-weight locomotion/jump/turn
  layer, else `TAG_IDLE`, else the highest-weight active stance layer
  (`TAG_AIM..TAG_AIM + 3` with positive weight). This preserves `TAG_IDLE`
  reporting when unarmed or in New Vegas while reporting the active stance clip
  (rather than `None`) when standing with a weapon drawn in Oblivion.

## 3. Scabbard visibility and weapon holster sockets

- **Scabbard nodes `[hypothesis]`:** TES4 weapon NIFs place scabbard geometry
  under nodes named `Scb` or `Scb:*` (matched case-insensitively before `:` by
  `scabbard_node`).
- **Visibility rule `[design]`:** `weapon_part_visible` omits scabbard shapes
  from the first-person rig and hides them on the third-person rig while the
  weapon is drawn (`in_hand == true`), showing them while sheathed.
- **Holster sockets `[design]`:** `oblivion_sheathe_bones` checks for
  `SideWeapon` (hip) and `BackWeapon` (back) aliases on the loaded skeleton
  before falling back to canonical and fallback holster bones (`[hypothesis]`
  that standard TES4 third-person skeletons carry `SideWeapon`/`BackWeapon`).
  `sync_oblivion_weapon_sheathe` refuses self-parenting if the resolved bone
  entity equals the weapon entity.
