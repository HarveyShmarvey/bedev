# A maker's catalogue

A tool maker gives out its tools as tables: one row a tool, in columns the
maker named. `bedev_project::Catalogue` reads a small text that says where
each table is and what its columns hold, so that a tool can be found in
the tables as they come and written into the [library](LIBRARY.md) as a
`tool`. No maker's layout is known to the code.

Nothing of a catalogue is in a library, or in a project, until a tool is
taken from it. What is taken states what its row states and nothing else.

## The file

```
version 1
# Rows that begin with a word, cut by bars, in inches.
table "IMPERIAL_END_MILL.dat" Endmill
units inch
between "|"
head "FORMAT"
rows "DATA"
part "LIBRF"
said "DESCR"
dia "DIA"
corner_radius "COR1"
flute_len "FLEN"
shank_dia "TSDIA"
neck_dia "RD"
neck_len "RL"

# Rows cut by commas, their first line naming the columns.
table "drills.csv" Drill
units mm
part "Part No."
said "Product"
dia "Diameter D (mm)"
flute_len "Flute Length FL (mm)"
point "Point Angle"
```

| Line | Meaning |
|---|---|
| `version 1` | The version of this format the file is written in. First. |
| `table "file" Kind` | A table begins: its file, whole or from the folder the catalogue's file is in, and the kind of tool each of its rows is: `Endmill`, `Ballmill` or `Drill`. The lines after it, up to the next `table`, are of it. |
| `units mm` or `units inch` | The unit the lengths in the columns named are written in. Once for each table. |
| `between "c"` | The one character that stands between two fields of a row. Left out, a comma. |
| `head "WORD"` | The word the line that names the columns begins with. Left out, the first line names them. Such a line may be written with blanks between its names. |
| `rows "WORD"` | The word every row begins with. Left out, every line after the one that names the columns is a row. |
| `part "column"` | The column that holds the maker's own number for a tool. Once for each table. |
| `dia "column"` | The column that holds a tool's diameter. Once for each table. |
| `said "column"` | The column that holds what the maker says of a tool in words. |
| `corner_radius`, `flute_len`, `shank_dia`, `neck_dia`, `neck_len` `"column"` | The column that holds that length of a tool. |
| `point "column"` | The column that holds a drill's point, in degrees. |

A field between quotes holds whatever stands between them, and a doubled
quote there is one quote. A row that states no diameter in the column
named, or no number of the maker's, is no tool and is counted as left
out. A length a row states as nothing, or does not state, is not stated
of the tool.

A file that holds some rows sized in millimetres and some in inches, each
in columns of its own, is two tables of the one file.

## Finding a tool

```
cargo bedev catalogue path/to/tools.catalogue --kind Drill --dia 3.4 --flutes 30
```

lists the tools that are what is asked, each as the maker's number, the
bracket a `tool` statement would hold, and what the maker says of it. The
one with the shortest flutes is first: the shortest that reaches is the
stiffest. At most twenty are listed, with how many there are.

| Word | Asks for |
|---|---|
| `--kind KIND` | Tools of that kind. |
| `--dia N` | That diameter. |
| `--corner N` | That radius at the corner; `0` for a square end. |
| `--flutes N` | Flutes that long or longer. |
| `--said WORD` | That word in what the maker says of it, in capitals or not. It may be given more than once. |
| `--units mm` or `inch` | The unit of the lengths asked, and of what is listed. Left out, millimetres. |

A length is the one asked when it is within 0.002 mm of it: a maker
rounds an inch size to four places.

## Taking a tool

```
cargo bedev catalogue path/to/tools.catalogue --dia 3.4 --take 8692340 --library path/to/library.txt
```

writes the tool with that number into the library as the next `T` no
tool there has, in the library's unit, with the maker's number and what
the maker says of it as its `note`. The tool must be what is asked.
Without `--library` it is the user's own library. A note cannot hold
quotes, brackets or commas, so they are left out of it.
