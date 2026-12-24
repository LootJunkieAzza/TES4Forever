# Oblivion opening locations and scripted character menus

Game: The Elder Scrolls IV: Oblivion. Scope: nvf-play game_start, script,
script_hud and chargen, and fnv-game game and oblivion_scripts. The
[New Vegas opening](new-game-start.md) keeps its separate rules.

- [design] Read sCharGenQuest and SStartingCell from the run configuration.
  Explicit engine keys take precedence over imported settings. Resolve the
  configured quest in the winning load order, by Editor ID or full FormID.
- [hypothesis] A direct SetInCharGen followed by player MoveTo in a QUST
  stage result can identify an opening placement. See [Oblivion scripts](oblivion-scripts.md)
  for script ownership and [world records](oblivion-world.md) for placed references.
  This pattern is not a requirement on a plugin's choice of opening quest.
- [design] Prefer a unique destination of the selected quest. Respect an
  explicit interior and its arrival marker. Without a configured cell, a
  valid quest lacking a destination may use the unique inferred opening
  placement for position only. If no quest provides a placement, allow one
  unambiguous interior COC marker. Log the fallback. Do not run another
  quest or stage. With no usable position, report the missing setting
  instead of picking a cell by iteration order.
- [design] SetInCharGen changes state. Only a script menu instruction requests
  character creation. Class and birthsign use private dispatch codes 0xE002
  and 0xE003, continuing the internal chargen convention. They are not native
  MenuMode assignments. The race menu uses the existing engine route.
- [design] A script choice waits for an explicit button. Escape supplies no
  answer and leaves the box open. GetButtonPressed consumes a valid reply
  once. Ending a quest releases only its own control holds.
- [design] When quest messages are enabled, a TES4 journal update uses a
  blocking, single-button box if `modal_message_boxes` is on and
  `answer_ok_boxes` is off. Otherwise it uses a five-second corner notice.
  Oblivion journal updates now default to blocking parchment modal boxes
  (`modal_message_boxes = true`, `answer_ok_boxes = false`), replacing
  `main`'s corner notices. The winning quest supplies the title and log, and
  the engine supplies the "Quest Updated" prefix and "Continue" label as UI
  wording. Journal boxes use the non-script `journal:<quest>` owner
  namespace (excluded from `unread_box_replies`), so pressing "Continue"
  never populates `GetButtonPressed` for a later script choice.
