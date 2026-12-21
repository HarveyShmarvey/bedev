# The `.machine` file

A machine is one text file. It says which way the spindle points, what
joints the machine has, and the words its control reads.
`bedev_project::machine` reads it. Nothing in the code names a machine or a
control: what one needs is said here.

It is written the way a `.part` file is: statements, brackets with
`name=value` fields, and `#` for a comment.

## An example

```
# A mill with three slides and a table that turns.
units mm

spindle 0 0 1

joint X Linear(carries=tool, direction=1 0 0, min=0, max=500)
joint Y Linear(carries=tool, direction=0 1 0, min=0, max=400)
joint Z Linear(carries=tool, direction=0 0 1, min=-400, max=0)
joint A Rotary(carries=part, axis=1 0 0, through=0 200 -300, min=-120, max=120)

decimals 3
rapid G00
feed G01
feed_rate F
offsets G54 G55 G56 G57 G58 G59

start "%"
start "G21"
start "G90 G17"

ready "G53 G00 Z0"
ready "M06 T{tool}"
ready "{offset}"
ready "M03 S{speed}"
ready "G43 H{tool}"

coolant "M08"

stop "M09"
stop "M05"
stop "G53 G00 Z0"

end "M30"
end "%"
```

## The lines

| Line | Says |
|---|---|
| `units mm` | The units of every length in the file. Once, and only `mm` is read. |
| `spindle x y z` | The direction from the tool's tip toward the spindle, in the machine's frame. Any length. Once. |
| `joint Word Linear(carries=, direction=, min=, max=)` | A slide: the word the control knows it by, whether it moves the `tool` or the `part`, the way it moves, of any length, and the least and greatest values it reaches. |
| `joint Word Rotary(carries=, axis=, through=, min=, max=)` | A joint that turns: the line it turns about, as a direction and a point on it where it is with every joint at nothing, and its limits in degrees. |
| `decimals n` | How many decimal places every number is written with, but a speed or a feed whose own are stated. Once, on a machine with no `writes` line, and not on one with any. |
| `speed_decimals n`, `feed_decimals n` | How many decimal places a spindle's speed, and a feed, are written with: `speed_decimals 0` writes `S6000`. Each once or left out, which is `decimals`, on a machine with no `writes` line, and not on one with any. |
| `writes mm(word=, decimals=)`, `writes inch(word=, decimals=)` | A unit the machine's programs may be written in: the word that tells the control so, and how many decimal places every number of such a program is written with. `speed_decimals=` and `feed_decimals=` may follow, the places of a speed and of a feed in that unit, each `decimals` where it is left out. Once for a unit. None on a machine that is given millimetres and no word for them. |
| `rapid Word`, `feed Word`, `feed_rate Word` | The words for a move that does not cut, a move that cuts, and the feed. Once each. |
| `offsets Word ...` | The words for the work offsets. A project's setup names one of them. Once. |
| `start "line"` | One line every program begins with. On a machine with a `writes` line, one of them holds `{units}`, where the word of the program's unit is written. |
| `ready "line"` | One line that readies a tool before a path. It may hold `{tool}`, `{speed}` and `{offset}`, and between them the lines must hold all three. |
| `coolant "line"` | One line that turns the coolant on. None on a machine with none. |
| `setup_change "line"` | One line that stops the program for the part to be moved, written between two paths of different setups in the one program for the whole part that the window shows. `cargo bedev emit` writes a program for each setup, and none of them holds it. None on a machine whose programs each hold one setup. The first of them is not the first `ready` line, the first `ready` line after those `stop` ends with, or the first `end` line. |
| `stop "line"` | One line that stops the tool and takes it clear after a path. |
| `end "line"` | One line every program ends with. |
| `end_at Word value` | A joint that turns, and the value in degrees every program ends with it at. Once for a joint, or left out. See below. |
| `clamp Word "line"`, `release Word "line"` | One line that clamps the brake of the joint that turns which the word names, and one that releases it. For each joint, both or neither. See below. |
| `arc_clockwise Word`, `arc_counter Word` | The words that begin an arc, clockwise and counter-clockwise. Once each. |
| `arc_within mm` | How far an arc may lie from the poses it is written for, and from the straight moves between them. Once. |
| `arc_largest degrees` | The most one line goes round: `360` for a full circle, or less. Once. |
| `arc_helix yes` or `arc_helix no` | Whether the slide that is not of an arc's plane may move as the tool goes round. Once, or left out, which is `no`. |
| `arc_plane Word Word Centre(words=Word Word, select=Word)` | A plane arcs lie in: the two slides that span it, the two words that say how far the centre is from the arc's start along each of them, and the line that chooses the plane. `select` is left out on a machine with one plane and no need to choose it. |

