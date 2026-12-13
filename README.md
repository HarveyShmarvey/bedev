# bedev

Plot tool paths on a part, simulate the cut, check the result, write G-code.
Built from geometry up: every number is either something you typed or
something derived that can show its working.

```
cargo bedev help      # run the app
cargo xtask          # project tasks
cargo xtask board    # what is happening and what is next
```

Needs `rustup` and the GitHub CLI (`gh`), signed in: the board is read through it.
Importing a STEP file also needs Python 3.11 and the sidecar's environment,
about 1.5 GB: see `sidecar/README.md`.

- How it is built: `docs/ARCHITECTURE.md`
- How to work in it: `AGENTS.md`
