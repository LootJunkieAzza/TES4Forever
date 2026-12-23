# Oblivion: where scripts live and what differs from New Vegas

Game: *The Elder Scrolls IV: Oblivion*. The records and subrecords that hold a compiled
script, and the short list of things our script code does differently for Oblivion. The
bytecode itself is described for New Vegas in [scripts.md](scripts.md) §2; this note says
how much of that is known to hold for Oblivion, which is little. Code:
`crates/fnv-script` (`decode.rs`, `oblivion.rs`, `unit.rs`), `crates/fnv-game/src/data.rs`
and `oblivion_scripts.rs`. The function numbers have their own note,
[oblivion-script-functions.md](oblivion-script-functions.md).

Source for every `[documented]` claim: xEdit's public definitions,
`Core/wbDefinitionsTES4.pas`, branch `dev-4.1.6` (https://github.com/TES5Edit/TES5Edit,
Mozilla Public License 2.0): the `SCPT`, `QUST` and `INFO` record definitions and the
shared `wbSCHR`, `wbSCROs` and `wbResultScript`. Read as documentation; nothing is
generated from it (LEGAL.md, "Sources we use").

No session has had a copy of the game: nothing here is `[observed]`. The Construction Set
wiki's and UESP's scripting pages are allowed sources and were not readable from the
session that wrote this (both answer automated requests with a bot challenge).

## 1. Where a script is stored

Three places [documented]:

| Where | What it holds |
|---|---|
| A `SCPT` record | A named script: Editor ID, header, compiled bytes, source text, the list of local variables, the list of references |
| A quest stage's log entry (`QUST`) | A result script: header, compiled bytes, source text, references. It follows the entry's flag (`QSDT`), conditions and log text |
| A dialogue response (`INFO`) | A result script, the same four parts |

A result script has no list of local variables [documented: `wbResultScript` has none].
Whether it can still use variables of the quest's script, and how they are then written
in the bytes, is not stated there [hypothesis: as in New Vegas, scripts.md §1].

Oblivion's packages (`PACK`) carry no scripts [documented: no script subrecords in
xEdit's TES4 `PACK`]; New Vegas's on-begin, on-end and on-change package scripts are not
Oblivion's ([oblivion-records.md](oblivion-records.md) §3 lists those subrecords as kept
New Vegas leftovers).

## 2. The subrecords

| Subrecord | Layout | Tag |
|---|---|---|
| `SCHR` | four unused bytes; the number of references; the size of the compiled bytes; the number of variables; the script's type as a 32-bit number: 0 object, 1 quest, 0x100 magic effect | [documented] |
| `SCHD` | an older header. In a `SCPT` record xEdit shows it before `SCHR` as unknown bytes; in the shared definition it is an alternative to `SCHR` with the same five fields and unknown bytes after them | [documented] for both readings; which occurs in the game's files is not known here |
| `SCDA` | the compiled bytes | [documented] that it is raw bytes; xEdit does not describe their content |
| `SCTX` | the source text | [documented] |
| `SLSD` | one per local variable: its index, twelve unused bytes, one byte that says whether the variable is an integer (a long or a short), unused bytes | [documented] |
| `SCVR` | the variable's name, after its `SLSD` | [documented] |
| `SCRO` | a reference the script names: a FormID | [documented] |
| `SCRV` | a reference that is one of the script's own variables: the variable's index | [documented] |

- The header has no "enabled" flag: the two bytes New Vegas uses for flags are the upper
  half of Oblivion's 32-bit type [documented]. The loader treats every Oblivion script as
  enabled (`data.rs`, by the game, not by the schema).
- A variable that is not an integer is a float or a reference [hypothesis: the yes/no
  byte only separates integers; taken from New Vegas, where one type covers both].
- The order of `SCRO` and `SCRV` entries is the order the compiled bytes number them in
  [hypothesis: as in New Vegas, scripts.md §2; xEdit keeps the list unsorted, which fits].

`schemas/oblivion/common.json` follows this table since
[oblivion-records.md](oblivion-records.md) §14.

## 3. The compiled bytes

No public description of Oblivion's compiled script bytes is cited in this repository.
What follows is what the code does, each line `[hypothesis]` unless tagged otherwise.

**Assumed the same as New Vegas** (scripts.md §2): the stream of statements, each a
16-bit code and a 16-bit length; the script-name, begin, end, set, if, elseif, else,
endif and return statements with the same codes; the expression encoding inside set and
if; the reference prefix before a call; the parameter encodings of function calls. None
of this has been checked on an Oblivion script by a session. A run of
`fnvtool script decompile` over every `SCDA` of the official plugins, with its count of
statements it could not decode, would make the container `[observed]`.

**Three things the code does differently for Oblivion:**

1. **Begin-block code `0x000D`.** For New Vegas the code reads it as the script
   extender's "function" block with a parameter list. For Oblivion it is left as an
   ordinary event block, named `OnAlarm` in `schemas/script/oblivion_overrides.json`
   [hypothesis: the entry's note counts 34 such blocks and names no source for the name].
   Which other begin-block codes Oblivion has, and whether New Vegas's table of them
   holds, is not written down.
2. **Function numbers.** 93 numbers mean another function in Oblivion; the table and how
   far it is sourced are in [oblivion-script-functions.md](oblivion-script-functions.md)
   (29 agree with xEdit's condition table, 8 disagree, 56 have no source).
3. **Trailing data after a call's parameters.** Three functions are decoded with data
   after the declared parameters: the message box (a list of format arguments, then a
   list of button texts, each a 16-bit tag, a 16-bit length and the text), the message
   function and one other (format arguments, then one 32-bit number) [hypothesis: the
   encodings are the overrides file's; its notes say they fit every call in the official
   plugins, without the method].

**Not looked at:** whether Oblivion has the statement codes New Vegas scripts never use,
how a result script addresses its quest's variables, the encoding of a reference to
another script's variable, and anything OBSE's compiler adds (OBSE is not built; its
public documentation is the only allowed source for it).

## 4. Running them

Each `[hypothesis]`, and how the code behaves:

- An object script runs its blocks on the reference it is attached to; a quest script
  runs while its quest runs; an effect script runs while the magic effect is on its
  target. The block names and when each fires are taken from New Vegas's table
  (scripts.md §7) wherever the overrides file does not say otherwise.
- A stage's result script runs when the stage is set and the entry's conditions pass; a
  response's result script runs when the response has been said.
- The functions the Oblivion code implements are in `oblivion_scripts.rs`; a function
  that exists in both games under the same number runs New Vegas's implementation. Which
  of those behave the same in Oblivion is not written down anywhere.

## 5. To settle

- With the game: the decompile run of §3; then, per begin-block code and per function,
  a script compiled in the Construction Set's editor and read back, as
  [script-functions.md](script-functions.md) did for New Vegas.
- From the Construction Set wiki (read in a browser): the list of block types, the
  variable types, and how result scripts see quest variables. Each fact then gets its
  page here.
- `SCHD`: which of xEdit's two readings the game's files show.