A line of a program is written once for each line, in the order the
program has them. What is in the quotes is written as it stands. Where
the last lines of `stop` are the first lines of `ready`, as `G53 G00 Z0`
is in the example, they are written once between two paths that are not
parted by `setup_change`: what takes the tool clear after one path is
what takes it clear before the next.

Joints are listed from the machine's base outward. That is the order their
words are written in on a line that moves. A joint carries every joint
listed after it that moves the same thing: the line a second joint that
turns the part turns about is turned with the first.

## Where a program ends

```
end_at A 0
```

A program ends wherever its last path left the machine, unless the file
says where a joint that turns is to be. Then, after the last path's
`stop` lines have taken the tool clear and before the `end` lines, one
move that does not cut takes each joint named to its value:

```
M09
M05
G53 G00 Z0
G00 A0.000
M30
%
```

It is written whether or not the joint is there already, with the
places `decimals` gives, and is read back with the rest of the program. Its
value must lie within the joint's limits.

A machine with two joints that turn may name both, each on a line of its
own and once, and both are written on the one line, in the joints'
order: `end_at A 0` and `end_at C 0` write `G00 A0.000 C0.000`.

Only a joint that turns is named. Its value is its own, the same in every
setup. A slide's value in a program is measured from the setup's work
offset, so one value would put it in a different place for each setup:
a slide is taken somewhere at the end by an `end` line that says where in
the machine's own terms, as `G53 G00 Z0` does in the example. Such a line
may not begin with a word that moves the tool, so a turn is never an `end`
line: `end "G00 A0"` is refused.

Checking does not see this move. The part turns there under a tool the
`stop` lines took clear, as it does at the turn written before each path,
and neither is a pose of any path.

## A brake

```
clamp A "M10"
release A "M11"
```

A joint that turns may have a brake. The file says the lines that clamp
it and the lines that release it, each in its order, and a program then
says when it holds:

- **It is released before a line that turns the joint.** A line turns
  it where it gives the joint a value other than the one last written,
  or the first value of the program, since where the joint stands when a
  program begins is not known.
- **It is clamped once the joint stands where a path is cut**, right
  after the line that turns the part before the path, so every cut of a
  path that keeps the joint still is made clamped. A path whose joint
  stands where the last left it is cut as the brake already holds.
- **A path that turns the joint is cut released**, from its first move
  to its last. No such path is written yet: a path whose tool axis
  turns within it is refused.

```
G43 H7
M11
G00 A90.000
M10
G00 X-5.000 Y1.000
```

A machine with two joints that turn may give each a brake of its own,
and each is told only of its own joint: a line that turns one and leaves
the other where it was releases the one brake. Where both are told at
one place, their lines are written in the joints' order.

```
M11
M13
G00 A-54.736 C45.000
M10
M12
```

With `end_at`, a brake is released before the turn that ends the
program if that turn moves its joint, and nothing clamps it after.

A program is read back with what it says of the brake at each move, and
one whose moves are not as their paths need is refused. The first line
that clamps, and the first that releases, may not be the other's, nor
those of another brake, nor
the first line of the `ready`, `coolant`, `setup_change`, `stop` or `end`
lines, nor the first `ready` line after those `stop` ends with.

## Arcs

A path is poses, and where the tool goes round a corner its poses are the
ends of chords. A machine whose file has the `arc_` lines is given one arc
in place of the chords that lie on it. A file with none of those lines is
given every chord, and a file with some of them has all of `arc_clockwise`,
`arc_counter`, `arc_within`, `arc_largest` and at least one `arc_plane`.

```
arc_clockwise G02
arc_counter G03
arc_within 0.002
arc_largest 360
arc_helix no
arc_plane X Y Centre(words=I J, select=G17)
arc_plane Z X Centre(words=K I, select=G18)
arc_plane Y Z Centre(words=J K, select=G19)
```

