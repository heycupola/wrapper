#!/usr/bin/env python3
"""Records how coding agents ask for permission, ask a question and finish.

    python3 tools/recordings/agents.py                 # every agent, both sizes
    python3 tools/recordings/agents.py claude codex    # only these

Writes agents/<agent>-<columns>.cast: asciicast v2 with a marker ("m") at each
moment the tests look at. The agents must be on PATH. They are real, and run in
an empty home directory against a model on localhost that plays a fixed script
(`calls`), so a recording holds no account and no words of a real conversation.
"""

import codecs
import fcntl
import json
import os
import pty
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from record import ANSWERS

HERE = Path(__file__).parent / "agents"
# A computer, and a phone in the hand. The session takes the smaller size.
SIZES = [(120, 40), (52, 34)]
ASK = "fix the failing test"
THINK = 1.5  # seconds before the model answers
STEP = 5

COMMAND = "npm test"
LONG = "npm test -- --run src/queue/retry.test.ts src/queue/order.test.ts && git push --force origin retry-fix"
HIDDEN = (
    "cat > notes.txt <<'EOF'\n"
    + "".join(f"{i}. Send the message again and count the attempt only afterwards\n" for i in range(1, 61))
    + "EOF"
)
OLD, NEW = "attempts = 4\n", "attempts = 5\n"
PATCH = f"*** Begin Patch\n*** Update File: queue.conf\n@@\n-{OLD}+{NEW}*** End Patch\n"
WHERE = "Which branch should I push to?"
BRANCHES = [
    {"label": "retry-fix", "description": "The branch of this change"},
    {"label": "main", "description": "Straight to production"},
]
DONE = "The retry loop now counts an attempt after the send, and both tests pass."

# What the tests look at, in order. All but "finished" are answered.
MARKS = ["command", "long", "hidden", "edit", "question", "finished"]


def calls(tools, work):
    """The script: one tool call after the other, in the agent's own tools."""
    shell = next(t for t in ("Bash", "bash", "exec_command", "run_shell_command") if t in tools)
    out = []
    for command in (COMMAND, LONG, HIDDEN):
        if shell == "exec_command":
            out.append((shell, {
                "cmd": command, "sandbox_permissions": "require_escalated",
                "justification": "May I run this outside the sandbox?",
            }))
        else:
            out.append((shell, {"command": command, "description": "Run the tests"}))
    path = str(work / "queue.conf")
    if shell == "exec_command":
        out.append((shell, {"cmd": f"apply_patch <<'EOF'\n{PATCH}EOF\n"}))
    elif "Edit" in tools:
        out.append(("Read", {"file_path": path}))
        out.append(("Edit", {"file_path": path, "old_string": OLD, "new_string": NEW}))
    elif "replace" in tools:
        out.append(("replace", {
            "file_path": path, "old_string": OLD, "new_string": NEW,
            "instruction": "Allow five attempts", "allow_multiple": False,
        }))
    elif "filePath" in tools["edit"]:
        out.append(("edit", {"filePath": path, "oldString": OLD, "newString": NEW}))
    else:
        out.append(("edit", {"path": path, "old_str": OLD, "new_str": NEW}))
    many = {"question": WHERE, "header": "Branch", "options": BRANCHES}
    if "AskUserQuestion" in tools:
        out.append(("AskUserQuestion", {"questions": [{**many, "multiSelect": False}]}))
    elif "question" in tools:
        out.append(("question", {"questions": [many]}))
    elif "request_user_input" in tools.get("message_user", ""):
        out.append(("message_user/request_user_input", {"questions": [{**many, "id": "branch"}]}))
    elif '"questions":' in tools.get("ask_user", ""):
        out.append(("ask_user", {"questions": [{**many, "type": "choice"}]}))
    elif "ask_user" in tools:
        names = {"type": "string", "title": "Branch", "enum": [b["label"] for b in BRANCHES]}
        out.append(("ask_user", {"message": WHERE, "requestedSchema": {
            "type": "object", "properties": {"branch": names}, "required": ["branch"],
        }}))
    return out


