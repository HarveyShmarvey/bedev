# The Python (CadQuery / OCP) sidecar

A Python (CadQuery / OCP) process that reads a STEP file and writes files:
(a) a total-accounting recognition report and (b) proposed `.part` feature
text for a human or agent to review. OpenCascade stays in the sidecar and no
kernel type crosses into Rust (see `docs/ARCHITECTURE.md`). The sidecar never
machines anything — recognition proposes.

**Cost, stated up front:** the virtualenv is **about 1.5 GB installed**
(CadQuery + OCP wrap the full OCCT kernel). It is needed **only** to run the
sidecar. The tests that run the sidecar are marked slow and need the
environment installed.

## Setup

Once: `sh sidecar/setup.sh` (or `powershell -ExecutionPolicy Bypass -File sidecar\setup.ps1`
on Windows) finds Python 3.11, makes the venv and installs the stack. By hand
it is the two lines below.

Python **3.11** (the pinned stack installs from wheels there — no compiler):

```
python3.11 -m venv sidecar/.venv
sidecar/.venv/bin/pip install -r sidecar/requirements.txt
```

On Windows the venv puts its binaries under `Scripts\` instead of `bin/`
(`sidecar\.venv\Scripts\python.exe`); every `sidecar/.venv/bin/python` below
reads that way there.

`pip install` is setup-time network use by you, once. The sidecar scripts
themselves never touch the network.
`sidecar/.venv/` is gitignored; `sidecar/requirements.txt` is the Python-side
dependency ledger, every entry with its one-line why.

## Use

```
sidecar/.venv/bin/python sidecar/import_step.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}] [--allowance MM]
    [--origin X,Y,Z] [--given PROJECT --blank WORDS]
```

Writes `<outdir>/report.json` (every face accounted for: proposed primitive
or explicit `unsupported` + its `checklist_row` label),
`<outdir>/faces.json` (every face's boundary, the directions it lies open
from and the walls the flat ones' loops make, which `cargo bedev import` writes a project's surfaces from) and
`<outdir>/proposed.part` (feature lines to review and paste into a project).
A multi-solid STEP (an
assembly) rejects with a per-solid inventory unless `--solid` names the
part; `--up` declares which model axis is up on the machine (a Y-up CAD
export imports with `--up y+`); `--allowance` says how far the blank stands
outside the model, so bores at the model's top are placed and the rim is
proposed as a boss to bring to size (default 0),
and a side can have its own margin after the number (`1,bottom=3,x+=10`);
`--origin` names the point that becomes 0,0,0 (`mid,mid,max` is the blank's
centre and top; `CONTRACT.md`);
`--given` with `--blank` is the second setup: the caller hands over the
earlier program's blank turned over as the stock words, the sidecar measures
the blank's margins instead of taking an allowance, and leaves the
plan-bounding rim to the earlier setup (`rim_given`); `--origin` there reads
the given blank, and the `given from` line says where the earlier zero went
(`at=`). `--preview`, with `--solid` alone, reads no face: it writes
`<outdir>/model.stl` and `<outdir>/preview.json`, the solid in the STEP
file's own frame and which triangles are each face's, so the solid can be
looked at before anything is declared of it. The
full contract — schema, invariants,
determinism rules — is `sidecar/CONTRACT.md`.

Try it on the committed fixture:

```
sidecar/.venv/bin/python sidecar/import_step.py sidecar/fixtures/block_bore.step -o /tmp/out
cat /tmp/out/proposed.part
```

### Stock proposal

```
sidecar/.venv/bin/python sidecar/import_stock.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}] [--allowance MM]
    [--origin X,Y,Z] [--given PROJECT --blank WORDS]
```

Writes `<outdir>/proposed_stock.part`: the blank for the model as one
`stock` statement, with a comment saying which answer it is. A prism is its
own blank (`stock Profile`); anything else gets the smallest `stock Cylinder`
or `stock Box` the model fits, grown by `--allowance`; with `--given` and
`--blank` the stock is the earlier program's blank turned over, with the
`given from` line beside it. The flags are the same setup declarations as
`import_step.py`, and must be given the same words.

### DXF tool profiles

```
sidecar/.venv/bin/python sidecar/import_dxf_profile.py <profile.dxf> -o <outdir>/
```

Converts a DXF drawing of a cutter's open half-profile (r-z) into
`<outdir>/profile.svg` — the SVG that a `tool T? FormTool(dia=...,
profile="...")` line names. Supported entities: LINE, ARC, LWPOLYLINE;
anything else — or a branched, closed, or disconnected drawing — rejects
with the reason named.

### STEP → mesh export

```
sidecar/.venv/bin/python sidecar/import_step_mesh.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}]
```

The complement of recognition: recognition proposes primitives for the faces
it can read as equations; this tool tessellates the **freeform** tail it can't
(b-spline, bézier, surface of revolution/extrusion, offset) into
`<outdir>/mesh.stl` — the STL form `bedev_geom::mesh::parse_stl` reads — plus a
reviewable `<outdir>/proposed.part` `Mesh(…)` line. The five analytic surface
types are left for `import_step.py`; a part with **no** freeform face rejects
(nothing to tessellate). `--solid` / `--up` are the same setup declarations as
recognition. The full contract is in `sidecar/CONTRACT.md`.

### STEP → analytic NURBS (spline-of-revolution + general patch)

```
sidecar/.venv/bin/python sidecar/import_step_nurbs.py <model.step> -o <outdir>/
    [--solid N] [--up {x+,x-,y+,y-,z+,z-}]