An arc is a circle in the values of a plane's two slides, with every
other joint written the same from its start to its end. With `arc_helix
yes` the plane's third slide may move, evenly with the angle.

- **Which way is clockwise** is seen from the side the rising values of
  the plane's third slide take the tool to, looking back. It is worked out
  from the joints' directions and what they carry, so the order a plane's
  two slides are written in says only which of `words` is whose.
- **What becomes an arc.** At least four cuts one after another at one
  feed, whose poses and the straight moves between them all lie within
  `arc_within` of the arc as the program's numbers give it. The longest
  such stretch is taken. An arc of more than `arc_largest` is written as
  several lines, each ending at a pose.
- **What stays chords.** Fewer than four cuts, a radius over 10 metres,
  and a stretch no farther from the straight line between its ends than
  `arc_within`.
- **An arc's ends are poses.** It starts where the line before it ended
  and ends on the written numbers of the pose it ends at, so the lines
  before and after join it. An arc back to its own start is a full
  circle.
- **The line that chooses a plane** is written alone, before the first arc
  of each path and wherever the plane changes.

`arc_within` counts everything between the poses and the arc, the rounding
of the written numbers included, so it is set above the `chord` the runs
state by a few of the least steps `decimals` shows.

## The unit of a program

```
writes inch(word=G20, decimals=4)
writes mm(word=G21, decimals=3)

start "%"
start "{units}"
start "G90 G17"
```

A machine with no `writes` line is written for in millimetres, with the
places `decimals` gives, and nothing in its program says the unit but
what its own `start` lines say.

A machine with `writes` lines is written for in one of the units they
state: the unit of the project's file when that is among them, and the
first of them when it is not. Every length and every feed of the paths,
which are millimetres, is turned into the program's unit once, as it is
written, and has that unit's decimal places. So has every other number,
a spindle's speed and a joint's angle among them, which are turns a
minute and degrees in any unit. A speed and a feed have the places the
unit's `speed_decimals` and `feed_decimals` state, where it states them.
The unit's word stands where a `start` line holds `{units}`.

The lengths in the machine's own file are millimetres whatever its
programs are written in: a slide's limits, the point a joint turns
about, and `arc_within`. A program is read back in the unit its first
lines say, and compared with the paths in that unit, to half of the last
decimal place it writes.

## Two joints that turn

```
joint X Linear(carries=tool, direction=1 0 0, min=-300, max=300)
joint Y Linear(carries=tool, direction=0 1 0, min=-250, max=250)
joint Z Linear(carries=tool, direction=0 0 1, min=-400, max=0)
joint A Rotary(carries=part, axis=1 0 0, through=0 0 -350, min=-90, max=120)
joint C Rotary(carries=part, axis=0 0 1, through=0 0 -350, min=-3600, max=3600)
```

A table that tilts the part about one line and turns it about another
that the tilt carries. The second line is said where it is with every
joint at nothing, A at 0 here, and is tilted with the part.

Each path holds one axis, and the two joints are set to bring it to the
spindle before the tool comes to the part, on one line that says both,
and are held there through the path. Every move says both.

Most axes can be reached two ways: with the first joint at one value and
the second at another, or with the first the other side of nothing and
the second a half turn on. Each joint may also be a whole number of turns
from what it needs, within its limits. Which is written is chosen so:

- **Near where they were.** Each joint is at the value nearest where it
  was before the path: where the path before left it, or nothing for the
  first path of each setup. So a joint with limits of many turns is not
  turned back toward nothing, but on from where it is.
- **The way that moves least.** Of the two ways, the one whose two
  values together are the fewest degrees from where they were. Of two as
  near, to a millionth of a degree, the one whose first value is greater,
  then whose second is.
- **Along the second line.** An axis along the second joint's line is
  reached whatever that joint is at, so it stays where it was, or at its
  limit nearest that.

A machine with one joint that turns chooses the same way: its value a
whole number of turns from what it needs that is nearest where it was.

## What can be written for

Three slides that between them reach every point, and two joints that
turn, one or none. Each joint that turns must carry the part and have no
slide that carries the part after it. The first must not turn about the
spindle's own direction, and the second not about the first's. A file
that says anything else reads and is then refused, on the joint's line
where one joint is at fault.

A joint's limits are two numbers, so one that turns without end is
given limits of many turns.
