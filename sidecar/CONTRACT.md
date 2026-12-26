# The sidecar contract (v1)

This file is the canonical definition of the seam between the Python
(CadQuery / OCP) sidecar and everything else — the Rust crates, the human, or
an agent reviewing proposals. The constraints: plain text / JSON over a
subprocess, diffable and inspectable, no binary blobs, no network, no
phone-home. This file is the spec.

## Invocation

```
sidecar/.venv/bin/python sidecar/import_step.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}] [--allowance MM]
    [--origin X,Y,Z] [--given PROJECT --blank WORDS]
sidecar/.venv/bin/python sidecar/import_step.py <model.step> -o <outdir>/
    --preview [--solid N]
```

argv + files, nothing else. No stdin protocol, no long-running process, no
sockets. The sidecar is a batch tool invoked per import.

The optional flags are **setup declarations** — facts about how the part
sits on the machine that only the human knows, so they are declared, never
guessed:

- `--solid N` — which solid is the part, for a multi-solid STEP (an
  assembly). Solids are numbered `S1…SM` in the kernel's deterministic
  import order. Without it, a multi-solid file **rejects** with a one-line
  per-solid inventory (id, face count, bounding box) on stderr — never a
  guess, never a merge. An out-of-range `N` rejects too. Either refusal
  also writes `refused.json` (below), which says it in fields.
- `--up A` — which **model** axis points up on the machine (default `z+`).
  The sidecar rotates that axis onto machine +Z *before* recognition, so a
  Y-up CAD export reads exactly like its Z-up twin; every reported
  coordinate and proposed feature is post-rotation (machine orientation).
  The six values cover axis-aligned setups; an arbitrary-angle tilt still
  lands in the residue face by face, with reasons (honest error).
- `--allowance MM` — how far the blank stands past every side of the
  model, the bottom with the rest (default `0`: a blank cut to size). The recognizer reads the model unchanged and places what the blank changes:
  a bore whose rim is the model's top is below the blank's top, so a plain
  drilled `_Hole` proposes from the blank top with `extent` grown by the
  allowance, and a bore with a mouth chamfer or round, or a milled `_Bore`,
  is placed by `z=` at its rim; the vertical cylindrical face that bounds
  the plan on every side (the blank's own rim) proposes, from the stretch
  that runs the whole way round up from the part bottom, as
  `F<n>_Rim CylinderBoss(…)`, the boss whose wall pass brings the blank to
  the part's diameter (a stretch that does not stand on the part bottom
  is the other setup's and lands in the residue as `rim_not_on_bottom`).
  The header of `proposed.part` and the report's `allowance` field say
  the import was made with it; without it neither file carries either.
  After the number a side of the blank can have a margin
  of its own: `top=`, `bottom=`, `x-=`, `x+=`, `y-=`, `y+=`, as in
  `1,bottom=3,x+=10`. The number is every side a word does not name;
  without it a side not named has none. This is the reading of
  bedev-import's `Allowance`, which says its allowance here with all six
  sides named, so the two never read a number apart. The recognizer reads the top's margin where it read the
  allowance; a round blank has one margin on its sides, and sides that
  differ are an error. The header and the report's `margins` field say
  them when the six are not one number.
- `--origin X,Y,Z` — the point that becomes 0,0,0. The sidecar moves the
  model there after the `--up` turn and before recognition, so every
  reported coordinate and proposed feature is measured from it. Each
  component is `model` (that axis keeps the model's own zero), a number (a
  model coordinate, after `--up`), `min`, `mid` or `max` of the blank (the
  model's box grown by `--allowance`, each side by its own margin; a prism is
  its own blank and is not grown), or `part-min`, `part-mid` or `part-max`
  of the model. `mid,mid,max` is the blank's centre and its top. Without
  the flag nothing moves and neither file says anything of an origin.
  With it the report carries `origin` (the words) and `origin_at` (the model point);
  the headers of `proposed.part` and `proposed_stock.part` say both.
  `import_stock.py` takes the same flag and must be given the same words.
  Beside `--blank` (the second setup) the words read the given blank:
  `min`, `mid`, `max` are its box, `model` keeps the earlier program's
  zero on that axis, and a number is a coordinate in that program's
  frame, turned. The blank moves with the model, and the proposal's
  `given from` line carries `at=x,y,z`, where the earlier zero now sits.
- `--given-origin X,Y,Z` — with `--blank`: the model point the earlier
  program zeroed at (its report's `origin_at`). The
  same model is read here, so after the `--up` turn it is moved by that
  point, turned the same way, into the frame the blank is written in.
  Default `0,0,0`: an earlier program at the model's own zero.
- `--given PROJECT --blank WORDS` — the second setup. The caller, which
  has the earlier program, computes its blank turned as `--up` says (any of
  the six; a quarter turn is a `Box` blank's alone, since a round on its
  side is no stock a program has) and hands it over as the stock
  statement's words, `Cylinder(dia=, h=, x=, y=, z=)` or
  `Box(w=, l=, h=, x=, y=, z=)`; `PROJECT` is the path as the `given from`
  line will name it. The sidecar reads the model unchanged and measures the
  blank's margins instead of taking an allowance (`--allowance` beside
  `--blank` is an error, and so is one flag without the other): the margin
  above the model's top places the bores as `--allowance` would, and the
  plan-bounding cylinder — the blank's rim — proposes nothing and lands in
  the residue as `rim_given`, the earlier setup's to bring to size; a
  whole-height boss the outer-profile pass made of it is withdrawn. So is
  a prism's outline: an outer profile whose walls run to the model's bottom
  proposes nothing and its walls land in the residue as `outline_given`;
  one that stops on a floor higher up is still proposed. A model
  standing outside the blank on any side is an error naming the side: the
  earlier blank turned over does not hold it, so the turn or the origin
  differs. The report carries `given` and `blank`; the header of
  `proposed.part` says both.

- `--preview` — a first look, before anything else is declared: the
  solid `--solid` names in the STEP file's own frame, its faces read for
  nothing but what they are. It writes `preview.json` (below) and
  `model.stl`, and nothing else: no recognition runs, so no report, no
  `faces.json` and no `proposed.part`. Beside any flag but `--solid` it is
  an error, since a preview is the unturned, unmoved model. A file of
  several solids is refused without `--solid`, with `refused.json`, as an
  import is; a model the mesher refuses is refused too, since the picture
  is what a preview is for. stdout: `N faces: T triangles`.

Outputs, written into `<outdir>/`:

| File            | When                | What                                        |
|-----------------|---------------------|---------------------------------------------|
| `report.json`   | on success, but not with `--preview` | the total-accounting recognition report     |
| `faces.json`    | on success, but not with `--preview` | every face's boundary and the directions it lies open from, and the walls the flat ones' loops make |
| `proposed.part` | when ≥ 1 proposal   | `feature` lines ready for human review      |
| `model.stl`     | when the mesher succeeds | the whole solid as triangles, a picture of the model |
| `preview.json`  | with `--preview`, alone with `model.stl` | the faces of the unturned solid and which triangles are each one's |

`model.stl` is a picture, not a contract: ASCII STL in the frame `--up` and
`--origin` leave the model in, facets within 0.1 mm of the surface. Nothing
is machined or measured from it, its bytes are not pinned by a golden, and a
model the mesher refuses still imports (one warning line on stderr).

stdout: a one-line summary (`N faces: P proposed, U unsupported`).
Errors: one-line stderr, nonzero exit, **no partial output files**. A
refusal the caller can act on also writes `refused.json`, and nothing else.
A refusal of the file, the setup or a flag's words exits 1 and its line
begins `error:`. `import_step.py` tells a fault apart: an exception no
check of it raised, the sidecar's own bug and never the input's, exits 3
and its line begins `fault:` and names the exception and where it was
raised. Every `--up` and every model the kernel reads either imports or
refuses; a fault is a bug to fix.

## `report.json` — schema v1

```json
{
  "schema": "bedev-recognition-report",
  "version": 1,
  "source": "block_bore.step",
  "units": "mm",
  "faces_total": 10,
  "faces": [
    {
      "id": "F1",
      "surface": "plane",
      "status": "proposed",
      "checklist_row": "1.1",
      "part": "feature F1_Top Plane(z=15.0)",
      "why": "planar, normal +Z, topmost planar face"
    },
    {
      "id": "F6",
      "surface": "cylinder",
      "status": "unsupported",
      "checklist_row": "2.4",
      "code": "cylinder_boss_uncapped",
      "reason": "cylindrical face with material inside (outside boss) not anchored by a flat +Z top cap -- a capped, domed, or stepped boss cannot graduate to Feature::Boss (CHECKLIST row 2.4)"
    },
    {
      "id": "F19",
      "surface": "plane",
      "status": "unsupported",
      "checklist_row": "1.2",
      "code": "outer_profile_candidate_wall/outer_profile_wall_not_vertical",
      "reason": "wall of refused outer-profile candidate under cap F23: outer-profile wall F16 is not vertical -- a tilted/draft wall (CHECKLIST row 1.2) or an undercut relative to the tool axis",
      "refs": ["F23", "F16"]
    }
  ]
}
```

Field meanings:

- `schema` / `version` — always `"bedev-recognition-report"` / the integer
  schema version. Consumers must check both.
- `source` — the input's **basename** (never an absolute path; see
  determinism below).
