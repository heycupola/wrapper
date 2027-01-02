# Recordings

What real terminal programs draw, as [asciicast v2](https://docs.asciinema.org/manual/asciicast/v2/)
files. The tests of the synchronized screen
([GATEWAY.md](../../packages/protocol/GATEWAY.md#52-synchronized-screen)) and
`cargo xtask net` replay them.

| File          | Program                                                     |
| ------------- | ----------------------------------------------------------- |
| `claude.cast` | Claude Code 2.1.358: a question, reasoning and an answer    |
| `codex.cast`  | Codex CLI 0.180.0: the same                                 |
| `vim.cast`    | Vim: opening, scrolling and editing a file                  |
| `htop.cast`   | htop                                                        |
| `text.cast`   | A shell that prints Turkish, Arabic, Chinese and emoji      |

`agents/` has coding agents that ask: for a command, a long one, one that is
cut off, an edit and an answer, on a computer (120 columns) and on a phone (52).
Its marks (`"m"`) say what is on the screen. The tests of
[`agent.rs`](../../packages/terminal/src/agent.rs) read them.

| Agent       | Version |
| ----------- | ------- |
| Claude Code | 2.1.358 |
| Codex       | 0.180.0 |
| Gemini CLI  | 0.74.1  |
| OpenCode    | 1.19.6  |
| Copilot CLI | 1.0.129 |

The programs are real, the conversation is not: `model.py` answers on localhost,
so there is no account and nothing private in a file. `agents.py` does the same
for `agents/`. To record again:

```sh
python3 tools/recordings/record.py claude tools/recordings/claude.cast
python3 tools/recordings/agents.py claude codex
cargo test -p wrapper-terminal
```

To measure a session of your own, record it with `asciinema rec -f asciicast-v2 my.cast`
(it stays on your computer) and run:

```sh
cargo build --release -p wrapper
cargo xtask net my.cast
```

`cargo xtask net` runs the real program and gateway and simulates only the
network between them and a phone: 300 ms there and back and 5 % lost packets,
unless `--trip` and `--loss` say otherwise.
