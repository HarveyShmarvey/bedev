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
| `joint Word Rotary(carries=, axis=, through=, min=, max=)` | A joint that turns: the line it turns about, as a direction and a point on it, and its limits in degrees. |
| `decimals n` | How many decimal places every number is written with. Once. |
| `rapid Word`, `feed Word`, `feed_rate Word` | The words for a move that does not cut, a move that cuts, and the feed. Once each. |
| `offsets Word ...` | The words for the work offsets. A project's setup names one of them. Once. |
| `start "line"` | One line every program begins with. |
| `ready "line"` | One line that readies a tool before a path. It may hold `{tool}`, `{speed}` and `{offset}`, and between them the lines must hold all three. |
| `coolant "line"` | One line that turns the coolant on. None on a machine with none. |
| `stop "line"` | One line that stops the tool and takes it clear after a path. |
| `end "line"` | One line every program ends with. |

A line of a program is written once for each line, in the order the
program has them. What is in the quotes is written as it stands.

Joints are listed from the machine's base outward. That is the order their
words are written in on a line that moves.

## What can be written for

Three slides that between them reach every point, and one joint that turns
or none. The joint that turns must carry the part, must not turn about the
spindle's own direction, and must have no slide that carries the part
after it. A file that says anything else reads and is then refused, on the
joint's line where one joint is at fault.
