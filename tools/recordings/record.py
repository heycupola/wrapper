#!/usr/bin/env python3
"""Records what a real terminal program draws, as an asciicast v2 file.

    python3 record.py claude out.cast      # also: codex, vim, htop, text

Claude Code and Codex must be on PATH. They run in an empty home directory
against the scripted model in model.py, so a recording holds no account, no
path of yours and no words of a real conversation."""

import codecs
import fcntl
import json
import os
import pty
import select
import shutil
import signal
import struct
import sys
import tempfile
import termios
import time
from pathlib import Path

import model

COLS, ROWS = 120, 40
# Answers of a plain xterm to the questions programs ask when they start.
ANSWERS = [
    (b"\x1b[6n", b"\x1b[1;1R"),
    (b"\x1b[c", b"\x1b[?62;22c"),
    (b"\x1b[>0q", b"\x1bP>|xterm(390)\x1b\\"),
    (b"\x1b]11;?", b"\x1b]11;rgb:1c1c/1c1c/1c1c\x1b\\"),
    (b"\x1b]10;?", b"\x1b]10;rgb:e5e5/e5e5/e5e5\x1b\\"),
]

TEXT = r"""
for i in 1 2 3 4 5 6; do
  printf '\033[1;32m%s\033[0m Türkçe: ığüşöç İĞÜŞÖÇ, satır %s\n' '✓' $i
  printf '\033[36mالعربية: مرحبا بالعالم، السطر\033[0m %s\n' $i
  printf 'Emoji: 🚀 ✅ 👩‍💻 👍🏽 🇹🇷 ❤️ | 日本語 한국어 | é e\314\201\n'
  sleep 0.2
done
i=0; while [ $i -lt 60 ]; do i=$((i+1)); printf '\r\033[K\033[33m%3d%%\033[0m İlerleme مرحبا 🚀' $i; sleep 0.05; done
printf '\n'; seq 1 120; printf 'bitti ✅\n'
"""


def scene(name, home, work):
    """Command, extra environment, and keys as (seconds after start, bytes)."""
    if name == "claude":
        config = home / ".claude"
        config.mkdir()
        (home / ".claude.json").write_text(json.dumps({
            "hasCompletedOnboarding": True, "theme": "dark", "numStartups": 5,
            "projects": {str(work): {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}},
        }))
        env = {
            "ANTHROPIC_BASE_URL": model.start(), "ANTHROPIC_AUTH_TOKEN": "none",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_AUTOUPDATER": "1",
        }
        ask = b"fix the failing test in the queue"
        keys = [(4 + i * 0.09, bytes([b])) for i, b in enumerate(ask)] + [(8, b"\r")]
        return ["claude"], env, keys, 32
    if name == "codex":
        config = home / ".codex"
        config.mkdir()
        (config / "config.toml").write_text(
            f'model = "gpt-5"\nmodel_provider = "script"\ncheck_for_update_on_startup = false\n'
            f'[model_providers.script]\nname = "script"\nbase_url = "{model.start()}/v1"\nwire_api = "responses"\n'
            f'[projects."{work}"]\ntrust_level = "trusted"\n'
        )
        ask = b"fix the failing test in the queue"
        keys = [(4 + i * 0.09, bytes([b])) for i, b in enumerate(ask)] + [(8, b"\r")]
        return ["codex"], {}, keys, 32
    if name == "vim":
        lines = "\n".join(f"fn step_{i}(input: &str) -> usize {{ input.len() + {i} }} // satır {i} ✓" for i in range(400))
        (work / "queue.rs").write_text(lines + "\n")
        moves = [b"\x06"] * 6 + [b"\x02"] * 3 + [b"j"] * 25 + [b"\x05"] * 12
        moves += [b"/", b"s", b"t", b"e", b"p", b"_", b"2", b"0", b"\r", b"o"]
        moves += [c.encode() for c in "// Türkçe ığüş, العربية, 🚀"] + [b"\x1b", b"d", b"d", b"u", b":", b"s", b"p", b"\r"]
        keys = [(1.5 + i * 0.11, k) for i, k in enumerate(moves)]
        return ["vim", "-u", "NONE", "-c", "set nocp nu ru ls=2 hls | syntax on", "queue.rs"], {}, keys, 1.5 + len(moves) * 0.11 + 1
    if name == "htop":
        keys = [(2 + i * 0.3, b"\x1b[B") for i in range(12)]
        return ["htop", "-d", "5"], {}, keys, 12
    if name == "text":
        return ["sh", "-c", TEXT], {}, [], 8
    raise SystemExit(f"unknown scene {name}")


def record(name, target):
    base = Path(tempfile.mkdtemp(prefix="demo-"))
    home, work = base / "home", base / "fono"
    home.mkdir()
    work.mkdir()
    command, extra, keys, seconds = scene(name, home, work)
    program = shutil.which(command[0])
    if not program:
        raise SystemExit(f"{command[0]} is not on PATH")
    env = {
        "PATH": os.environ["PATH"], "HOME": str(home), "TERM": "xterm-256color",
        "COLORTERM": "truecolor", "LANG": "C.UTF-8", "USER": "can", **extra,
    }
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(work)
        # Set before the program looks; the parent cannot win that race.
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
        os.execve(program, command, env)
    decoder = codecs.getincrementaldecoder("utf-8")("replace")
    start = time.monotonic()
    events, total = [], 0
    while (now := time.monotonic() - start) < seconds:
        while keys and keys[0][0] <= now:
            os.write(fd, keys.pop(0)[1])
        if not select.select([fd], [], [], 0.01)[0]:
            continue
        try:
            data = os.read(fd, 65536)
        except OSError:
            break
        if not data:
            break
        total += len(data)
        for question, answer in ANSWERS:
            if question in data:
                os.write(fd, answer)
        text = decoder.decode(data)
        if text:
            events.append([round(time.monotonic() - start, 4), "o", text])
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    os.waitpid(pid, 0)
    os.close(fd)
    shutil.rmtree(base, ignore_errors=True)
    with open(target, "w", encoding="utf-8") as out:
        out.write(json.dumps({"version": 2, "width": COLS, "height": ROWS, "title": name}) + "\n")
        for event in events:
            out.write(json.dumps(event, ensure_ascii=False) + "\n")
    print(f"{name}: {total} bytes in {len(events)} reads over {seconds:.0f} s")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    record(sys.argv[1], sys.argv[2])
