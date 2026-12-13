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

- How it is built: `docs/ARCHITECTURE.md`
- How to work in it: `AGENTS.md`