```

The *analytic* counterpart to mesh export: where that tool tessellates a
freeform face and accepts the stair-step error, this reads the same faces
**exactly**. A full-revolution `SURFACE_OF_REVOLUTION` with a b-spline basis
curve and a +Z axis goes out as `<outdir>/meridian.spline` (no tessellation
error); an **untrimmed** general
`B_SPLINE_SURFACE` face goes out as `<outdir>/surface.patch`, plus a reviewable
`<outdir>/proposed.part`. `bedev_geom::nurbs::parse_spline` / `parse_patch`
read the `.spline` and `.patch` forms. Narrow and honest: a partial revolution, tilted axis,
non-b-spline basis, a TRIMMED patch (it stays with the mesh path — reading its
full rectangle would invent surface), or a part with no such face all reject with the reason named
(the last pointing at the other two tools). `--solid` / `--up` are the same
setup declarations. The full contract is in `sidecar/CONTRACT.md`.

## Fixtures

Each generator in `sidecar/fixtures/` makes a committed STEP file that sits
beside it there, most of them paired with committed goldens
(`*.report.golden.json` and the `*.faces.golden.json` of the same import). The STEP files are regenerated only
deliberately: STEP headers carry a timestamp, so regeneration is a real
diff, not noise. Run from the repo root:

```
sidecar/.venv/bin/python sidecar/fixtures/make_block_bore.py
```

Among them:

- `make_block_bore.py` → `block_bore.step` — a plate with a bore and a boss:
  one proposable plane, one proposable bore, the boss a `CylinderBoss`
  proposal and the plate's silhouette a `ProfileBoss`.
- `make_quadric_boss.py` → `quadric_boss.step` — quadric breadth: dome,
  apex cone, and half-embedded torus (proposed), plus a hemispherical bowl
  as the deliberate row-3.1 residue.
- `make_pocket_plate.py` → `pocket_plate.step` — grouped pocket
  recognition: a sharp and a filleted pocket (proposed as multi-face
  `ProfilePocket` groups), plus a tapered pocket (`chamfer_consumes_wall`)
  and a lipped pocket (`pocket_mouth_lipped`) as the deliberate residues.
- `make_drilled_plate.py` → `drilled_plate.step` — hole-vs-bore
  semantics: one cylindrical void per bottom kind — through (`_Hole`),
  drill-point (`_Hole`, cone absorbed), flat floor (`_Bore`, floor
  absorbed), and a ball-end bottom as the deliberate wall-only fallback
  with a row-3.1 residue.
- `make_assembly_pair.py` → `assembly_pair.step` — the multi-solid
  fixture: a recognizable plate plus a bystander block; rejects without
  `--solid`, recognizes the plate with `--solid 1`.
- `make_tilted_plate.py` → `tilted_plate.step` — the tilted-part
  fixture: a drilled plate exported Y-up; `--up y+` recovers its Z-up
  twin's proposals exactly (the generator applies the inverse rotation, so
  the golden's numbers are the human-readable Z-up ones).
- `make_disc_ribs.py` → `disc_ribs.step` — the owner's ribbed disc:
  two L-shaped bosses and two pads at the rim on one floor, the bosses
  within the floor's loop and the pads, which cut into it, within no loop
  of the model's, each less the others.
- `make_outer_profile.py` → `outer_profile.step` — outer-profile
  recognition: a plate whose below-top top anchors the part's
  silhouette contour (CW, material inside), a circular boss proposing a
  `CylinderBoss` (row 2.4), a fillet-cornered plateau proposing a
  mixed line/arc `ProfileBoss`, plus a tapered boss
  (`chamfer_consumes_wall`) and a mushroom (the faces under its head are
  `under_overhang`) as the deliberate residues.
- `make_form_tool_dxf.py` → `form_tool.dxf` (+ golden
  `form_tool.profile.golden.svg`) — the DXF tool-profile fixture: a
  corner-radius form cutter's half-profile as one LINE + ARC + LWPOLYLINE
  chain in scrambled order and mixed directions, plus the two error
  fixtures `spline_profile.dxf` (unsupported entity) and
  `split_profile.dxf` (disconnected chain).
- `make_freeform_cap.py` → `freeform_cap.step` (+ golden
  `freeform_cap.mesh.golden.stl`) —
  the STEP→mesh export fixture: a plate (six analytic planes, left for
  recognition) carrying one revolved spline cap (a surface of revolution —
  the freeform face tessellated to STL). `block_bore.step` doubles as the
  all-analytic error case (no freeform face). Its meridian deliberately
  bulges under (a slight undercut), which is why it stays on the mesh path.
- `make_spline_cap_step.py` → `spline_cap.step` (+ golden
  `spline_cap.meridian.golden.spline`) —
  the analytic spline-of-revolution fixture: the same kind of plate + revolved
  spline cap, but shaped as a MACHINABLE cap (monotone meridian, no undercut),
  so `import_step_nurbs.py` reads its b-spline meridian exactly.
  `block_bore.step` doubles as the no-spline-of-revolution error case.
- `make_spline_funnel_step.py` → `spline_funnel.step` (+ golden
  `spline_funnel.meridian.golden.spline`) — the cavity branch of the same
  reader: a revolved spline funnel, its meridian stored mouth-first.
- `make_patch_cap_step.py` → `patch_cap.step` (+ golden
  `patch_cap.surface.golden.patch`) — the
  general-NURBS-patch fixture: a Bézier net extruded down
  into a solid, so the untrimmed top face is read exactly and the downward
  bottom face pins the orientation skip.
- `make_patch_trimmed_step.py` → `patch_trimmed.step` — the same surface
  trimmed to a sub-domain: the trimmed-patch error case (a trimmed patch is
  never read as its full rectangle; it stays with the mesh path).