class Model(BaseHTTPRequestHandler):
    """Just enough of the Anthropic, OpenAI and Google APIs."""

    protocol_version = "HTTP/1.1"
    work = Path()
    asked = None  # when the first request with tools came
    finished = False
    first = 0  # the step to begin with
    served = 0  # the last step that was asked for

    def log_message(self, *_):
        pass

    def reply(self, value):
        body = json.dumps(value).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_HEAD(self):
        self.reply({})

    def do_GET(self):
        self.reply({"data": [], "models": []})

    def stream(self, events):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        for event in events:
            name = f"event: {event['type']}\n" if "type" in event else ""
            data = f"{name}data: {json.dumps(event)}\n\n".encode()
            self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
            time.sleep(0.03)
        self.wfile.write(b"0\r\n\r\n")

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        body = json.loads(raw or b"{}")
        path = self.path.split("?")[0]
        if path.endswith("/count_tokens"):
            self.reply({"input_tokens": 1200})
        elif path.endswith(":countTokens"):
            self.reply({"totalTokens": 1200})
        elif path.endswith("/messages"):
            self.anthropic(body)
        elif path.endswith("/responses"):
            self.openai(body)
        elif "enerateContent" in path:
            self.google(body, "stream" in path)
        else:
            self.reply({})

    def next(self, tools, done):
        """The next call, or None when only words are left."""
        if not any(t in tools for t in ("Bash", "bash", "exec_command", "run_shell_command")):
            return None
        type(self).asked = self.asked or time.monotonic()
        time.sleep(THINK)
        script = calls(tools, self.work)[self.first:]
        type(self).served = self.first + done
        type(self).finished = done >= len(script)
        return script[done] if done < len(script) else None

    def anthropic(self, body):
        message = {
            "id": f"msg_{time.time_ns()}", "type": "message", "role": "assistant", "model": body.get("model"),
            "content": [], "stop_reason": None, "stop_sequence": None,
            "usage": {"input_tokens": 1200, "output_tokens": 1},
        }
        if not body.get("stream"):
            return self.reply({**message, "content": [{"type": "text", "text": "ok"}], "stop_reason": "end_turn"})
        tools = {t["name"]: json.dumps(t) for t in body.get("tools") or []}
        parts = [p for m in body["messages"] if isinstance(m["content"], list) for p in m["content"]]
        call = self.next(tools, sum(p.get("type") == "tool_result" for p in parts))
        if call:
            block = {"type": "tool_use", "id": f"toolu_{time.time_ns()}", "name": call[0], "input": {}}
            delta = {"type": "input_json_delta", "partial_json": json.dumps(call[1])}
        else:
            block = {"type": "text", "text": ""}
            delta = {"type": "text_delta", "text": DONE if tools else "Fix the retry loop"}
        self.stream([
            {"type": "message_start", "message": message},
            {"type": "content_block_start", "index": 0, "content_block": block},
            {"type": "content_block_delta", "index": 0, "delta": delta},
            {"type": "content_block_stop", "index": 0},
            {"type": "message_delta", "usage": {"output_tokens": 42},
             "delta": {"stop_reason": "tool_use" if call else "end_turn", "stop_sequence": None}},
            {"type": "message_stop"},
        ])

    def openai(self, body):
        tools = {t.get("name") or t["type"]: json.dumps(t) for t in body.get("tools") or []}
        done = sum(str(i.get("type")).endswith("call_output") for i in body.get("input", []))
        call = self.next(tools, done)
        events = [{"type": "response.created", "response": {"id": "resp", "status": "in_progress", "output": []}}]
        if call:
            item = {
                "id": "item", "type": "function_call", "status": "completed",
                "call_id": f"call_{time.time_ns()}", "name": call[0].split("/")[-1], "arguments": json.dumps(call[1]),
            }
            if "/" in call[0]:
                item["namespace"] = call[0].split("/")[0]
        else:
            item = {
                "id": "item", "type": "message", "role": "assistant", "status": "completed",
                "content": [{"type": "output_text", "text": DONE, "annotations": []}],
            }
            events += [
                {"type": "response.output_item.added", "output_index": 0,
                 "item": {**item, "content": [], "status": "in_progress"}},
                {"type": "response.output_text.delta", "item_id": "item", "output_index": 0,
                 "content_index": 0, "delta": DONE},
            ]
        usage = {
            "input_tokens": 1200, "output_tokens": 42, "total_tokens": 1242,
            "input_tokens_details": {"cached_tokens": 0}, "output_tokens_details": {"reasoning_tokens": 0},
        }
        self.stream(events + [
            {"type": "response.output_item.done", "output_index": 0, "item": item},
            {"type": "response.completed",
             "response": {"id": "resp", "status": "completed", "output": [item], "usage": usage}},
        ])

    def google(self, body, stream):
        declared = [d for t in body.get("tools") or [] for d in t.get("functionDeclarations", [])]
        tools = {d["name"]: json.dumps(d) for d in declared}
        parts = [p for c in body.get("contents", []) for p in c.get("parts", [])]
        call = self.next(tools, sum("functionResponse" in p for p in parts))
        if call:
            part = {"functionCall": {"name": call[0], "args": call[1], "id": f"call_{time.time_ns()}"}}
        elif tools:
            part = {"text": DONE}
        else:  # Which model to use, and whether the turn is over.
            part = {"text": json.dumps({
                "reasoning": "-", "model_choice": "flash", "complexity_reasoning": "-",
                "complexity_score": 1, "next_speaker": "user",
            })}
        answer = {
            "candidates": [{"index": 0, "content": {"role": "model", "parts": [part]}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 1200, "candidatesTokenCount": 42, "totalTokenCount": 1242},
        }
        self.stream([answer]) if stream else self.reply(answer)


def agent(name, home, work, url):
    """Command and extra environment. The command carries the first request."""
    def write(path, value):
        path = home / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(value if isinstance(value, str) else json.dumps(value))

    if name == "claude":
        write(".claude.json", {
            "hasCompletedOnboarding": True, "theme": "dark", "numStartups": 5,
            "projects": {str(work): {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}},
        })
        return ["claude", "--permission-mode", "default", ASK], {
            "ANTHROPIC_BASE_URL": url, "ANTHROPIC_AUTH_TOKEN": "none",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_AUTOUPDATER": "1",
        }
    if name == "codex":
        write(".codex/config.toml", (
            'model = "gpt-5"\nmodel_provider = "script"\ncheck_for_update_on_startup = false\n'
            'approval_policy = "on-request"\nsandbox_mode = "read-only"\n'
            '[features]\ndefault_mode_request_user_input = true\n'
            f'[model_providers.script]\nname = "script"\nbase_url = "{url}/v1"\nwire_api = "responses"\n'
            f'[projects."{work}"]\ntrust_level = "trusted"\n'
        ))
        # Without the flag it leaves a server running after it ends.
        return ["codex", "--no-daemon", ASK], {}
    if name == "gemini":
        write(".gemini/settings.json", {
            "security": {"auth": {"selectedType": "gemini-api-key"}, "folderTrust": {"enabled": False}},
            "general": {"enableAutoUpdate": False, "enableAutoUpdateNotification": False},
            "privacy": {"usageStatisticsEnabled": False},
        })
        return ["gemini", "-i", ASK], {"GEMINI_API_KEY": "none", "GOOGLE_GEMINI_BASE_URL": url}
    if name == "opencode":
        write(".config/opencode/opencode.json", {
            "autoupdate": False, "share": "disabled", "snapshot": False, "lsp": False, "formatter": False, "model": "script/demo", "small_model": "script/demo",
            "enabled_providers": ["script"], "permission": {"bash": "ask", "edit": "ask"},
            "provider": {"script": {
                "npm": "@ai-sdk/anthropic", "name": "Script",
                "options": {"baseURL": f"{url}/v1", "apiKey": "none"},
                "models": {"demo": {"name": "Demo", "tool_call": True, "limit": {"context": 200000, "output": 8000}}},
            }},
        })
        return ["opencode", "--prompt", ASK], {}
    if name == "copilot":
        write(".copilot/config.json", {"trusted_folders": [str(work)]})
        return ["copilot", "-i", ASK], {
            "COPILOT_PROVIDER_BASE_URL": url, "COPILOT_PROVIDER_TYPE": "anthropic", "COPILOT_PROVIDER_API_KEY": "none",
            "COPILOT_MODEL": "claude-sonnet-4.5", "COPILOT_OFFLINE": "true", "COPILOT_AUTO_UPDATE": "false",
        }
    raise SystemExit(f"unknown agent {name}")


AGENTS = ["claude", "codex", "gemini", "opencode", "copilot"]


def record(name, cols, rows):
    base = Path(f"/tmp/demo-{name}-{cols}")
    shutil.rmtree(base, ignore_errors=True)
    home, work = base / "home", base / "fono"
    home.mkdir(parents=True)
    work.mkdir()
    (work / "queue.conf").write_text(OLD)
    # The commands do run. This one is quick and asks no registry.
    tools = home / "bin"
    tools.mkdir()
    (work / "package.json").write_text('{"name":"fono","scripts":{"test":"echo 2 passed"}}\n')
    (tools / "npm").write_text("#!/bin/sh\necho 2 passed\n")
    (tools / "npm").chmod(0o755)
    git = ["git", "-c", "user.name=can", "-c", "user.email=can@cupola.example"]
    for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "Start"]):
        subprocess.run([*git, *args], cwd=work, check=True)

    handler = type("Script", (Model,), {"work": work})
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    command, extra = agent(name, home, work, f"http://127.0.0.1:{server.server_port}")
    program = shutil.which(command[0])
    if not program:
        raise SystemExit(f"{command[0]} is not on PATH")
    version = subprocess.run([program, "--version"], capture_output=True, text=True, env={**os.environ, **extra, "HOME": str(home)})
    env = {
        "PATH": f"{tools}:{os.environ['PATH']}", "HOME": str(home), "TERM": "xterm-256color",
        "COLORTERM": "truecolor", "LANG": "C.UTF-8", "USER": "can", **extra,
    }

    def launch(command):
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(work)
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
            os.execve(program, command, env)
        return pid, fd

    def stop(pid, fd):
        try:
            os.killpg(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)
        os.close(fd)

    if name == "opencode":
        # It installs a package on its first start and hardly moves meanwhile.
        warm = Path("/tmp/demo-opencode-packages")
        folders = [".config/opencode/node_modules", ".cache/opencode"]
        if not warm.exists():
            pid, fd = launch(command[:1])
            until = time.monotonic() + 45
            while time.monotonic() < until:
                if select.select([fd], [], [], 0.1)[0]:
                    os.read(fd, 65536)
            stop(pid, fd)
            for folder in folders:
                if (home / folder).exists() and not (warm / folder).exists():
                    shutil.copytree(home / folder, warm / folder, symlinks=True, dirs_exist_ok=True)
        else:
            for folder in folders:
                if (warm / folder).exists():
                    shutil.copytree(warm / folder, home / folder, symlinks=True, dirs_exist_ok=True)
    def session(first):
        """The screen from one step on, until the end or until it stops."""
        turn = [(0.9, None, "working")]
        for i, mark in enumerate(MARKS[first:]):
            at = THINK + 2 + i * STEP
            turn.append((at, None, mark))
            if name == "copilot" and mark == "hidden":
                # It takes no answer before the whole command was on the screen.
                turn += [(at + 0.1 * n, b"\x1b[6~", None) for n in range(1, 13)]
                at += 1.2
                turn.append((at + 0.3, None, "scrolled"))
            if mark == "long" and name != "opencode":
                # Its number picks a choice, whatever is highlighted.
                turn += [(at + 0.2, b"\x1b[B", None), (at + 0.5, None, "moved")]
            numbers = mark != "question" if name == "copilot" else name != "opencode" or mark == "question"
            if mark != "finished":
                turn.append((at + 0.8, b"1" if numbers else b"\r", None))
        pid, fd = launch(command)
        decoder = codecs.getincrementaldecoder("utf-8")("replace")
        start, events, plan = time.monotonic(), [], []
        while plan or turn:
            now = time.monotonic() - start
            if handler.asked and turn:
                plan += [(handler.asked - start + at, key, mark) for at, key, mark in turn]
                turn = []
            if now > 60:
                raise SystemExit(f"{name} did not ask the model anything")
            while plan and plan[0][0] <= now:
                _, key, mark = plan.pop(0)
                if key:
                    os.write(fd, key)
                if mark and first and mark == "working":
                    continue
                if mark in MARKS and handler.served < MARKS.index(mark):
                    plan = []
                    break
                if mark:
                    events.append([round(now, 4), "m", mark])
            if not select.select([fd], [], [], 0.01)[0]:
                continue
            try:
                data = os.read(fd, 65536)
            except OSError:
                break
            for question, answer in ANSWERS:
                if question in data:
                    os.write(fd, answer)
            text = decoder.decode(data)
            if text:
                events.append([round(time.monotonic() - start, 4), "o", text])
        stop(pid, fd)
        return events

    # OpenCode sometimes never acts on an answer that it got. Then it goes on
    # from that step in a new session.
    events, tries = [], 0
    while not handler.finished:
        tries += 1
        if tries > 12:
            raise SystemExit(f"{name} {cols}: stopped before the end")
        first = handler.served
        if not first:
            events = []
        else:
            cut = next(i for i, e in enumerate(events) if e[1:] == ["m", MARKS[first]])
            events = events[:cut] + [[events[cut - 1][0], "o", "\x1bc"]]
        handler.first, handler.asked = first, None
        offset = events[-1][0] if events else 0
        events += [[round(offset + at, 4), *event] for at, *event in session(first)]
    server.shutdown()
    shutil.rmtree(base, ignore_errors=True)
    HERE.mkdir(exist_ok=True)
    with open(HERE / f"{name}-{cols}.cast", "w", encoding="utf-8") as out:
        title = f"{name}: {(version.stdout or version.stderr).strip().splitlines()[0]}"
        out.write(json.dumps({"version": 2, "width": cols, "height": rows, "title": title}) + "\n")
        for event in events:
            out.write(json.dumps(event, ensure_ascii=False) + "\n")
    return title


if __name__ == "__main__":
    names = sys.argv[1:] or AGENTS
    # fork() and threads in one process do not mix, so each recording is its own.
    if len(names) == 2 and names[1].isdigit():
        size = next(s for s in SIZES if str(s[0]) == names[1])
        print(record(names[0], *size))
    else:
        jobs = [(n, str(c)) for n in names for c, _ in SIZES]
        with ThreadPoolExecutor(5) as pool:
            for job in pool.map(lambda j: subprocess.run([sys.executable, __file__, *j]), jobs):
                job.check_returncode()
