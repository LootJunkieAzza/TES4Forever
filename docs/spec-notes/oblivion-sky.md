# Oblivion: weather, climate and water types

Game: *The Elder Scrolls IV: Oblivion*. The records behind the sky and the water's look,
and what our code does for Oblivion that it does not do for New Vegas. New Vegas's side
is in [world-fields.md](world-fields.md) and the sky notes it points to. Code:
`crates/fnv-world/src/sky.rs`, `engine/nvforever/src/oblivion_sky.rs`. The subrecord
layouts are in `schemas/oblivion/sky.json` and were held against the same source in
[oblivion-records.md](oblivion-records.md).

Source for every `[documented]` claim: xEdit's public definitions,
`Core/wbDefinitionsTES4.pas` with the shared helpers of `Core/wbDefinitionsCommon.pas`,
branch `dev-4.1.6` (https://github.com/TES5Edit/TES5Edit, Mozilla Public License 2.0):
the `WTHR`, `CLMT`, `REGN`, `WRLD` and `WATR` definitions. Read as documentation;
nothing is generated from it.

No session has had a copy of the game: nothing here is `[observed]` by us. Where the
code says something was seen in the game's files, that is quoted as the code's statement
and tagged `[hypothesis]`.

## 1. Which weather a place has

- A worldspace names a climate (`WRLD` `CNAM`) [documented].
- A climate (`CLMT`) lists weathers, each with a chance (`WLST`) [documented].
- A region can list weathers with chances of its own (`REGN` `RDWT`) [documented].
- How the game picks among them, when it changes, and how a region's list and the
  climate's combine is not stated there. The code uses New Vegas's rules
  [hypothesis throughout].

## 2. Climate (`CLMT`)

| Subrecord | What it is |
|---|---|
| `WLST` | the weathers and their chances |
| `FNAM` | the sun's texture file |
| `GNAM` | the sun glare's texture file |
| `MODL` and its companions | a model |
| `TNAM` | timing, six bytes: sunrise begin and end, sunset begin and end, volatility, and one byte for the moons |

All `[documented]`. Two details xEdit's reading of `TNAM` gives [documented]:

- The four times are counted in steps of ten minutes: the hour is the value divided by
  six, the minutes the remainder times ten.
- The last byte holds the length of a moon phase in its low six bits, and two flags: bit
  6 for the smaller moon, bit 7 for the larger.

What volatility does is not stated [hypothesis: how often the weather changes].

## 3. Weather (`WTHR`)

| Subrecord | What it is |
|---|---|
| `CNAM`, `DNAM` | the cloud textures of the lower and the upper layer |
| `MODL` and its companions | the precipitation model |
| `NAM0` | colours: ten groups (sky upper, fog, clouds lower, ambient, sunlight, sun, stars, sky lower, horizon, clouds upper), each with a colour for sunrise, day, sunset and night |
| `FNAM` | fog distances: day near and far, night near and far |
| `HNAM` | fourteen floats of HDR settings: eye adaptation speed, blur radius and passes, emissive multiplier, target and upper luminance, bright scale and clamp, three luminance ramp values, and dimmers for sunlight, grass and trees |
| `DATA` | fifteen bytes: wind speed, the lower and upper cloud speeds, the transition delta, sun glare, sun damage, when precipitation begins to fade in and ends fading out, the same two for thunder and lightning, their frequency, a classification (pleasant, cloudy, rainy, snow), and a lightning colour |
| `SNAM` | a sound and its kind: default, precipitation, wind or thunder; may repeat |

All `[documented]`. Oblivion's weather has two cloud layers and no separate cloud
colours: New Vegas's four layers, its per-layer colour subrecord and its extra
times of day are not in xEdit's TES4 `WTHR` [documented].

Oblivion has no image space records: `IMGS` and `IMAD` are not TES4 record types
[documented]. A weather's `HNAM` is the only HDR data in these records.

## 4. What the code does for Oblivion

Each `[hypothesis]` unless tagged; these are the code's rules, with no source for what
the original does.

- **Cloud layers.** The two texture names are swapped on reading so that the code's
  first layer is Oblivion's lower one, and the two speeds are taken from `DATA`.
- **Cloud colours.** With no cloud colour subrecord, the lower layer is coloured by the
  "clouds lower" group of `NAM0` and the upper one by "clouds upper", falling back to the
  lower sky or the horizon colour when a group is empty. (The code's comment says no
  weather of the base master has New Vegas's colour subrecord.)
- **Cloud meshes.** The sky's cloud domes come from a mesh the code loads by its path in
  the game's archives; every worldspace gets the same domes, since nothing in the data
  read so far says otherwise (#54 removed a choice by worldspace name).
- **Transitions, sun glare, precipitation fades, wind:** read from `DATA` under the same
  names New Vegas uses, and applied by New Vegas's sky code.
- **Lightning:** the fade bytes, the frequency and the colour drive New Vegas's lightning
  code (`engine/nvforever/src/weather_fx.rs`), in a weather with a thunder sound or the
  rainy class.
- The HDR settings of `HNAM` and sun damage are decoded and not used by the sky or
  weather code.

## 5. Water types (`WATR`)

The record's main data is in `DATA` [documented, the full form]: eleven floats (wind
velocity and direction, wave amplitude and frequency, sun power, reflectivity, fresnel
amount, two scroll speeds, fog near and far), three colours (shallow, deep, reflection),
a texture blend byte and three unused, two groups of five floats (force, velocity,
falloff, dampner, starting size) that xEdit calls the rain and the displacement
simulator, and the damage as the last 16 bits. 102 bytes. A 2-byte form holds the
damage alone.

The code reads the raw bytes at the same offsets for the long forms, which agrees with
xEdit. For the sizes in between it has its own reading:

- Its comment lists forms of 86, 62 and 42 bytes besides 102 and 2. For anything under
  56 bytes it takes the three colours straight after the seventh float and uses fixed
  fog distances [hypothesis: xEdit's optional groups would end at other sizes; which is
  right needs the game's files].
- **Fresnel.** The stored value is turned into the engine's blend weight by a formula of
  ours, kept between 0.55 and 0.92 [hypothesis; a tuning of ours, not a rule read
  anywhere].
- **Fog above water.** A strongly negative near distance is raised to a small negative
  one, and a far distance not beyond it is replaced [hypothesis; ours, to stop the
  surface going opaque at the shore].
- **Shore fade.** With no depth falloff in the record, the surface fades over a fixed
  small fraction of the fog distance [hypothesis; ours].

A worldspace names its water type in `NAM2` and a cell in `XCWT`; a cell's water height
is `XCLW` [documented].

## 6. To settle

- With the game: a count of `WATR` `DATA` sizes and of weathers by which subrecords
  they have; that settles the old water forms.
- From UESP's pages (read in a browser): how the game picks a weather from the climate
  and the region lists, what volatility and the transition delta do, and the units of
  the cloud and wind speeds.
- The three water rules of §5 marked as ours are choices: they belong in
  `docs/owner-review.md` once someone can compare with the original.