- `units` — always `"mm"` in v1: the sidecar converts at the boundary.
- `faces_total` — the body's face count from an independent traversal.
- `faces` — one entry per face, in deterministic traversal order, `id`
  assigned `F1…FN` in that order.
- `solid` / `solids_total` / `up` — optional top-level setup declarations,
  present **only when the import needed one**: `solid` (e.g. `"S1"`) and
  `solids_total` appear together when the file held more than one solid;
  `up` (e.g. `"y+"`) appears when a non-default `--up` was declared. A
  single-solid, Z-up import carries none of them.

Per-face fields:

- `surface` — the underlying surface type as reported by the kernel
  (`plane`, `cylinder`, `cone`, `sphere`, `torus`, `other` in v1; new values
  are additive).
- `status` — exactly `"proposed"` or `"unsupported"`. No third value; no
  entry may be omitted.
- `checklist_row` — a row id of the feature checklist the sidecar was
  written against (e.g. `"2.3"`), carried as a label, or `"no row"` when no
  row of it fits. That checklist is not in this repo. Required on every
  entry.
- `proposed` entries carry `part` (exactly one parseable `feature`
  *statement* — the same text that lands in `proposed.part`; a `Contour`
  block spans several physical lines, carried as one JSON string) and `why`
  (one line: the orientation/reachability evidence for the proposal).
- `unsupported` entries carry `reason` (one line naming *why* — including,
  when it applies, that the face is undercut/re-entrant relative to the tool
  axis) and `code` — the refusing check's
  name as a stable word string (never a number), enumerated under "Residue
  codes" below, so a consumer groups the residue by the check and never by
  the sentence — plus `refs`, the face ids (`"F16"`) or feature names
  (`"F6_Profile"`) the reason names, in the order the sentence names them,
  **present only when there is at least one** (never an empty list). Both
  are built from the values the sentence is formatted from, never recovered
  from it; the prose stays the human voice, unchanged.
- **Grouped proposals**: one recognized feature can be owned by several
  faces — a pocket is its floor plus its wall loop, a drilled hole is its
  wall plus its drill-point cone, and a flat-bottom bore its wall plus its
  floor. Every member face is `proposed`, repeats the shared `part`
  statement **verbatim**, and carries the optional `feature` field naming
  the group (e.g. `"F27_Pocket"`). `feature` is absent on single-face
  proposals. Repetition is deliberate: it keeps "every proposed entry
  carries `part`" true per face (totality point 4 below), and a naive
  consumer that collects `part` statements gets identical `feature` blocks
  under one name, never two that differ. `proposed.part` emits the block once, at the primary face's
  traversal position (the pocket's floor; the hole/bore's wall). The report
  carries no `primary` field: **the primary is the member whose id is the
  group name's `F<n>_` prefix** (`F27_Pocket` is floor F27's, `F8_Hole`
  wall F8's) — not the first member in traversal order, which on
  `pocket_plate` is a wall. A consumer that must place the block reads the
  prefix; every group names exactly one member this way.

## `faces.json` — schema v2

Where the report says what recognition made of each face, `faces.json`
says how each one lies: the same faces, in the same order, under the
same ids, in the frame `--up` and `--origin` leave the model in.

```json
{
 "schema": "bedev-model-faces",
 "version": 2,
 "source": "round_corners.step",
 "units": "mm",
 "box": {"max": [60.0, 40.0, 20.0], "min": [0.0, 0.0, 0.0]},
 "faces": [
  {"along": [0.0, 0.0, 1.0], "at": [12.0, 12.0, 0.0], "convex": false, "id": "F9", "open": ["z+"], "radius": 4.0, "span": [12.0, 20.0], "surface": "cylinder", "loops": [
   [
    {"across": "F11", "curve": "line", "to": [8.0, 12.0, 20.0]},
    {"across": "F3", "centre": [12.0, 12.0, 20.0], "curve": "circle", "mid": [9.171573, 9.171573, 20.0], "to": [12.0, 8.0, 20.0]},
    {"across": "F8", "curve": "line", "to": [12.0, 8.0, 12.0]},
    {"across": "F26", "centre": [12.0, 12.0, 12.0], "curve": "circle", "mid": [9.171573, 9.171573, 12.0], "to": [8.0, 12.0, 12.0]}
   ]
  ]},
  {"covered": false, "id": "F26", "normal": [0.0, 0.0, 1.0], "open": ["z+"], "surface": "plane", "walls": [{"clear": false, "clear_above": 5.0, "faces": ["F9", "F8", "F10", "F12", "F14", "F15", "F13", "F11"], "height": 8.0, "loop": 0, "side": "inside"}, {"clear": false, "faces": ["F28"], "height": 5.0, "loop": 1, "side": "outside"}], "loops": [
   [
    {"across": "F9", "centre": [12.0, 12.0, 12.0], "curve": "circle", "mid": [9.171573, 9.171573, 12.0], "to": [12.0, 8.0, 12.0]},
    {"across": "F8", "curve": "line", "to": [36.0, 8.0, 12.0]}
   ],
   [
    {"across": "F28", "centre": [24.0, 20.0, 12.0], "curve": "circle", "mid": [19.0, 20.0, 12.0], "to": [29.0, 20.0, 12.0]}
   ]
  ]}
 ]
}
```

(The example leaves out faces and edges.)

- `box` — the corners of the box that bounds the solid, along the axes,
  to three decimals.

Every face has:

- `id` and `surface` — the report's.
- `open` — the directions the face lies open from, of `x+`, `x-`, `y+`,
  `y-`, `z+` and `z-`, in that order: from points spread over the face,
  each stood a little off it, a ray along the direction meets none of the
  part. A flat face that is `covered` is not open from the direction it
  faces.
