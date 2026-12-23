# Record schemas (schema-as-data)

(`script/` holds the script-function catalogue, not record layouts; see
`script/README.md`.)

`fnv/*.json` describe Fallout: New Vegas record layouts and `oblivion/*.json` The Elder
Scrolls IV: Oblivion's, both in the `fnv.schema/1` format
(documented at the top of `crates/fnv-esm/src/schema.rs`). They are loaded at runtime,
so a wrong layout is fixed by editing JSON, not code. What follows describes `fnv/`, down
to the paragraph headed **Oblivion**; the rules for editing at the end hold for both.

- `common.json` — shared types and subrecords whose layout is identical everywhere
- `world.json` — CELL, WRLD, LAND, LTEX, REFR, ACHR, ACRE
- `objects.json` — base objects (STAT, WEAP, ARMO, CONT, …)
- `combat.json` — PROJ, EXPL, BPTD, AMEF, ENCH, SPEL (docs/spec-notes/combat-data.md)
- `gameplay.json` — GLOB, SCPT, QUST, DIAL, INFO, NPC_, CREA, RACE, HAIR, EYES, HDPT, FACT, levelled lists, …
- `ai.json` — PACK (AI packages) and IDLM (idle markers); facts in `docs/spec-notes/packages.md`
- `audio.json` — MUSC, MSET, ALOC, ASPC (music types, media sets, media location controllers, acoustic spaces); facts in `docs/spec-notes/audio.md`
- `effects.json` — EFSH (effect shaders); facts in `docs/spec-notes/effect-shaders.md`

**Record header flags.** A record entry may name bits of its record header's flags
field (the u32 after the data size), next to `name` and `subrecords`:

```json
"KEYM": {"name": "Key", "confidence": "documented",
         "header_flags": {"bits": {"10": "Quest Item"}, "confidence": "documented",
                          "note": "source"},
         "subrecords": {}}
```

Bits are numbered from 0 (0x1) to 31; names are looked up case-insensitively
(`Schema::header_flag(sig, name)` returns the mask). The key is additive: a loader that
does not know it ignores it. The same rules apply as for layouts: only bits a source
names (xEdit's per-record flag lists, `wbFlagsList([bit, name, …])`) are listed, never
guessed ones, and bits xEdit calls "Unknown N" are left out. The flags every record
shares and that the reader needs before a schema exists (master, deleted, compressed)
stay in code (`fnv_esm::raw::record_flags`). Today: "Quest Item" (bit 10) on WEAP,
ARMO, ALCH, BOOK, KEYM, MISC, LIGH, AMMO and IMOD (sources in each entry's `note` and in
`docs/spec-notes/esm.md`).

**Provenance.** Every entry carries `confidence` and a `note` naming its source. The
current entries are `documented`: layouts were read from the xEdit project's public
definitions (`Core/wbDefinitionsFNV.pas`, `Core/wbDefinitionsCommon.pas`, branch
`dev-4.1.6`, Mozilla Public License 2.0, https://github.com/TES5Edit/TES5Edit) and
re-expressed in this project's own format; no xEdit code is included. Every layout was
then checked against the user's FNV 1.4.0.525 masters with `fnvtool esm coverage`:
zero subrecords decode with leftover bytes, and the only errors are two 2-byte QUST DATA
subrecords on records with old form versions (probably a legacy layout [hypothesis]; see
`docs/spec-notes/esm.md`).

**Oblivion (`oblivion/*.json`).** These files began as copies of the New Vegas schemas.
They are being held against xEdit's TES4 definitions (`Core/wbDefinitionsTES4.pas`, branch
`dev-4.1.6`, read as documentation) in `docs/spec-notes/oblivion-records.md`, which says
what has been compared: the record types and subrecords (the New Vegas-only ones are
removed), the actor value and skill lists, and a few structs. Entries taken from it are
`documented` and name the definition in their note. Every entry has been compared field
by field; those that differ from xEdit, or could not be compared, are listed there and
keep their earlier mark. So
every entry whose note says its layout is inherited or unused, and every `documented`
entry with no note, is marked `hypothesis` (#31): a subrecord that has the same size in
both games need not hold the same fields. Raise an entry to `documented` or `observed`
only with its source in the `note` (#31).

**Rules for editing** (also apply to agents):
- Never change a layout just to make the coverage numbers go up. A layout change needs a
  cited source or an observation that is written up in `docs/spec-notes/`.
- Unknown fields are named `unknown_N` / `unused`, never guessed.
- Subrecords that schema v1 cannot express (unions, position-dependent meaning,
  length-prefixed strings, string arrays) are left out and listed in
  `docs/design/layer1.md`; they show up as `unknown` in coverage.

Check after editing (the coverage run is the New Vegas one; the same command with
`<Data>/Oblivion.esm --schema schemas/oblivion` has not been run by a session, and its
numbers say only that sizes fit, not that the fields mean what the entries say, #31):

```
fnvtool esm coverage <Data>/FalloutNV.esm --schema schemas/fnv --max-rows 50
cargo test -p fnv-esm --release repository_schemas_load
```
