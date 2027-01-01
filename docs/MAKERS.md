# Tools from makers

A tool maker gives out its tools as tables, spreadsheets and pages, each
in a layout of its own. The app reads none of them. It reads one form,
said here, and whoever turns a maker's material into that form, a person,
a script or an agent, is not trusted: `bedev_project::MakerTools` checks
every row, and a row that is unfit is said with its line and why and is
left out.

A row that is fit can be put into a library as a tool, one at a time.

## Three things a tool states, kept apart

| | What it is |
|---|---|
| Its shape | The solid the tool is, from its tip to the end of its shank. |
| Where it cuts | Which stretch of that shape may be in material, and whether its end may go into material along the axis. |
| What it is used for | Its kind. |

No length says two of them. `flute_len` is of the shape: how far from the
tip the fluted or ground part of the body runs, as the maker states it.
Where a tool cuts is its kind's own rule unless the row says otherwise
with `cuts_from`, `cuts_to` and `end`.

## The file

```
version 1
units mm

source H1(maker="Helical", from="IMPERIAL_END_MILL.dat", how=export, read="2026-12-31")
source O1(maker="OSG", from="catalogue page 36", how=parsed, read="2026-12-31")

tool Endmill(part="Helical_00182", source=H1, called="square end mill",
             dia=6.35, overall_len=76.2, shank_dia=6.35,
             flute_len=25.4, flute_count=2, sold_for="aluminum")
tool Drill(part="8692340", source=O1, dia=3.4, point=140, overall_len=86,
           shank_dia=4, flute_len=31, checked=yes)
```

| Line | Meaning |
|---|---|
| `version 1` | The version of this format the file is written in. |
| `units mm` or `units inch` | The unit the lengths are written in. Once. |
| `source Name(maker=, from=, how=, read=)` | Where a group of rows came from: the maker, the file or page, how the rows were made, and the day. `how` is `export` for the maker's own table with its fields copied, `reshaped` for a table someone rearranged, `parsed` for what was read out of something written for people, and `typed` for what was entered by hand from the tool or its box. |
| `tool Kind(...)` | One tool a maker sells. |

What stands between quotes may hold no quote, comma or bracket.

### What every tool states

| Field | Meaning |
|---|---|
| `part` | The maker's own number, between quotes. Must. |
| `source` | The name of the `source` it came from. Must. |
| `overall_len` | The whole tool, end to end. Must. |
| `shank_dia` | The diameter of the part a holder grips. Must. |
| `called` | The maker's own name for it, between quotes. It decides nothing. |
| `neck_dia`, `neck_len` | A relieved neck: its diameter, and how far from the tip it ends. Both or neither. |
| `cuts_from`, `cuts_to` | The stretch along the tool, from the tip, whose side may be in material. |
| `end` | `cuts` or `no`: whether the end may go into material along the axis. |
| `flute_count` | How many flutes. |
| `sold_for` | The material the maker sells it for, in the maker's word, between quotes. |
| `checked` | `yes` once a person has held the row against the maker's page or the tool. |

### The kinds

| Kind | Must state as well | May state as well |
|---|---|---|
| `Endmill` | `dia`, `flute_len` | `corner_radius` |
| `Ballmill` | `dia`, `flute_len` | |
| `Drill` | `dia`, `flute_len`, `point` | |
| `Reamer` | `dia`, `flute_len` | |
| `BoringBar` | `dia`, `flute_len` | |
| `Tap` | `dia`, `flute_len`, `pitch`, `hole_dia` | |
| `TSlotCutter` | `dia`, `flute_len`, `neck_dia`, `neck_len` | |
| `ChamferMill` | `dia`, `angle`, `tip_dia` | `flute_len`, `gauge_dia`, `gauge_z` |
| `CornerRounder` | `dia`, `radius`, `pilot` | `flute_len`, `effective_dia`, `gauge_z` |

A kind is one planning does something of its own with, not one a maker has
a name for: a bull nose end mill is an `Endmill` with a `corner_radius`,
and a stub drill a `Drill`. A tool no kind is for, such as a tapered end
mill or a cutter with inserts, is unfit and said to be. A `FormTool` is
not read here: nothing in this form draws its outline.

## What makes a row unfit

- Its kind is none of those above.
- It lacks a field it must state, states one twice, or states one its
  kind does not have.
- A length or a number is not more than nothing. `cuts_from` alone may be
  nothing.
- It names a `source` the text does not have.
- `flute_len` is not less than `overall_len`; `cuts_from` not less than
  `cuts_to`; `cuts_to` more than `overall_len`. `cuts_to` may be more or
  less than `flute_len`: they say different things.
- `neck_len` is not more than `flute_len` and less than `overall_len`, or
  `neck_dia` is not less than `dia`. A tap's `hole_dia` is not less than
  its `dia`.
- `corner_radius` is more than half of `dia`.
- `point` is not between 60 and 180 degrees.
- `shank_dia` is not between a quarter of `dia` and eight times it, or
  `overall_len` not between 3 and 60 times `shank_dia`. These catch a
  column read as another.
- Another row of the same maker has the same `part`. Both are unfit.

A statement that cannot be cut into its fields is a row left out as well.
The text is refused whole when its version is not read, its unit is not
said once, or a `source` does not read.

## What is said of a row that is fit

- Its source is `parsed` or `reshaped` and the row is not `checked`.
- It says where it cuts and does not leave that to its kind.
- A length is written to more places than a tool is ground to, five in
  millimetres and six in inches, as one converted twice is.

## Checking a file

```
cargo bedev tools check path/to/makers.tools
```

says each row that is unfit with its line, its `part` and why, each row
that is fit and still to be looked at, and how many rows are fit and how
many are not. It fails when a row is unfit.

## Putting a tool into the library

```
cargo bedev tools take path/to/makers.tools PART
```

writes the fit tool whose `part` is `PART` into the library
(`docs/LIBRARY.md`) as a `tool`, and says the line it wrote. Its lengths
are written in the library's unit.

| Option | Meaning |
|---|---|
| `--name T7` | The name the tool is to have. Left out, it is the first `T` and a number no tool written in the library has. |
| `--maker NAME` | The maker, where two makers have a tool of that `part`. |
| `--library PATH` | The library's file, in place of the user's own. |

What the library's tool holds of the row:

- The fields a project's tool of its kind has (`docs/PART.md`), with
  `overall_len`. A field its kind does not have there, such as a chamfer
  mill's `flute_len`, is left out and said to be.
- A `note` of its maker and the maker's number, what it is sold for, and
  `not checked` where its source was rearranged or read from a page and no
  person has checked the row.
- Nothing of how far it stands out of a holder, which no maker knows.

A chamfer mill whose row gauges no place on its cone is gauged half way
up it: `gauge_dia` and `gauge_z` are worked out from `dia`, `tip_dia` and
`angle`, and say the same cone.

What is refused, and the library left as it was:

- a `part` that no fit row has, or that is unfit, with why;
- a row that says where it cuts, which a library's tool cannot say;
- a corner rounder whose row does not state `effective_dia` and
  `gauge_z`, which a library's has;
- a name a tool written in the library has already.