- `loops` — the face's boundary, the outer wire first, then the inner
  wires in the order of their least corners. A loop is its edges in the
  wire's order, ending with the edge that ends at the loop's least corner.
  An edge has `curve` (`line`, `circle`, `ellipse` or `other`), `to` (the
  point it ends at, where the next begins) and, when another face shares
  it, `across` (that face's id). A `circle` edge has `centre`, the centre
  of its circle, and `mid`, the point midway along it: with the edge's
  two ends they say which arc it is. An edge that ends where it begins is
  a whole circle. A loop may run either way round.

A flat face (`plane`) has as well:

- `normal` — its unit normal, pointing out of the material. A part of it
  below a millionth is written as nothing. It says the side; the plane is
  the corners'.
- `covered` — whether the part's own material stands over the face: the
  face carried along its normal past the whole part shares volume with
  the solid, or a ray along the normal from a point of the face meets the
  part.
- `outermost` — present, and `true`, when the face leans along none of the
  axes, is not `covered`, and the whole solid lies behind its plane,
  measured on the solid's surfaces and not only at its corners.
- `walls` — present when a loop of the face makes walls: every edge of the
  loop is a line or an arc of a circle, and the face across each is flat
  and square to the face, or a cylinder about a line along the face's
  normal, all of them to one side of the face. `height`, along the face's
  normal, is as far as every one of them runs whole, and is negative for
  walls that descend from the face. `loop` is the loop's place in `loops`,
  `faces` the wall faces in the loop's order, each once, and `side` the
  side of the walls that is not the part: `inside` for walls that rise
  from an outer loop or descend from an inner one, `outside` for the other
  two. `clear` says whether that side, between the walls' two ends, holds
  none of the part (inside the loop, or everywhere outside it). Where it
  does not, `clear_above` is present when part of it does: the least
  height along the face's normal, of the heights the solid has a vertex
  at, from which that side is clear up to the walls' high end. One set of
  wall faces may be found from more than one face: a pocket's from its
  floor and from the face its mouth is in. An entry may have as well:
  - `less` — for walls with `side` `inside` that are not `clear`: the
    loops, each as edges with `curve`, `to` and an arc's `centre` and
    `mid`, in the plane the walls are measured from, of what stands
    inside them, when the space inside the walls' loop and outside those
    loops, between the walls' two ends, holds none of the part. For walls
    with `side` `outside` that are not `clear` and have no `within` of
    their own: the loops of the other walls with `side` `outside` along
    the same normal that reach from at or under these walls' low end to
    at or over their high end, but those inside another of them, those
    that hold these walls' loop and those it holds, when the space
    outside all of those loops and the walls' own, between the walls' two
    ends, holds none of the part.
  - `within` — for walls with `side` `outside` that are not `clear`:
    `loop`, the loop of walls with `side` `inside` that goes round them,
    as edges in the same plane, and `high`, the height along the face's
    normal up to which the space between the two loops, from the walls'
    low end, holds none of the part. It is present when no other thing
    stands in that space, and then has no `less`. Failing that, it is
    present with `less`, the loops `less` would be that lie inside it,
    when the space between it and all of those, between the walls' two
    ends, holds none of the part. Walls that rise from rounds have it as
    `foot` says.
- `walls_beyond` — present when a loop of the face makes walls beyond its
  broken edges: every edge of the loop is a line or an arc, and the face
  across each is a wall that descends from the face, or a chamfer or a
  round between the face and such a wall. It is present as well when part
  of a loop makes walls: from where the loop leaves one flat wall to where
  it comes back to that wall, every edge is a line or an arc with a wall
  across it that rises from the face. Each entry has what an entry of
  `walls` has, the height measured from the face's plane, and:
  - `trace` — the loop the walls make, carried out to them: edges in the
    face's plane, with no `across` but where `foot` says.
  - `breaks` — one for each broken edge, and empty for a part of a loop: `face`, the chamfer or the
    round; `wall`, the wall beyond it; `kind`, `chamfer` or `round`;
    `down`, how far below the face's plane the wall begins; and `across`,
    how far beyond the face's edge the wall stands.
  - `break` — present when every wall of the set has its edge broken and
    all alike: `kind`, and `size`, a round's radius or the width of a
    chamfer that goes as far down as across. Straight edges of `trace`
    that are not broken so do not keep it away when the same break along
    them would take none of the part, as where a slope has taken the edge
    already: it then has `nothing_along`, their places in `trace`, and
    `breaks` lists only the breaks that are alike.
  - `foot` — present for walls that rise from rounds: every edge of the
    loop has across it a quarter of a cylinder or of a torus with the part
    outside it, all of one radius, between the face and such a wall.
    `radius`, and `faces`, the rounds in the loop's order. `trace` is then
    where the walls would meet the face without the rounds. The face may
    run out along straight edges of its outer loop through flat faces the
    whole part lies behind: those are in `closed`, and the edge of `trace`
    along one, and of a `within` that is that loop, has `across`.
    `height` is as far as the walls rise, or to the plane of the face
    above them whose edge they are found under, whose `breaks` and `break`
    the entry then has. `clear`, `clear_above`, `less` and `within` are
    said from `radius` above the face up, and a loop in `less` with a
    `foot` of its own is that entry's `trace`. Of walls with `side`
    `outside`, one of several things that stand on the face, `within` is
    the loop round them all and `less` the others' loops, when the space
    inside that loop and outside all of theirs holds none of the part. The
    same walls may have an entry without `foot` at another face.
  - `closed` — the walls the loop is closed along that are no walls of
    the set. A wall the face's loop comes back to cuts it in two, each
    part closed along that wall; where the wall's material is on the
    other side of a part's loop from its other walls', it only closes
    the part. The walls of part of a loop are closed along the wall the
    loop leaves and comes back to.
- `loop_beyond` — the face's outer loop carried out to the walls beyond
  its broken edges, as edges, present when the part stands over none of
  what is inside it but the inner loops the part stands on or over.
- `over` — the places in `loops` of the inner loops the part stands over
  and not on: the mouth of a pocket that something rises through.
- `ruled` — present when a loop of the face makes walls that lean
  between it and a loop of another flat face in a parallel plane, and
  makes no `walls`: every edge of the loop has across it a face, one for
  each edge and two at least, that is bounded by that edge, by an edge of
  the other face's loop and by an edge it shares with each face beside it
  in the loop, and not every one of those faces stands along the face's
  normal. The same walls are found from both faces. Each entry has
  `loop`, `faces`, `height` and `side` as an entry of `walls` has, and:
  - `to` — `face`, the other flat face's id, and `loop`, its loop's place
    in that face's `loops`.
  - `tolerance` — `RULED_TOL`, 0.01: the farthest `fit` and `off` may be
    for the faces to be the walls ruled between the two loops.
  - `fit` — the farthest any edge of the two loops lies from the line or
    arc it is drawn as. A face's two edges are drawn as one kind: as lines
    where both are lines to within the tolerance, and failing that as arcs
    that turn the same way. An arc goes through the edge's two ends, about
    the circle's own centre for a circle, moved to be as far from both
    ends, and for any other edge about the centre of the circle the edge
    lies nearest. It is measured at `FIT_SAMPLES` points of the edge.
  - `trace` and `far` — present when `fit` is within the tolerance: the
    two loops so drawn, as edges with `curve`, `to`, an arc's `centre` and
    `mid`, and `across`, the face of the walls the edge bounds. `trace` is
    in this face's plane, in its loop's order, and `far` in the other's,
    its edges paired with `trace`'s in the same order.
  - `off` — with them: the farthest any point of the faces lies from the
    walls ruled between `trace` and `far`, each point a share of the way
    along an edge of `trace` joined by a straight line to the point the
    same share of the way along its edge of `far`, along an arc the share
    of the angle it turns through. It is measured at `RULED_GRID` by
    `RULED_GRID` points of each face's parameters that are on it and at
    `FIT_SAMPLES` points along each of its edges, each across the plane
    through it parallel to the two loops'.
  - `clear` — present when `off` is within the tolerance: whether the
    side of the walls that is not the part, between the two planes, holds
    none of the part. The space is that of walls ruled between the loops
    moved `WALL_GAP` farther off the walls than `off`, and stops short of
    both planes.

A `cylinder`, a `cone` and a `torus` have as well:

- `at` and `along` — the surface's axis: a point of it and its unit
  direction. `along` is the direction whose greatest part is positive. For
  a cylinder and a cone `at` is the axis's point nearest the origin; for a
  torus it is the centre.
- `span` — the least and greatest height along the axis, from `at`, of
  the face's outer boundary.
- `convex` — whether the part is inside the surface: a boss's wall is
  convex and a hole's is not; a rounded edge is convex and the round of an
  inside corner is not.
- `radius` for a cylinder; `half_angle` for a cone, in degrees, the angle
  between its side and its axis; `major` and `minor` for a torus, the
  radius of the circle its tube runs round and the tube's own.
- `runs_out` — present on a convex cylinder that rounds the edge between
  two flat faces, meeting each along a line on its axis that the face's
  plane touches it at, when the whole part lies behind both planes and
  one of the faces is `outermost`. It says whether the corner between the
  two planes, outside the cylinder, holds none of the part when carried
  along the axis out of the box both ways: whether the round may be taken
  to go the whole length of the edge. The corner is measured `WALL_GAP`
  off the cylinder and that far past the planes.

A face on any other surface has nothing more.

Lengths are written to a millionth of a millimetre and the parts of a
direction to nine decimals. One line holds a face's own fields and one
each edge, so a change to a model reads as a change to the lines of the
faces it touched. The schema grows as the report's does: additively under
one version.

## The totality invariant (total accounting)

The residue policy is total accounting:

1. `len(faces) == faces_total ==` the actual face count of the imported body.
2. Every entry is `proposed` or `unsupported` — **no face may be silently
   dropped**, and there is no "skipped" status.
3. Every `unsupported` entry names its `checklist_row` (or `"no row"`), a
   `reason`, and a `code` from the enumeration below; `refs`, when present,
   is non-empty and every id in it is a face of the same report or a
   feature name a `proposed` entry of the same report carries.
4. Every `proposed` entry carries `part`: exactly one `feature` statement
   of `.part` text.

The sidecar asserts (1)–(3) itself before writing any output.

## Residue codes

A `code` is the name of the branch in `sidecar/import_step.py` that refused
the face — one word string per refusing check, derived from the check and
never from the sentence (words a reader can read, never a number a reader
has to look up, spelled the way this report's own keys are, `snake_case`).
Its shape is `check`, or `role/check` with exactly one slash: an outer-profile
or trim-wire candidate that fails a graduation check lands that refusal on
*every wall* of the candidate (and, for a below-top cap, on the cap), and
each such face carries the **role** it played prefixed to the inner
**check** — `outer_profile_candidate_wall/outer_profile_wall_not_vertical`
is a wall of a refused outer profile, refused because a (possibly other)
wall was not vertical. A pocket candidate's refusal stays on its floor
alone as a bare `check` (its walls keep their own classifications). Roles
never nest. The one home is `residue()` /
`Refusal.rewrap()` in the sidecar; every `code=` and `role=` spelled there
is listed here, and every one listed here is spelled there.

Roles (the prefix, when present):

| Role | The face is… |
|------|--------------|
| `outer_profile_candidate_wall` | a wall of a refused outer-profile candidate; `refs` leads with the cap |
| `outer_profile_candidate_cap` | the below-top cap of a refused outer-profile candidate |
| `trim_wire_candidate_wall` | a wall of a refused trim-wire candidate; `refs` leads with the part-bottom anchor |

Checks (the code, or the part after the slash), by the classifier that owns
them:

| Code | Row | The check that refused |
|------|-----|------------------------|
| `plane_downward` | no row | planar, normal −Z: unreachable from above |
| `plane_vertical_unanchored` | 2.2 | vertical planar wall bounding no recognized pocket floor or cap loop |
| `plane_oblique` | 1.2 | planar, neither vertical nor ±Z |
| `cylinder_axis_tilted` | 2.20 | cylinder axis not parallel to +Z |
| `cylinder_partial_unanchored` | 2.8 | partial-revolution cylinder bounding no recognized floor or cap loop |
| `cylinder_boss_uncapped` | 2.4 | material inside (a boss) with no flat +Z top cap anchoring it |
| `rim_not_on_bottom` | 2.4 | the plan-bounding cylinder (with `--allowance`) whose full-revolution stretch does not stand on the part bottom — the other setup's rim |
| `rim_given` | 2.4 | the plan-bounding cylinder on a blank given from the earlier program (`--given`): that setup's rim, standing as it left it |
| `outline_given` | 2.2 | a wall of an outer profile that runs to the model's bottom, on a blank given from the earlier program (`--given`): that setup's outline, standing as it left it |
| `cylinder_bore_capped` | no row | a bore whose axis probe above the rim is inside material |
| `sphere_partial` | no row | partial-revolution sphere (a blend/fillet) |
| `sphere_concave` | 3.1 | material outside (a bowl cavity) |
| `sphere_below_equator` | 3.3 | convex dome reaching below its equator |
| `cone_axis_tilted` | 2.20 | cone axis not parallel to +Z |
| `cone_partial` | 2.8 | partial-revolution cone |
| `cone_cavity_point_down` | 2.14 | internal cone narrowing downward (a point-down cavity) |
| `cone_cavity_undercut` | no row | internal cone widening downward |
| `cone_boss_undercut` | no row | conical boss widening upward (apex below its base) |
| `cone_frustum` | 2.12 | conical boss stopping short of the apex |
| `torus_axis_tilted` | no row | torus axis not parallel to +Z |
| `torus_partial` | no row | partial-revolution torus (a blend/fillet) |
| `torus_lip_blend` | 3.14 | full ring sharing an edge with a cylinder — a lip round on a wall, not a standing ring |
| `torus_internal` | no row | material outside the tube (an internal groove/fillet) |
| `torus_below_equator` | 3.13 | ring reaching below its equator plane |
| `edge_not_line_or_arc` | 2.5 | a boundary edge that is neither a line nor a circular arc (pocket floor or outer-profile cap loop). A wall's top boundary is the exception: the curve where a bevel's plane meets a cylindrical wall lies on the wall's own circle and is chorded at `CHORD_TOL` like an arc |
| `pocket_edge_unwalled` | no row | a floor boundary edge with no adjacent wall face |
| `pocket_wall_not_vertical` | 1.2 | a planar wall whose normal is not horizontal; `refs` the wall |
| `pocket_wall_cylinder_tilted` | 1.2 | a cylindrical wall whose axis is not +Z; `refs` the wall |
| `pocket_floor_of_bore` | 2.3 | a full-revolution bore wall whose BOTTOM is this floor (the bore proposes on its own; the part's silhouette and a bore from below are the floor's edges, not its walls); `refs` the wall |
| `pocket_wall_not_plane_or_cylinder` | no row | a wall of another surface type; `refs` the wall |
| `pocket_walls_stepped` | no row | wall tops at more than one height |
| `pocket_walls_descend` | no row | the loop's mouth is not above the floor (a plateau top) |
| `pocket_mouth_lipped` | no row | a face across a mouth-rim edge is not an upward plane (the load-bearing undercut check) |
| `pocket_capped` | no row | the probe above the mouth over the floor centroid is inside material |
| `pocket_floor_fillet_split` | 2.1 | a floor fillet (a quarter-round between the floor and a wall) that does not meet one wall along one edge, so the wall behind it cannot be read; `refs` the fillet |
| `pocket_floor_unwalled` | 1.1 | every edge of the floor falls away: nothing stands beside it |
| `pocket_open_side_bent` | 1.2 | the side the floor runs out on (a face falling away from its edge) is not one straight edge |
| `pocket_open_side_blocked` | 1.2 | the floor runs out onto a falling face, but the part stands above the floor's height past that side, so the side cannot be drawn open to the blank |
| `outer_profile_wall_not_vertical` | 1.2 | a planar wall whose normal is not horizontal; `refs` the wall |
| `outer_profile_wall_cylinder_tilted` | 1.2 | a cylindrical wall whose axis is not +Z; `refs` the wall |
| `outer_profile_wall_not_plane_or_cylinder` | no row | a wall of another surface type; `refs` the wall |
| `outer_profile_wall_inverted` | no row | a wall whose outward normal faces the loop interior; `refs` the wall |
| `outer_profile_degenerate_rim` | no row | the walls have no height below the cap |
| `outer_profile_base_rim_undercut` | no row | a face across a base-rim edge is neither an upward ledge, the part bottom, nor the wall's own underside; or the wall tops a head on a narrower neck (its own underside under its feet) that the walk down could not place and that floats above a PROPOSED floor hosting it; `refs` that floor. A head on a neck proposes down to the floor it stands over (what is under it is `under_overhang`); one whose neck stands on the part bottom proposes to its own base, its underside named as the other setup's |
| `trim_wire_edge_not_line` | no row | a top edge of the loop that is not a straight line; `refs` the wall |
| `trim_wire_open_loop` | no row | the top edges do not chain into one closed loop |
| `trim_wire_wall_inverted` | no row | a wall with material on the wrong side of its loop; `refs` the wall |
| `trim_wire_anchor_bottom` | no row | not a refusal: the part bottom on which trim wire(s) proposed — it anchors, it is never a member; `refs` the feature(s) |
| `chamfer_consumes_wall` | 1.2 | an oblique face from a floor to the surrounding plane with nothing vertical under it — a draft wall or a bevel as deep as its wall (a chamfer needs a flank under it); `refs` the face |
| `under_overhang` | no row | a face under a head that overhangs it — a wall of the neck, the head's underside, the pad the neck stands on, the pad's foot bevel: nothing from above reaches it. The head is proposed down to the floor it stands over and the program leaves the material under it standing; a foot bevel standing outside the head's outline is cleared away to the outline, and its entry says so. `refs` the head, then the floor |
| `level_obstructed` | 1.1 | a floor that is the level settled heads stand over, refused the `Plane` because faces stand above that height outside every proposed feature, and a Plane would clear through them; `refs` those faces |
| `other_setup` | no row | a face with the part's own material straight above it: from up to five points on the face, nudged off it into the void, a ray straight up meets the part every time. Nothing on this setup's tool axis reaches it, whatever a classifier made of it; the entry names the nearest face over it and the `--up` that turns the model over to look from the other side (a hidden cavity is covered from both). A proposal whose primary face is covered (a counterbore seen from the back, a void under a ceiling) is withdrawn whole, every member carrying this code. A downward plane, a face under a head and a trim wire's bottom anchor keep their own codes, which already say as much; `refs` the covering face |
| `chamfer_at_foot` | 1.2 | a bevel at a wall's FOOT — a chamfer is a top-edge break and the `.part` text has no key for it; `refs` the strip |
| `chamfer_uneven` | no row | the strips round one cap carry more than one angle (one tool cuts one angle), or the strips round one mouth do not carry one leg and one angle; `refs` the strips. Round a boss's cap the profile still proposes without a chamfer and each strip carries this entry (`refs` the other strips and the profile's primary wall); round a pocket's mouth the pocket refuses |
| `chamfer_on_no_wall` | no row | a strip on a cap's wire, at the one angle the others carry, whose foot is no wall's top edge: it cuts a corner off, its foot a point where walls meet, so no edge of the loop carries its leg and the outer-profile candidate refuses; `refs` the strips |
| `chamfer_wall_loop_open` | no row | the walls under a beveled cap do not chain into one closed loop at their tops; `refs` the strips |
| `surface_not_graduated` | no row | a surface type no classifier reads yet |

The row column is the `checklist_row` the code lands with (a role
keeps the inner check's row); it is documentation, not a second key — the
entry's own `checklist_row` is authoritative.

## The undercut co-requisite (graduation rule)

A surface type may graduate from residue to proposable **only together with
its orientation/undercut check**: undercut / re-entrancy detection lands
with recognition. The graduated types, each with its check:

- **plane** → `Plane(z=…)`: planar faces with normal +Z at the topmost
  planar height — a *height*, not a single face: a part whose top is split
  into disconnected regions (e.g. by a half-embedded ring) proposes each of
  them. Any other orientation (vertical wall, oblique, downward) is residue.
  A +Z plane BELOW the topmost height proposes as a `Plane` too when it is
  the LEVEL that heads on necks stand over: every neighbour the blank's
  silhouette, a proposed feature or a face under a head, and nothing
  standing above that height outside a proposed feature — one `Plane(z=…)`
  for every such floor at the height, the whole blank cleared to it.
  Other below-top +Z planes are pocket floors, bore floors or ledges
  (`Face`), each by its own pass.
- **cylinder** → `CylinderBore(dia=…, extent=…, x=…, y=…)`: only a full-revolution
  face with axis parallel to +Z, opening at the top, **material outside the
  surface** (a bore). A boss (material inside), tilted axis, or partial face
  is residue with the reason saying which check failed. For a graduated
  wall, **the bottom face decides hole-vs-bore semantics**: air on the axis
  past the far rim, and no upward plane across it, means a *through hole* (`_Hole`, consume with `Form` at points) —
  the rim may break out across a step onto several faces, tilted or
  vertical ones among them, and the entry lists them; an on-axis, apex-down, full-revolution
  internal cone spanning the full mouth means a *drilled blind hole*
  (`_Hole`, grouped with the cone, `extent` reaching the **tip** — what
  a `Form` at points sends there — with the included point angle reported); an
  island-free upward plane means a *milled flat-bottom bore* (`_Bore`,
  grouped with the floor, consume with `Side` — a twist drill cannot
  leave a flat bottom, so no drill run is suggested); any other bottom
  falls back to a wall-only `_Bore`, the bottom face keeping its own
  classification. A bore whose rim lies below the stock top is placed by
  `z=` at its rim, except a drilled `_Hole` with a plain mouth and open air
  straight above it to the top: that one proposes from the top, its
  `extent` the whole way down, since a drill through the blank starts
  there and the step above its rim is another feature's to cut. A hole
  with a mouth chamfer or round keeps its rim, where that mouth is; a
  milled `_Bore` keeps its rim, where its wall finish starts.
- **sphere** → `Sphere(dia=…, x=…, y=…, z=…)`: only a full-revolution convex
  face (material inside — a dome/boss) entirely at/above its equator. A
  concave bowl or a face dipping below the equator (the undercut sub-equator
  band) is residue.
- **cone** → `Cone(dia=…, height=…, x=…, y=…, z=…)`: only a full-revolution,
  axis-parallel-+Z boss (material inside), base down, with the face reaching
  the apex. Internal walls, widening-upward faces (undercut), frustums, and
  tilted axes are residue.
- **torus** → `Torus(major_dia=…, minor_dia=…, x=…, y=…, z=…)`: only a
  full-revolution, axis-parallel-+Z ring (material inside the tube) entirely
  at/above its equator plane. Internal grooves/fillets and faces reaching
  below the equator (the undercut underside) are residue.
- **face** (a below-top planar +Z face capping a recognized outer profile —
  a ledge, a step's top) → a multi-line `Face(z=…` block: one `loop` line
  and its `x y` points per wire, the OUTER wire first (wound CCW), then
  every inner wire (wound CW) — STEP's own statement of the face, carried
  over. Every edge curve is accepted and chorded at `CHORD_TOL`
  (`edge_not_line_or_arc` does not apply to a face's boundary: it is
  overhung by a tool radius or stood off from, never the surface). What
  stands on an inner
  wire proposes through its own classifier — or stays residue on its own
  faces, for the reviewer to declare.
- **chamfer** (absorbed, never a noun): a planar strip
  that is neither vertical nor ±Z, or a cone with its axis ∥ +Z, bounded
  above by a +Z plane and below by a vertical wall is that wall's edge
  break — a member of the wall's group, written as the keys
  `chamfer_depth=` (the strip's height) and `chamfer_angle=` (the included
  angle, twice the flank's angle from the vertical), on the boss whose cap it rings, the pocket whose mouth it
  rims, or the bore whose mouth cone it is. A boss's loop is then read at
  the WALLS (their top edges, chained), never at the cap's wire; a pocket's
  mouth is the bevel's top. Round a boss's cap the legs may differ edge to
  edge, and a wall may rise to the cap unbeveled:
  the feature carries the leg that runs the longest way round the loop as
  `chamfer_depth=`, and a point line carries `chamfer_depth=<leg>` where
  the leg changes from the edge before it, `chamfer_depth=0.0` where the
  edge is unbroken; every strip is a member. Strips at two angles are two
  tools' work and stay `chamfer_uneven`. The sidecar writes what the model
  measures; a print that says otherwise is typed on the feature line. A bevel that is a wall's whole
  height and a bevel at a wall's foot refuse by name (the table above).
  Strips round a boss's cap that disagree (1.0 on some edges, 1.5 on
  others — the real part's ribs) do not refuse the boss: the profile
  proposes without a chamfer, its loop still read at the walls, and each
  strip stays residue naming the bevels it saw, for the hand to break.
  Round a pocket's mouth they still refuse.
- **far mouth** (absorbed, never a noun): a cone with
  its axis on a graduated bore's, void inside, whose NARROW rim is the
  bore's bottom rim and whose WIDE rim lies in a downward plane — the far
  face — is that hole's mouth bevel seen from the wrong side: the chamfer
  the OTHER setup cuts. The hole proposes THROUGH to the far face (`_Hole`,
  its `extent` the rim to the far face, as a plain through hole's is) and
  the cone is a member of its group, its `why` naming the other setup; no
  `chamfer_depth=` is written, because this setup cannot cut it. Imported
  turned over (`--up z-`) the same cone is the near mouth's bevel and IS
  the bore's `chamfer_depth=`, so the two imports agree on the hole's
  column. A cone
  widening downward that is not a graduated bore's far mouth stays
  `cone_cavity_undercut`.
- **pocket** (grouped: floor + wall loop) → a multi-line `ProfilePocket(…)` block:
  only a below-top planar +Z floor — interior wires allowed: what stands on
  one proposes beside the pocket through its own classifier — whose
  boundary is lines/circular arcs, bounded by **vertical** walls (planes with
  horizontal normal, or partial-revolution cylinders with axis ∥ +Z) rising
  to a single mouth height, where the mouth rim adjoins upward-facing planar
  faces (**the load-bearing undercut check** — an overhanging lip puts a
  downward face at the rim, and a single-point probe alone would miss it
  when the lipped mouth is open over the floor's centroid), plus the bore's
  solid-classifier probe just above the mouth as belt and suspenders. A
  tilted wall, stepped walls, a plateau (walls descending), or a
  lipped rim all reject the *floor* into the residue naming the failed
  check; the wall faces keep their own per-face classifications. A face
  on the floor's wire is first read for what it
  IS: a full-revolution cylinder with material INSIDE it spanning the
  floor's height is the part's **silhouette** — the blank's edge, open
  beyond; the loop keeps its arc, drawn two chord tolerances PAST the
  circle, so the edge lies outside a round blank of the part's diameter
  and never on it; a full-revolution
  bore whose bottom is BELOW the floor is a **void the edge runs along**
  — the loop keeps its rim arc, and the bore
  proposes beside the pocket. Neither is a member of the group and neither
  is subject to the wall checks; the `why` names both. A floor with no
  standing wall at all — every edge the silhouette or a void's rim — is a
  bounded `Face` (the ledge's noun), open all round, with what stands on
  its inner wires proposing beside it.

An undercut face is therefore rejected at the recognition boundary by landing
in the residue with an explicit reason — never proposed, never dropped.

## `proposed.part`

Plain `.part` feature text, one `feature` statement per proposal, each
preceded by a `#` provenance comment naming the source file, face id, and
why. It is a **fragment for human review** — it has no stock/tool/run
preamble and is not runnable as-is; a human or agent accepts lines into a
real project file. This is deliberate: recognition proposes, it does not
machine.

Its shape, stated so a consumer can reproduce it: the `#` header block, a
blank line, then per proposal its `#` provenance line (`# F1: <why>
(CHECKLIST row <row>)`) and any generated `#` suggestion lines, then the
statement — proposals in the report's traversal order, a grouped block
once at its primary face — with **one blank line between proposals, a
trailing newline, and no trailing blank line**. The `#` lines are the
sidecar's voice and are NOT in the report (the report carries `part` and
`why`, never the suggestions); what the report does carry is the statement
text exactly, so a consumer's accept-all reproduces this file's statement
bytes and nothing else.

When a setup declaration shaped the import, the file header says so (a
`# solid S1 of 2 …` and/or `# imported with --up y+ …` line) — a reviewer
must see the setup the proposed coordinates assume.

Recognized **contour** proposals (pockets) propose `comp=control` on any
consuming `Side` run they suggest. The suggestion is carried as generated
`#` comment lines on every profile proposal (suggested `run Clear(…)` /
`run Side(…, comp=control)` invocations plus the one-line why), emitted
unconditionally — even a sharp-cornered boundary gets them, so the
suggestion never depends on tessellation details.

The suggested-run comments are advice to a reader. The sidecar never names
a tool.

Recognized **cylinder** proposals carry the same style of suggested-run
comments, keyed to what the bottom face proved: `run Form(points=[…])` on
`_Hole` proposals (with the tip-vs-full-diameter depth caveat on
drill-point bottoms and the breakthrough note on through holes) and
`run Side(…)` on `_Bore` proposals (with the one-line why no drill run is
suggested). The comments state `depth` from the **stock top**, as the
pocket comments do.

## Stock proposal — `import_stock.py`

The blank for a model, as one `.part` statement, and a comment saying
which of two answers it is:

```
python sidecar/import_stock.py <model.step> -o <outdir> [--up z-] [--solid N] [--allowance 1]
                                                       [--given <project> --blank <words>]
```

writes `<outdir>/proposed_stock.part`:

```
# Proposed stock from <model>.step by sidecar/import_stock.py
# (Phase 54 slice 5b): the topmost flat face's outer wire as the
# plan outline, the solid's Z extent as the height, the top as z.
stock Profile(h=20.0, z=20.0
    0.0 0.0
    120.0 0.0
    ...
)
```

The solid is selected and up-rotated exactly as `import_step.py` does,
so a stock and a target proposed from one file share a frame.

A **prism** (every face flat on top, flat on the bottom or vertical, and
the topmost face spanning the solid's whole XY extent) is its own blank:
the `stock Profile` above, whose outline is the topmost flat (+Z) face's
OUTER wire, wound CCW, circular edges chorded at `CHORD_TOL` as every
loop here is; the height is the solid's Z extent; `z` its top.

Anything else gets **the smallest blank the model fits**, one line, with
the comment above it saying so and why the model is not a prism:

```
# Proposed stock from disc_step.step by sidecar/import_stock.py:
# the smallest blank the model fits, not the model's own outline --
# its topmost flat face (z 30.0) spans ... so something stands on its
# top. Add the allowance you will cut off.
stock Cylinder(dia=120.0, h=30.0, x=0.0, y=0.0, z=30.0)
```

It is a `stock Cylinder` when one vertical cylindrical face bounds the
plan on all four sides (a disc, a ring, a round casting; `x`, `y` the
axis), a `stock Box` otherwise (`x`, `y` the low corner); `h` and `z` as
the Profile's. The size is the model's exact extent unless `--allowance`
says how far the blank stands outside it: a bounding blank then grows by
it on every side (`dia + 2a`, `h + 2a`, `z + a`; a Box's low
corner moves out by `a` too), the comment says so, and a prism — its own
blank, cut to size — is left alone with a comment saying the allowance was
not added. With a margin per side (`--allowance 1,bottom=3,x+=10`) a Box
grows by each side's own, and a Cylinder by its top, its bottom and the
one margin its sides share. A Box is the box `cargo bedev import` writes
for the same words. The stdout line names the
kind and the size. Nothing is written only when the solid cannot be
chosen (an assembly with no `--solid`), which is an error, not a
proposal.

A **second setup** (`--given <project> --blank <words>`) is the third
answer: the blank is the earlier program's turned over, as `--blank` gives
it, and the proposal is two statements — the stock, and the
`given from <project> up=<axis> [at=x,y,z]` line beside it (the blank
turned over is the blank; the earlier program's cuts are air here):

```
# Proposed stock by sidecar/import_stock.py from ../front.cam, the program
# before this one (--given): its blank turned over (up=z-), not
# measured from the model -- ... It stands 1.0 outside the model's
# plan and 0.0 above its top.
stock Cylinder(dia=120.0, h=30.0, x=0.0, y=0.0, z=0.0)
given from ../front.cam up=z-
```

The model is only checked to lie inside the blank; outside it on any side
is an error. The proposal carries both lines, so a project that takes it
whole names the earlier one without a line typed.

## DXF tool profiles — `import_dxf_profile.py`

The sidecar's second tool: custom tool/cutter profiles from DXF, under the
same ground rules — argv + files, batch, diffable text out, one-line stderr + nonzero exit + **no partial output files** on
error:

```
sidecar/.venv/bin/python sidecar/import_dxf_profile.py <profile.dxf> -o <outdir>/
```

| File          | When       | What                                          |
|---------------|------------|-----------------------------------------------|
| `profile.svg` | on success | the cutter's half-profile as one SVG `<path>` |

The output is **not a new seam**: it is the SVG form a
`tool T? FormTool(dia=..., profile="…")` line names — DXF support *is* this
conversion. The SVG carries XML provenance comments (source basename, the
consume-with tool line) and a viewer-only `scale(1 -1)` group so it reviews
upright in any SVG viewer; the profile is the path's `d` attribute alone.

Input rules (each violation rejects with the reason named, never a guess):

- entities: LINE, ARC, LWPOLYLINE (bulge arcs included) — any other
  modelspace entity rejects naming its type; no silent spline/ellipse
  approximation;
- connectivity: the entities must chain (endpoints within the linear
  tolerance) into exactly **one open polyline** — a branch point, a closed
  loop, or disconnected pieces each reject. Entity order and direction in
  the file do not matter.

Scale, position, and orientation of the drawing are not normalized here:
the profile is meant to be rescaled to the tool's declared `dia`, with
heights measured from the min-radius point (the tip), by whatever reads it.

Determinism matches the report's rules (fixed traversal, one number
formatter, arcs tessellated at the same chord tolerance, no timestamps or
absolute paths); the committed golden
(`sidecar/fixtures/form_tool.profile.golden.svg`) is the normative example.

## STEP → mesh export — `import_step_mesh.py`

The sidecar's third tool: STEP→mesh export for freeform faces. It is the
complement of recognition:
`import_step.py` proposes clean primitives for every face it can read
as an equation; this tool tessellates the **freeform** tail it cannot — the
b-spline, bézier, surface-of-revolution/extrusion, and offset faces no
equation captures — into an ASCII STL. Same ground
rules — argv + files, batch, diffable text out, one-line stderr + nonzero exit
+ **no partial output files** on error:

```
sidecar/.venv/bin/python sidecar/import_step_mesh.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}]
```

| File            | When                 | What                                          |
|-----------------|----------------------|-----------------------------------------------|
| `mesh.stl`      | on success           | the freeform faces as an ASCII STL triangle soup |
| `proposed.part` | on success           | a reviewable `feature … Mesh(file="mesh.stl")` line |

stdout: a one-line summary (`N faces: F freeform tessellated (T triangles),
A analytic skipped for recognition`).

`--solid` / `--up` are **the same setup declarations** as `import_step.py`
(same `select_solid` guard, same `UP_ROTATIONS`): a multi-solid STEP rejects
unless `--solid` picks the part, and `--up` names which model axis is up and is
rotated onto machine +Z **before** tessellation — so the mesh stands in
machine orientation, exactly as recognition's coordinates do.

The split is by surface type: a face is analytic (left for recognition) iff its
`geomType()` is `PLANE`/`CYLINDER`/`CONE`/`SPHERE`/`TORUS`; everything else is
freeform and tessellated here. **A part with no freeform face rejects** — there
is nothing to tessellate and an empty STL is never written (the error points
back at `import_step.py`). This is *not* a total-accounting report: the analytic
faces are deliberately, not silently, skipped (recognition owns them), and the
`proposed.part` header states the freeform/analytic counts so the division of
labour is on the page.

**Not a new seam.** `bedev_geom::mesh::parse_stl` reads the STL form. This
tool makes no undercut check: an overhanging freeform face is tessellated
like any other.

Determinism: `BRepMesh_IncrementalMesh` at a fixed linear + angular deflection
(`MESH_DEFLECTION_MM`, a *separate* error class from `CHORD_TOL` — the
mesh's own chord error), facets in
kernel face-traversal order, triangles in triangulation order, every number
through the shared `fmt()`. The committed golden
(`sidecar/fixtures/freeform_cap.mesh.golden.stl`) is the normative example.

## Analytic spline-of-revolution — `import_step_nurbs.py`

The sidecar's fourth tool: an *analytic* NURBS reader. It is the
**analytic counterpart** to mesh
export: where `import_step_mesh.py` tessellates a freeform revolved face and
accepts the stair-step error, this reads the **same kind of face** —
a `SURFACE_OF_REVOLUTION` whose basis curve is a b-spline — and writes its
meridian out as an *exact* `.spline` curve, with **no tessellation error**.
Same ground rules — argv +
files, batch, diffable text out, one-line stderr + nonzero exit + **no partial
output files** on error:

```
sidecar/.venv/bin/python sidecar/import_step_nurbs.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}]
```

| File               | When                 | What                                          |
|--------------------|----------------------|-----------------------------------------------|
| `meridian.spline`  | on success           | the meridian b-spline (`meridian_2.spline`, … for more than one such face) |
| `surface.patch`    | on success           | an untrimmed general b-spline patch's control net (`surface_2.patch`, …) — see "The general patch" below |
| `proposed.part`    | on success           | reviewable `feature … SplineRevolve(…)` / `SplineRevolveFunnel(…)` / `NurbsPatch(…)` line(s) |

stdout: a one-line summary (`N faces: M analytic spline-of-revolution
meridian(s) read`, extended with `+ K untrimmed b-spline patch(es)` when
patches were read).

`--solid` / `--up` are **the same setup declarations** as the other tools (same
`select_solid` guard, same `UP_ROTATIONS`): a multi-solid STEP rejects unless
`--solid` picks the part, and `--up` rotates the declared up axis onto machine
+Z **before** the meridian is read — so the curve stands in machine
orientation.

It is deliberately narrow, and every miss is an honest error (never a guess,
never a partial output): a face qualifies only if it is a **full-revolution**
`SURFACE_OF_REVOLUTION`, its basis curve is a **b-spline** (a line basis is a
cone, a circle a sphere/torus — recognition's job), and its **axis is parallel
to +Z**. A partial revolution, a tilted axis, a non-b-spline basis, or a part
with no such face all reject with the reason named — the no-such-face error
points at the other two tools. This is *not* total accounting: like mesh export,
it reads only the faces it can take and leaves the rest.

**Both orientations read.** The face's
oriented outward normal (the shared `face_normal`, the bore-wall material-side
precedent) tells them apart by its **radial component** at mid-parameters:
positive ⇒ material inside, a **cap**, proposed as `SplineRevolve(file=…, x, y,
z)` with the meridian stored apex-first; negative ⇒ the normal points into the
void, a **cavity**, proposed as `SplineRevolveFunnel(file=…, x, y)` with the
meridian stored **mouth-first** and **no z field** — the statement places the
mouth circle in the stock-top plane, so the model's mouth
height is reported in a comment for the reviewer to set the stock by. A
near-zero radial component (an axial normal — a wall that could be either) is
rejected by name, not guessed. Feature names suffix `_Cap` / `_Funnel`.

**The general patch.**
The same tool also reads a general `B_SPLINE_SURFACE` face — but **only over
its full natural domain**: the face's UV box, wire count, and area must all
match the untrimmed surface's own. A **trimmed** patch is never read as its
full rectangle (that would invent surface the part does not have, and
tessellating the trim boundary is a guess, not a reading) — it stays with
`import_step_mesh.py`, and the nothing-read error counts such faces by name.
A qualifying face must also be machinable from above (outward normal with an
upward component at mid-parameters — a downward or vertical patch is skipped
like any other non-qualifying face). The control net goes out **exactly** as
`surface.patch` (row-major `pole x y z` lines, mm, model coords — placement
`x`/`y`/`z` on the proposal default 0). Feature names suffix `_Patch`.

**Not a new seam.** `bedev_geom::nurbs::parse_spline` / `parse_patch` read
the `.spline` and `.patch` forms. The `.spline` grammar (line
oriented, `#` comments ignored):

```text
degree 3
knots 0 0 0 0 4.123 9.123 14.954 19.226 22.267 22.267 22.267 22.267
pole 0 16
pole 1.412 15.942
...
weights 1 1 1 …        # optional; absent => non-rational
```

The `(r, z)` control points are the meridian half-plane in **millimetres by
definition**, stored **top-first**: apex-first for a cap (apex on the axis
at the top, base rim at the bottom), mouth-first for a cavity (mouth rim
widest, at the top, tip at the bottom) — each envelope's canonical order
starts at its top, so one normalization serves both. The sidecar writes the
meridian as the model has it and does not test it for undercut: a cap whose
radius is not non-decreasing and height non-increasing from the apex, or a
funnel that is not the mirror of that, is the reader's to refuse.
`freeform_cap`, whose meridian bulges under, is the mesh path's fixture for
that reason.

Determinism: fixed face-traversal order, the flattened knot sequence, every
number through the shared `fmt()`. The committed goldens
(`sidecar/fixtures/spline_cap.meridian.golden.spline`, from
`sidecar/fixtures/make_spline_cap_step.py`; the cavity branch's
`sidecar/fixtures/spline_funnel.meridian.golden.spline`, from
`sidecar/fixtures/make_spline_funnel_step.py`; the patch's
`sidecar/fixtures/patch_cap.surface.golden.patch`, from
`sidecar/fixtures/make_patch_cap_step.py`) are the normative examples.

## `preview.json` — schema v1

What `--preview` writes beside `model.stl`: the faces of the solid in the
STEP file's own frame, each with the triangles of `model.stl` that are
its own, so a caller that turns the picture and finds a triangle under a
pointer knows the face. Which axis is up and the blank's allowance are
the caller's to apply: `--up`'s turn is `turn_point` in closed form, and
the blank is `box` grown by the allowance, each side by its own margin.

```json
{
 "schema": "bedev-preview",
 "version": 1,
 "source": "tilted_plate.step",
 "units": "mm",
 "solid": 1,
 "solids": 1,
 "box": {"max": [100.0, 15.0, 0.0], "min": [0.0, 0.0, -80.0]},
 "faces": [
  {"id": "F1", "normal": [-1.0, 0.0, 0.0], "surface": "plane", "triangles": [0, 2]},
  {"id": "F7", "surface": "cylinder", "triangles": [144, 228]}
 ]
}
```

(The example leaves out faces.)

- `solid` — which solid this is, `S<solid>`; `solids` — how many the
  file has.
- `box` — as `faces.json`'s, taken before the solid is meshed: the box an
  import with `--up z+` and no `--origin` writes.
- `faces` — every face, in the order and under the ids an import gives
  the same faces. `surface` is the report's word. `triangles` is
  `[start, end)` into `model.stl`'s facets in file order: each face's
  start is the end of the one before, the first starts at 0 and the last
  ends at the facet count. A face the mesher leaves without triangles has
  an empty range. A flat face has `normal`: its outward normal, a part of
  it under `SQUARE_TOL` taken as none, at unit length, to nine decimals,
  as `faces.json` writes it. A face that is not flat has none.

`model.stl` is the same bytes an import with no `--up` and no `--origin`
writes, since it is the same solid meshed the same way. Turned, the
kernel meshes it afresh: a preview turned in the caller and an import
turned in the sidecar are the same surface, not the same triangles.

## `refused.json` — schema v1

Written into `<outdir>/` on a refusal the caller can act on, before the
one-line error, and on no other run. `import_step.py`, `import_step_mesh.py`,
`import_step_nurbs.py` and `import_stock.py` write it when the setup names
no one solid of the file: none was given and the file has several, or the
`--solid N` given is not among them. The error line still says the same in
words; the file says it in fields, so a caller words it its own way.

```json
{
  "asked": 5,
  "each": [
    {"box": {"max": [60.0, 40.0, 10.0], "min": [0.0, 0.0, 0.0]}, "faces": 8, "solid": 1},
    {"box": {"max": [100.0, 20.0, 10.0], "min": [80.0, 0.0, 0.0]}, "faces": 6, "solid": 2}
  ],
  "refused": "solid",
  "schema": "bedev-refusal",
  "solids": 2,
  "version": 1
}
```

- `refused` — what was refused. `"solid"` is the one value so far.
- `asked` — the `N` of `--solid N`, or `null` when none was given.
- `solids` — how many solids the file has, `S1…S<solids>`.
- `each` — every solid of the file, in `S1…` order, so `solids` entries:
  `solid` is its number, `faces` how many faces it has, and `box` the
  corners of the box that bounds it along the axes, to three decimals, as
  `preview.json` writes its `box`. The box is of the solid as the file has
  it, since no `--up` or `--origin` has turned or moved it. A reader takes
  a file without `each` as one that lists no solids.

A caller removes any `refused.json` from `<outdir>/` before a run, so one
left by an earlier run is never taken for this one's.

## Determinism

Both outputs must be byte-identical across runs on the same input, so they
can be goldens:

- fixed face traversal order (the kernel's `TopExp_Explorer` order), ids
  assigned in that order;
- JSON with sorted keys, `indent=2`, trailing newline;
- no timestamps, no absolute paths, no environment details in either output;
- all numbers formatted through one formatting function (fixed decimals,
  no `1e-16` noise).

## Versioning

A version grows **additively only**: new optional fields and new `surface`
values may appear under it. The report and `preview.json` are at `"version": 1`. `faces.json`
is at `"version": 2`: its `walls` came to mean walls of lines and arcs,
flat and round, where version 1's were flat rectangles only, and every
face came to carry `loops` and `open`. `walls_beyond`, `loop_beyond`,
`over`, the `less` and `within` of a set of walls, a cylinder's
`runs_out` and a flat face's `ruled` are additions under it. Removing, renaming, or repurposing a
field revs the version — so does renaming a residue code, which a consumer keys
on; adding one is additive. A code a GRADUATION retires simply stops
appearing and is never reused for another meaning — a consumer keyed on it
sees fewer refusals, never a different one. The retired codes, which must
not be reused:

- `pocket_islands`
- `outer_profile_anchor_cap`
- `outer_profile_walls_stepped`

Every report golden has the `faces.json` of the same import beside it
(`*.faces.golden.json`).

The committed goldens
(`sidecar/fixtures/block_bore.report.golden.json`,
`sidecar/fixtures/quadric_boss.report.golden.json`,
`sidecar/fixtures/pocket_plate.report.golden.json` — the normative example of
grouped proposals — `sidecar/fixtures/drilled_plate.report.golden.json`, the
normative example of hole-vs-bore semantics, and
`sidecar/fixtures/assembly_pair.report.golden.json` /
`sidecar/fixtures/tilted_plate.report.golden.json`, the normative examples of
the setup-declaration fields) are the normative examples of this schema.

## What the Rust side reads

`crates/bedev-import` runs `import_step.py` and reads `report.json`,
`faces.json` and `model.stl`, with `--preview` `preview.json` and
`model.stl`, and on a refusal `refused.json`.
`bedev_geom::mesh::parse_stl` reads the STL form, and
`bedev_geom::nurbs::parse_spline` / `parse_patch` read the `.spline` and
`.patch` forms. Nothing in this repo reads `.part` text yet.
