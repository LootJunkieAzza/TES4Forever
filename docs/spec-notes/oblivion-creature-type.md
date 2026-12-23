# Oblivion: a creature's kind

What kind of creature a `CREA` record is, in The Elder Scrolls IV: Oblivion's plugins.

## The field

The first byte of a `CREA` record's `DATA` subrecord is the creature's type, an
enumeration of six values: 0 creature, 1 daedra, 2 undead, 3 humanoid, 4 horse, 5 giant
`[documented: xEdit Core/wbDefinitionsTES4.pas (TES5Edit/TES5Edit, branch dev-4.1.6,
MPL-2.0), CREA record, DATA "Creature Data", field "Type"]`. The bytes after it are the
combat, magic and stealth skills, the soul level, an unused byte and the health, as
`schemas/oblivion/gameplay.json` already had them.

The schema named this byte `unknown`; it is now `type`, the name the loader reads for
New Vegas creatures too (`ActorDef::creature_type`). The numbers mean different things in
the two games, so code compares them only with its own game's constants
(`fnv_game::oblivion_systems::TES4_CREATURE_UNDEAD`, `TES4_CREATURE_HORSE`).

## What the engine does with it

- A creature of type 4 can be ridden: activating it mounts it `[hypothesis]`. That the
  original decides "can be ridden" by this field alone, and not also by the skeleton or a
  flag, has not been checked in the original.
- A creature of type 2 counts as undead for effects that ask (turn undead)
  `[hypothesis]`: the same caveat.
- Whether a creature is a ghost is not this field. Nothing sets it yet.

No value of any record is copied here: the field is read from the load order at run time.
