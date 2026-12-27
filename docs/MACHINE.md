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

orbit_at Z 0

end "M30"
end "%"
```

## The lines

| Line | Says |
|---|---|
| `version 1` | The version of this format the file is written in. It may be left out, and a file without it is of the first version. Once. |
| `units mm` | The units of every length in the file. Once, and only `mm` is read. |
| `spindle x y z` | The direction from the tool's tip toward the spindle, in the machine's frame. Any length. Once. |
| `joint Word Linear(carries=, direction=, min=, max=)` | A slide: the word the control knows it by, whether it moves the `tool` or the `part`, the way it moves, of any length, and the least and greatest values it reaches, as the machine counts them. |
| `joint Word Rotary(carries=, axis=, through=, min=, max=)` | A joint that turns: the line it turns about, as a direction and a point on it where it is with every joint at nothing, and its limits in degrees. |
| `decimals n` | How many decimal places every number is written with, but a speed or a feed whose own are stated. Once, on a machine with no `writes` line, and not on one with any. |
| `speed_decimals n`, `feed_decimals n` | How many decimal places a spindle's speed, and a feed, are written with: `speed_decimals 0` writes `S6000`. Each once or left out, which is `decimals`, on a machine with no `writes` line, and not on one with any. |
| `writes mm(word=, decimals=)`, `writes inch(word=, decimals=)` | A unit the machine's programs may be written in: the word that tells the control so, and how many decimal places every number of such a program is written with. `speed_decimals=` and `feed_decimals=` may follow, the places of a speed and of a feed in that unit, each `decimals` where it is left out. Once for a unit. None on a machine that is given millimetres and no word for them. |
| `rapid Word`, `feed Word`, `feed_rate Word` | The words for a move that does not cut, a move that cuts, and the feed. Once each. |
| `offsets Word ...` | The words for the work offsets. A project's setup names one of them. Once. |
| `start "line"` | One line every program begins with. On a machine with a `writes` line, one of them holds `{units}`, where the word of the program's unit is written. |
| `ready "line"` | One line that readies a tool before a path. It may hold `{tool}`, `{speed}`, `{offset}` and `{edge}`, and between them the lines must hold the first three. |
| `coolant "line"` | One line that turns the coolant on. None on a machine with none. |
| `setup_change "line"` | One line that stops the program for the part to be moved, written between two paths of different setups in the one program for the whole part that the window shows. `cargo bedev emit` writes a program for each setup, and none of them holds it. None on a machine whose programs each hold one setup. The first of them is not the first `ready` line, the first `ready` line after those `stop` ends with, or the first `end` line. |
| `stop "line"` | One line that stops the tool and takes it clear after a path. |
| `end "line"` | One line every program ends with. |
| `end_at Word value` | A joint that turns, and the value in degrees every program ends with it at. Once for a joint, or left out. See below. |
| `orbit_at Word value` | A slide, and where it stands, as the machine counts it, while the part turns between two paths and to where a program ends. Once for a slide, or left out. It writes no line. See below. |
| `clamp Word "line"`, `release Word "line"` | One line that clamps the brake of the joint that turns which the word names, and one that releases it. For each joint, both or neither. See below. |
| `arc_clockwise Word`, `arc_counter Word` | The words that begin an arc, clockwise and counter-clockwise. Once each. |
| `arc_within mm` | How far an arc may lie from the poses it is written for, and from the straight moves between them. Once. |
| `arc_ends mm` | How far apart an arc's two ends may be in their distance from its centre, as the program's numbers give them. Once, or left out, which is three of the least step `decimals` shows. |
| `arc_largest degrees` | The most one line goes round: `360` for a full circle, or less. Once. |
| `arc_helix yes` or `arc_helix no` | Whether the slide that is not of an arc's plane may move as the tool goes round. Once, or left out, which is `no`. |
| `arc_plane Word Word Centre(words=Word Word, select=Word)` | A plane arcs lie in: the two slides that span it, the two words that say how far the centre is from the arc's start along each of them, and the line that chooses the plane. `select` is left out on a machine with one plane and no need to choose it. |
| `inverse_time Word`, `per_minute Word` | The words, each a line of its own, after which a feed is the inverse of the minutes a move takes, and after which it is a length a minute again. Once each. See below. |
| `turn_within mm` | How far any point of the tool that cuts may stray from where the path means it while the part turns. Once. |
| `turn_rate Word degrees` | The most degrees a minute the joint that turns which the word names is turned at while the tool moves along a path. Once for a joint, or left out. |
| `rapid_rate Word rate` | How fast the joint the word names moves in a move that does not cut: millimetres a minute for a slide, degrees a minute for a joint that turns. Once for every joint, or for none. See below. |
| `rapid_acceleration Word acceleration` | How fast the joint the word names gains and loses speed in a move that does not cut: millimetres a second squared for a slide, degrees a second squared for a joint that turns. Once for any joint, in a file that states `rapid_rate`, or left out. See below. |
| `tool_change_time seconds` | The seconds a tool change takes. Once, or left out. See below. |
| `dwell "line"` | The line that has the tool wait where it is. It holds `{seconds}` or `{milliseconds}` once. Once, or left out. See below. |
| `cycle_drill "line"`, `cycle_dwell "line"`, `cycle_tap "line"`, `cycle_peck "line"` | The machine's own cycles that go down a hole: one that drills, one that drills and waits at the bottom, one that taps, and one that drills in bites. Each holds `{bottom}` and `{clear}`, and may hold `{hole}` and `{feed}`. `cycle_dwell` holds `{seconds}` or `{milliseconds}` as well, `cycle_tap` may hold `{pitch}` and `{speed}`, and `cycle_peck` holds `{first}`, `{peck}` and `{back}` and may hold `{top}` and `{lift}`. Each once, or left out. See below. |
| `cycle_feed "line"` | The line that says the feed a cycle is made at, with `{feed}`, written before a cycle whose own line does not hold its feed. Once, or left out. |
| `cycle_modal "line"` | The line that has the control make a cycle after every move that follows, with `{cycle}` where the cycle's own line stands. Once, or left out, and only on a machine none of whose cycles holds `{hole}`. |
| `cycle_cancel "line"` | The line that ends a cycle. Once, on a machine that states a cycle that goes on after its own line: one whose line holds `{hole}`, or any where `cycle_modal` is stated. |
| `wear_left "words"`, `wear_right "words"`, `wear_off "words"` | The words that shift the tool to the left of its way by what a register holds, to the right, and that end the shift. Each may hold `{tool}` and `{edge}`. All three, or none. See below. |
| `wear_lead 1` | The least length of a move the shift comes on or goes off during, in millimetres. Once, or left out, and only with the three above. |
| `wear_alone yes` or `wear_alone no` | Whether those words are each a line of their own before the move, or stand on the move's line. Once, or left out, which is `no`, and only with the three above. |
| `comment "line"` | How a comment is written: a line the control does not act on. The line holds `{text}` once, where what the comment says is written, and something before it. Once, or left out on a machine whose programs hold no comment. See below. |
| `comment_longest n` | The most characters one line of a comment holds, with what stands round `{text}` counted. Once, or left out, which is any length. |
| `comment_capitals yes` or `comment_capitals no` | Whether a comment's letters are all written as capitals. Once, or left out, which is `no`. |
| `comment_marks "marks"` | The characters a comment may hold besides letters, digits and the space, with or without spaces between them. Once, or left out, which is every character of ASCII that is printed. |

A line of a program is written once for each line, in the order the
program has them. What is in the quotes is written as it stands. Where
the last lines of `stop` are the first lines of `ready`, as `G53 G00 Z0`
is in the example, they are written once between two paths that are not
parted by `setup_change`: what takes the tool clear after one path is
what takes it clear before the next.

A project says where a setup's program says again what is in force
(`restate=` in `docs/PART.md`). With `restate=tool` or `restate=never` a
`ready` line whose only blanks are `{tool}`, or whose only blank is
`{offset}`, is left out of a path where it would be written exactly as
it was for the path before, with no `setup_change` between them. The
`stop` lines between the two are still written, so they must leave in
force what such a `ready` line says: the tool in the spindle with its
length, and the work offset. A line that holds `{speed}` or `{edge}`,
and one that holds no blank, is written for every path.

Unless a setup says `restate=line`, a straight move's line leaves out
the `rapid` or `feed` word where the move before it had the same, and a
joint whose number is the same, so the control must keep both in force
from one move to the next. After any other line of the machine's the
next move is written whole.

`{edge}` is the number of the tool's cutting edge, for a control that
keeps a tool's lengths under each of its edges and is told which apply
on a line of its own, as `ready "D{edge}"` tells it. It is 1: no tool
states another edge yet.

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

This move is a pose of no path, and neither is the turn written before
each path. The part turns there under a tool the `stop` lines took
clear, and checking follows the two only where the file says where that
is, as below.

## Where the slides stand while the part turns

```
stop "G53 G00 Z0"
orbit_at Z 0
```

Between two paths the machine's own lines take the tool clear, and then
one line turns the part to where the next path begins. `orbit_at` says
where those lines leave a slide: the slide's word and its value as the
machine counts it, which is the value `G53` is given and not one
measured from a work offset. It is the place the file's author holds to
be safe for the part to turn at. Each slide is named on a line of its
own and once, with a value within its limits, and only a slide is named.

It writes nothing. The `stop` and `ready` lines are what take the slides
there, and `orbit_at` is true only if they do: a file whose lines lift
the spindle to the top of its slide says `orbit_at Z 0`, and a file with
no such line has nothing true to say. A program is the same bytes with
the word or without, but for the fingerprint it says of the file.

A slide that is not named stands where the path before left it, as a
slide does that no line between two paths moves. Where a tool change
moves a slide, name it.

With it, checking follows each turn that is no step of a path, with the
tool that is in the spindle then, against the fixtures of the setup
(`docs/PART.md`):

- **the turn before a path**, from where the path before left the
  joints that turn to where this one begins, with this path's tool;
- **the turn `end_at` writes**, from where the last path left them, with
  the last path's tool.

The tool is stood where the slides are said to be, its tip a
`gauge_len` from the spindle's gauge line, and the part is turned under
it a half degree at a time, every joint that turns going its whole way
at one share of it. Any part of the tool that goes into a fixture is a
finding.

Some turns are not followed:

- **The first turn of a program**, and the first after `setup_change`:
  where the joints stand when a program begins is not known, with
  `orbit_at` or without. A setup with fixtures is warned of it once,
  whatever angle its first path is cut at, since the joints may stand
  anywhere before it.
- **Every turn of a machine that states no `orbit_at`**, and a turn
  whose tool states no `gauge_len`, or whose slide along the spindle is
  not named and was left by a tool that states none. A setup with
  fixtures is warned of these once, and the warning says which it is.
  On a machine that states no `orbit_at` that one warning is of the
  first turn too.
- **A turn that moves nothing**, where each joint that turns is written
  at the number it already stands at.

The moves of the tool to there and from there are followed the same way,
on a machine with no joint that turns as well:

- **The move clear of a path**, from its last pose to where `orbit_at`
  says, with that path's tool. The machine's own lines make it, and which
  slide they move first is not read from them: it is followed where one
  slide alone goes to its stated place, and where more than one does it
  is not.
- **The move across** to the next path's first pose, once the part has
  turned: the line that names the slides that do not move the tool along
  the spindle, with the next path's tool.
- **The move to the first pose**, the line after it, which arrives there.

Each is taken as one straight move of the tool, every slide it names
going its whole way at one share of it. A real control may send each
slide at a rate of its own, so that a move of two slides bends, and what
stands beside the straight line is then met or missed otherwise than is
said. The slides are taken to go from a path to where `orbit_at` says and
no farther: a tool change made at another place is not seen.

A move is not followed where the machine states no `orbit_at`, where it
rests on the length of a tool that states no `gauge_len`, or, before the
first path of a program or the first after `setup_change`, where it moves
a slide `orbit_at` does not name, since nothing says where that slide
stands. With `orbit_at Z 0` the first move across is such a move, and the
move down after it is not. A setup with fixtures is warned once of each
of these reasons.

Only fixtures are looked at, not the stock.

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
  to its last: one whose axis turns within it, so that the joint moves
  while the tool cuts.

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
A project is warned where it is less than that rounding alone can come
to, which is 0.87 of the least step: 0.0022 mm for a program in inches
with four decimal places.

Each end of an arc and its centre are written to the nearest step, so
the two ends are seldom as far from the written centre as each other: by
up to three of the least step. A control that refuses an arc whose ends
differ by more than it allows has its limit said in `arc_ends`, and
chords that would make such an arc are written as shorter arcs or stay
chords.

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

The two joints are set to bring a path's first axis to the spindle
before the tool comes to the part, on one line that says both. A path
that holds one axis holds them there; one whose axis turns turns them,
as below. Every move says both.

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

## Cuts while the part turns

```
inverse_time G93
per_minute G94
turn_within 0.005
turn_rate A 5400
turn_rate C 10800
```

A path's axis may turn from pose to pose, as it does where the tool's
side is along a wall that leans and goes round a corner. The joints that
turn then move while the tool moves along the path. A machine whose file
has these lines is given such a path. One whose file has none of them is
given none: a path that turns the part as the tool moves, cutting or
not, is refused, and the fault says what the file lacks. A file with any
of the lines has `inverse_time`, `per_minute` and `turn_within`, and a
`turn_rate` for any joint that turns, or none.

- **The joints follow the axis.** Each pose's joints are as near as they
  can be to the pose's before, so a joint with limits of many turns
  turns on past a half turn, and the two joints never go from one way of
  reaching an axis to the other within a path. A path whose axes they
  could follow only so is taken the other way from its first pose if
  they can follow it from there: a tilt that goes past its limit is cut
  with the part the other way up. Where neither way can, the path is
  refused at the step where the joints would leap.
- **The tool keeps near where the path means it.** A path means the
  tip to go along the straight line between two poses and the axis
  along the shortest arc between their axes. A control moves every joint
  evenly from one line's values to the next, so as the part turns the
  tool leaves that move. A move that turns is written as as many lines
  as keep every point of the tool that cuts, from its tip to the top of
  its flutes, within `turn_within` of where the path means it, each
  ending at a pose along the way. In a cut with the tool's side along a
  wall the whole of the flutes rides the wall, so their top is held as
  the tip is. How far up the tool cuts is the tool's: to the top of its
  flutes, of a drawn outline or of a ground form, or for a rod with no
  `flute_len` to its `stickout`, or its `gauge_len`. A tool with none of
  them cannot be held so, and its path is refused where it turns the
  part.
- **Not a move that does not cut.** A move that does not cut and turns
  the part is written as a cut is, line by line and in inverse time, at
  the fastest feed its path has, a setup's `fast_feed` among them, or
  where the path never cuts as fast as the joints' `turn_rate` allow. A control takes the move that
  does not cut its own way, which no program says and checking cannot
  follow; written so, the tool goes where checking sees it go. The only
  move that does not cut and turns the part is the one before each
  path, once the lines that ready a tool have taken it clear.
- **A feed in inverse time.** The line `inverse_time` stands before the
  first line of a move that turns, and the line `per_minute` after the
  last, and the next cut says its feed again. Each line between gives
  the inverse of the minutes it takes: its tip's distance in the part's
  frame at the move's feed, or longer where a joint would turn more
  degrees a minute than its `turn_rate`. It is written with the places of
  `decimals`, in either unit, and has no greatest value: a short line
  that the joints turn little in is given a large one, and a control
  that takes no feed so large refuses it. A move that turns the part
  about the tip and has no `turn_rate` to time it by is refused.

```
G01 X28.982 Y-30.000 Z-18.988 A90.000 C2.000 F1000.000
G93
G01 X28.830 Y-31.160 Z-18.870 A89.741 C1.966 F851.255
G01 X28.677 Y-32.319 Z-18.741 A89.482 C1.932 F851.255
G01 X28.229 Y-33.400 Z-18.655 A89.241 C1.832 F851.255
G01 X27.782 Y-34.480 Z-18.558 A89.000 C1.732 F851.255
G01 X27.069 Y-35.408 Z-18.510 A88.793 C1.573 F851.255
G01 X26.356 Y-36.337 Z-18.452 A88.586 C1.415 F851.255
G01 X25.426 Y-37.050 Z-18.446 A88.427 C1.207 F851.255
G01 X24.496 Y-37.764 Z-18.430 A88.268 C1.000 F851.255
G01 X23.413 Y-38.214 Z-18.467 A88.168 C0.759 F851.255
G01 X22.328 Y-38.665 Z-18.494 A88.068 C0.518 F851.255
G01 X21.164 Y-38.821 Z-18.572 A88.034 C0.259 F851.255
G01 X20.000 Y-38.976 Z-18.639 A88.000 C0.000 F851.255
G94
G01 X-10.000 Y-38.976 Z-18.639 A88.000 C0.000 F1000.000
```

A program is read back with each of these lines held to the same: the
tool within `turn_within` of where the path means it, and the rounding
of its numbers, going on along the line; the axis following; and the
feed the time the move takes.

Checking follows the path as it means the tool to move, not the lines
a control makes of it, so what it sees is the move written to within
`turn_within`.

## How long a program takes

```
rapid_rate X 30000
rapid_rate Y 30000
rapid_rate Z 20000
rapid_rate A 9000
rapid_acceleration X 5000
rapid_acceleration Y 5000
rapid_acceleration Z 5000
tool_change_time 6
```

These lines say how long a program takes, which `cargo bedev emit` says
of each setup's program. No line of a program is written from them. In
a project with a setup that says `skip=stretches`, they are also what
planning counts the way round a stretch of air with, as `docs/PART.md`
says under "Stretches of a pass that meet no material", and so may
change that setup's paths. They change no other path.

```
time: plate.part: setup `Top`: 4:12.6: cutting 3:41.0, rapid 0:19.6, 2 tool changes 0:12.0; 5 moves from where the machine's own lines leave the tool not timed
```

- **A move that cuts** takes its length at its feed, and one fed in
  inverse time the minutes its line says. Every machine's file says
  enough for these.
- **A move that does not cut** takes as long as the joint that takes
  longest, each going as far as the line takes it at its `rapid_rate`. A
  joint with a `rapid_acceleration` starts the move at rest and ends it
  at rest: it gains speed at that acceleration until it goes at its
  `rapid_rate`, and loses it as fast to stop where the move ends, so
  going `d` at the rate `v` with the acceleration `a` takes `d/v + v/a`.
  A move too short to come to the rate, shorter than `v²/a`, gains speed
  for half its way and loses it for the rest, and takes `2·√(d/a)`. A
  joint with no `rapid_acceleration` is at its rate from end to end. The
  turn of the part before a run, and the one `end_at` writes, are timed
  the same way. A move that does not cut and is fed, as one that turns
  the part within a path is, takes what its line says, and is counted
  with these: with no `rapid_rate` it is left out with them.
- **A tool change** takes `tool_change_time`. One is counted before the
  first run of a program, since what is in the spindle when a program
  begins is not known, and before each run whose tool is another than
  the run before it had. A run with the same tool is counted none,
  whether or not its lines say the tool again.

A file that states no `rapid_rate` leaves the moves that do not cut not
known, and one that states no `tool_change_time` the tool changes. No rate
is assumed: the time is then said as what is known of it, and says so.
A `rapid_acceleration` is of a slide in millimetres a second squared,
whatever unit a program is written in, and of a joint that turns in
degrees a second squared; 9806.65 is one g. It may be stated for some
joints and not others, and only in a file that states `rapid_rate`.

```
time: plate.part: setup `Top`: 3:41.0, cutting only: cutting 3:41.0, rapid not known, 2 tool changes not known; 5 moves from where the machine's own lines leave the tool not timed
```

What is never in the time, since no line of the file says it:

- **How long a joint takes to come to its feed and to rest in a move
  that cuts or is fed.** A `rapid_acceleration` changes the time of no
  such move: each is timed as if made at its feed from end to end, so a
  program of many short cuts takes longer than is said. So is a move
  that does not cut, of a joint with no `rapid_acceleration`.
- **How a control joins one move to the next.** Each move that does not
  cut is timed from rest to rest by itself, each joint by itself.
- **The machine's own lines**: those that start the spindle, turn the
  coolant on, clamp a brake and take the tool clear.
- **The moves from where those lines leave the tool**, where that is not
  known. The lines are written as they stand, and only `orbit_at` says
  where they leave a slide. With it, and with `rapid_rate`, the move
  across to a run's first pose and the move to the pose are each timed
  where every slide the move names starts from somewhere known: from its
  stated value, or, where it is not named, from where the run before left
  it. A slide along the spindle needs the tool's `gauge_len` as well. The
  moves that are left, and all of them without `orbit_at`, are counted
  and not timed, and so is the turn of the part before the first run of a
  program. A turn before a later run starts where the run before left the
  joint, and is timed, and so is the turn `end_at` writes.

An arc is timed as the chords it is written for, which are within
`arc_within` of it, and every move by its numbers before they are rounded
to the program's decimal places.

## Comments

```
comment "({text})"
comment_longest 60
comment_capitals yes
comment_marks ". - _ = ,"
```

A program says what it was written from, and what it holds, in
comments: `docs/PART.md` says what. How a comment is written is the
control's, so it is said here. `comment` is the whole line, with
`{text}` where what is said goes: `"({text})"` for a control that takes
a comment in round brackets, `"; {text}"` for one that takes it after a
semicolon. The other three lines say what such a line may hold, and a
file with one of them and no `comment` is refused.

What a comment says is made to fit, by rule, and nothing of it is left
out without a mark:

- With `comment_capitals yes` each letter is written as its capital.
- A character the comment may not hold is written as a space. That is a
  character that is not of ASCII or is not printed, one `comment_marks`
  does not list where there is such a line, and always a mark that
  stands in the `comment` line itself, as `(` and `)` do above: the
  control would take it for the comment's own.
- What is longer than `comment_longest` has room for goes on in a
  comment on the next line, broken at a space where there is one and
  anywhere where there is none.

A file with no `comment` line is a machine whose programs hold no
comment at all. Such a program cannot say what it was written from, and
`cargo bedev emit` warns of it.

A comment says nothing to the machine. When a program is read back,
every line that begins and ends as the `comment` line does is left out,
wherever it stands, and the rest is held against the poses it was
written from as it always is. So no `start`, `ready`, `coolant`,
`setup_change`, `stop`, `end`, `clamp` or `release` line may itself be
written as a comment is: a file with one is refused. A line may still
end with a comment of its own, as `"M06 T{tool} (CHANGE)"` does.

## Waits and cycles

```
dwell "G04 P{seconds}"
cycle_drill "G98 G81 {hole} Z{bottom} R{clear} F{feed}"
cycle_dwell "G98 G82 {hole} Z{bottom} R{clear} P{milliseconds} F{feed}"
cycle_tap "G98 G84 {hole} Z{bottom} R{clear} F{feed}"
cycle_cancel "G80"
```

A run down a hole may have the tool wait at its depth, and a control has
cycles of its own for holes. Both are the control's words, so they are
said here, each as a whole line with blanks.

`dwell` is the line that has the tool wait where it is. It holds
`{seconds}`, written with the file's decimal places, or `{milliseconds}`,
written whole. It is written after the move the wait follows.

A cycle is one line that stands for the steps of a path at one hole. Its
blanks are:

- `{hole}`: the slides across the spindle, each with its word and its
  value at the hole, as a move writes them: `X15.000 Y20.000`.
- `{bottom}`: the value of the slide along the spindle where the tool is
  deepest.
- `{clear}`: the value of that slide where the tool comes down from and
  goes back to.
- `{feed}`: the feed.
- `{seconds}` or `{milliseconds}`: how long the tool waits at the bottom,
  in `cycle_dwell` alone.
- `{pitch}` and `{speed}`: how far a tap goes for each turn of the
  spindle, and the spindle's speed, in `cycle_tap` alone.
- `{first}`, `{peck}`, `{back}`, `{top}` and `{lift}`: a drill's bites,
  in `cycle_peck` alone. See below.

A line may hold a blank more than once, and it is filled the same each
time: `CYCLE81({clear},{clear},0,{bottom})` tells a control the tool
goes back to where its cut begins.

What steps each cycle stands for is fixed, and a control's cycle must be
those steps for its line to be stated here:

- `cycle_drill`: across to the hole without cutting, where the tool is
  not over it already; fed to the bottom; out to `{clear}` without
  cutting.
- `cycle_dwell`: the same, with a wait at the bottom.
- `cycle_tap`: across; fed to the bottom; the spindle turned the other
  way and the tap fed out to `{clear}` at the same feed, then turned back.
- `cycle_peck`: across; fed to `{first}`; then, until the bottom, out to
  `{clear}` without cutting, back down without cutting to `{back}` above
  where it left off, and fed on a bite; out to `{clear}` from the bottom.

The tool is at `{clear}` when a cycle begins and when it ends, so a line
that says where the control goes back to, as `G98` or `G99` does, says
the same place either way, and so does one that says a plane the tool
comes down to without cutting before it is fed, which is `{clear}` too.

### How a cycle is called

There are three ways, and the file's own lines say which.

- **The cycle's line says where the hole is.** It holds `{hole}`. Every
  hole is written as the whole line, nothing of it left to what the line
  before said, and `cycle_cancel` is written once after the last, before
  the next line that is not of a cycle.
- **The cycle is made where the tool stands.** Its line holds no
  `{hole}`. The move that takes the tool across to the hole is written
  as any move that does not cut, and the cycle's line after it. Nothing
  ends such a cycle, and a file whose cycles are all so states no
  `cycle_cancel`.
- **The cycle is made after every move.** The file states `cycle_modal`,
  and no cycle's line holds `{hole}`. The line `cycle_modal` is written
  once, with the cycle's own line where it holds `{cycle}`, before the
  move that does not cut and brings the tool over the first hole. The
  control then makes the cycle after that move and after each move to a
  hole that follows, and `cycle_cancel` is written after the last. A
  move to anywhere else, and a hole whose cycle's line is another, ends
  the call first.

```
cycle_feed "F{feed}"
cycle_modal "MCALL {cycle}"
cycle_cancel "MCALL"
cycle_drill "CYCLE81({clear},{clear},0,{bottom})"
```

```
G0 X8.000 Y8.000
F150.000
MCALL CYCLE81(5.000,5.000,0,-9.803)
G0 X8.000 Y8.000 Z5.000
G0 X72.000 Y8.000 Z5.000
MCALL
```

A control that makes a cycle at the feed last said, and not at one on
the cycle's line, is given the feed by `cycle_feed`: a line of its own
with `{feed}`, written before the cycle's, or before the line that has
it made after every move, wherever the feed is not the one the line
before said. Every cycle's line holds `{feed}`, or `cycle_tap` its
`{pitch}`, unless the file states `cycle_feed`.

### A drill's bites

```
cycle_peck "CYCLE83({clear},{top},{lift},{bottom},,{first},,{peck},0,0,1,1,,,,0,{back})"
```

A `Drill` run with `peck=` comes out of its hole between bites
(`PART.md`). A machine that states `cycle_peck` is given such a hole as
one line of it, and one that does not is given each bite move by move.
The line's blanks, besides `{bottom}`, `{clear}` and those of every
cycle:

- `{first}`: the value of the slide along the spindle where the first
  bite ends.
- `{peck}`: the most a bite after the first takes, a length. What is
  left under `{first}` is taken in bites evenly deep, as few as leaves
  none deeper than this. It is written as the bites' own depth, never
  less than they are.
- `{back}`: how far above where it left off the drill comes back down to
  without cutting, a length.
- `{top}`: the value of that slide at the plane the bites are counted
  from, for a control that is told one: where the stock's top is, and
  never more than `{peck}` above `{first}`, so that the first bite is no
  deeper than the rest may be.
- `{lift}`: how far above `{top}` the tool comes down from, a length:
  `{clear}` less `{top}`.

A control divides a hole into bites its own way, and its cycle is
stated here only if, told these numbers, it takes the bites this says:
the first to `{first}`, the rest evenly deep and no deeper than
`{peck}`, right out to `{clear}` after each, and back down to `{back}`
above the last. Read back, the line is those steps, and a hole whose
steps they are not, to within what the numbers show, is written move by
move: bites that are not evenly deep, a way back that is not one
length, a wait at the bottom.

A cycle is fitted where the program is written, as an arc is: the path
is poses, and where the steps at a hole are exactly a cycle's they are
written as its line. Read back, the line is those steps again, and the
program is held against the path as it always is. Steps that are no
cycle's are written move by move: a drill that comes out between pecks
and goes in again, and a reamer or a boring bar, which is fed out. So a
machine that states no cycle, or none for a run, is given the same moves
as before.

A tap is the one tool that is never written move by move: only the
control can turn the spindle back at the bottom. A project with a `Tap`
run is refused for a machine with no `cycle_tap`. A project with a wait
is refused for a machine that states no way to write that wait: no
`dwell` line, and no `cycle_dwell` where the wait is not at the bottom
of a drilled hole.

The feed of a cycle that taps is the tap's pitch for each turn of the
spindle, in the program's unit a minute, as every feed is. A control
that wants the pitch itself is told it where `cycle_tap` holds
`{pitch}`, in the program's unit, and the spindle's speed where it
holds `{speed}`. Read back, the tap's feed is the one times the other,
and a speed that is not the one the tool was readied with is refused. A
control that wants a word before the cycle that holds the spindle to
the feed is not yet written for.

A machine needs one slide alone along its spindle, and another across
it, to state a cycle. No cycle line may begin as another does, or as
the `dwell` line or the `cycle_feed` line does, and none may begin with
a word that moves. The `cycle_modal` line begins with something no
other line begins with.

## Wear compensation

```
wear_left "G41 D{tool}"
wear_right "G42 D{tool}"
wear_off "G40"
wear_lead 1
```

A `Side` run may ask for the pass at its walls to be cut with wear
compensation (`wear=on`, in `PART.md`): the control shifts the tool to
one side of the way it goes by the length in a register, which the
operator changes to bring walls to size. How a control is told is its
own words, so they are said here.

The words are written on the line of a straight move that cuts, after
the word that begins it, and the shift comes on or goes off as that
move is made:

```
G17
G01 G41 D5 X45.000 Y45.000 Z-2.000 F800.000
G01 X55.000 Y45.000 Z-2.000
...
G01 G40 X47.828 Y47.828 Z-2.000
```

- **`{tool}`** is filled with the tool's number, as in a `ready` line,
  where the register is the tool's own. **`{edge}`** is filled with the
  number of the tool's cutting edge, where the control keeps a register
  for each edge of the tool in the spindle. A control that shifts by the
  register of the edge already chosen is given words with no blank:
  `wear_left "G41"`, after a `ready "D{edge}"`. None of the three holds
  a blank that is another's.
- **`wear_alone yes`** has each of the three written as a line of its
  own, before the line of the move the shift comes on or goes off
  during, and that move's line is then as it is with no shift. The line
  that chooses the plane stands before it. No line of the `ready`,
  `coolant`, `setup_change` or `stop` lines, or of a brake's, may then
  begin with the word one of the three begins with.
- **Which is left** is seen from the side the rising values of the
  plane's third slide take the tool to, looking back, as which way an
  arc goes round is. A path says its side about the tool's own axis, and
  where that slide's rising values take the tool down its axis the other
  word is written.
- **The plane** is the one of the `arc_plane` lines that the tool stands
  square to. The line that chooses it is written before the line the
  shift comes on with, unless the path's lines have chosen it already. So
  a file that states these words states `arc_plane` lines too, and is
  refused without.
- **`wear_lead`** is the least length of the move the shift comes on
  during, and of the one it goes off during. A control needs room to
  bring the shift on, more than the length in the register. With none
  stated each of the two moves need only go somewhere.

The path's poses are where the tool's axis goes with nothing in the
register, and a program with these words reads back to the same poses
as one without. What is read besides is where the shift is on and to
which side, which is held against what the path says: a program with the
words missing, or on another line, or for the other side, is refused.

A run is refused, and nothing is written, where no control could shift
the tool rightly:

- the machine's file states none of these words;
- the tool does not stand square to a plane the file states, as on a
  machine whose head tilts the spindle off its slides: these words shift
  the tool in a plane, and a shift along a surface the tool leans to is
  not yet written for;
- between the move the shift comes on during and the one it goes off
  during, a joint that is not one of the plane's two slides moves: the
  tool leaves the plane, as down a ramp, or the part turns. A part
  turned and then held still is cut in the plane of the spindle like any
  other;
- one of those two moves goes nowhere, or is shorter than `wear_lead`.

An arc inside the stretch is written as it is with no shift. The two
moves the shift comes on and goes off during are always written
straight, and an arc that would have taken one of them in begins after
it or ends before it.

None of the three may begin with a word that moves, a joint's word or
the feed's, and no two may begin with the same word.

## A joint's limits

A joint's `min` and `max` are its values as the machine counts them. A
program writes a slide's values from a work offset, so the two are not
the same numbers. The machine's frame is the one the slides are counted
in: with every slide at nothing, the spindle's gauge line, which a
tool's `gauge_len` is measured to, is at its origin. A setup's `sits`
and a joint's `through` are points of that frame. A joint that turns has
one value, the same in a program and on the machine.

A program is held to the limits in two ways.

- **What fits nowhere is refused.** Where the values a setup's program
  writes for a joint spread farther than from its `min` to its `max`, no
  program is written, wherever the setup is. A slide that moves the tool
  along the spindle is measured at the spindle's gauge line: each
  tool's values are moved by its `gauge_len` before they are held
  together, so a long tool that cuts low and a short one that cuts high
  may fit where their tips lie too far apart, and the other way about
  may not fit where their tips lie near enough. A tool with no
  `gauge_len` is held alone there, over every run of the setup it cuts.
  Where the span is measured at the gauge line the refusal says so,
  since it may be more or less than the numbers the program would write
  are apart.
- **Where it goes is warned of.** Every value a setup's program writes
  for a slide is taken to the machine's count by where the setup `sits`
  and, for a slide that moves the tool along the spindle, by the tool's
  `gauge_len`. A joint taken below its `min` or above its `max` is
  warned of, with the line of the run that takes it farthest, where it
  is taken and how far past the limit that is. The program is still
  written: the warning is true only if the setup sits where it says and
  the limits are the machine's own.
- **What cannot be said is not judged.** A tool with no `gauge_len`
  leaves the slides that move the tool along the spindle unjudged in
  its setup, and a warning names the slide and the tools. The other
  slides are judged.

The lines of the table are written as they stand and are not judged,
and neither is the turn `end_at` writes, whose value is held to its
joint's limits when the file is read. Where such a line sends a slide,
as `G53 G00 Z0` sends Z, only `orbit_at` says, and what it says is held
to the slide's limits when the file is read. A file with a line that
gives a slide a number, one of its `start`, `ready`, `coolant`,
`setup_change`, `stop`, `end`, `clamp` or `release` lines in which the
slide's word stands with a number after it, and with no `orbit_at` for
that slide, is warned of once, with the slides:

```
warning: mill.machine: the machine's own lines move Z and it states no `orbit_at` for it, so whether they keep it within its limits is not judged
```

What the number means on such a line is the control's to say and is not
read. `orbit_at` for the slide ends the warning.

A run that turns the part is right only if `through` and its setup's
`sits` are true, since they say where the part is from the line it turns
about. A setup that says `sits=0 0 0`, as an import writes it, with a
run that takes a joint that turns away from nothing, is warned of.

## The version, and old words

A file may say which version of this format it is written in: `version`
and one whole number, from 1. A file that does not say is of version 1,
so every file written before there was a `version` line reads as it did,
and the fingerprint a program says of it is the same. A file that names
a version later than this build reads is refused, whatever else it
holds:

```
line 1: this is written as version 2, and this build reads no later than version 1
```

When a word of this format is given a new name, the old one is still
read. `bedev-project` keeps the old words of a `.machine` in one table
(`OLD` in `machine.rs`), as it does a `.part`'s (`docs/PART.md`). The
table is empty: no word has been renamed yet. Nothing writes a machine's
file, so a file keeps the words it was written with.

## What can be written for

Three slides that between them reach every point, and two joints that
turn, one or none. Each joint that turns must carry the part and have no
slide that carries the part after it. The first must not turn about the
spindle's own direction, and the second not about the first's. A file
that says anything else reads and is then refused, on the joint's line
where one joint is at fault.

A joint's limits are two numbers, so one that turns without end is
given limits of many turns.
