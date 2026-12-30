"""A scripted model on localhost: speaks just enough of the Anthropic Messages
API and the OpenAI Responses API for the real Claude Code and Codex to run a
turn without an account. The programs and what they draw are real; only the
words of the reply are written here."""

import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

REPLY = """I ran the tests and read the failure. The retry loop in `queue.rs` counts an attempt before it knows whether the send worked, so the last retry is lost.

## What I changed

1. **Count after the send.** The attempt is recorded once the result is known.
2. **Keep the order.** A message that waits for its retry no longer blocks the ones behind it.
3. **Test the edge.** A new test sends five times and expects the fifth to arrive.

```rust
fn deliver(&mut self, message: Message) -> Result<()> {
    for attempt in 1..=MAX_ATTEMPTS {
        match self.link.send(&message) {
            Ok(()) => return Ok(()),
            Err(e) if attempt == MAX_ATTEMPTS => return Err(e.into()),
            Err(_) => self.wait(backoff(attempt)),
        }
    }
    unreachable!()
}
```

| Case | Before | After |
| --- | --- | --- |
| Fifth attempt works | lost | delivered |
| All attempts fail | lost | reported |
| Order of two messages | swapped | kept |

Türkçe karakterler de doğru görünüyor: ığüşöç İĞÜŞÖÇ. The same goes for العربية, 日本語 and emoji such as ✅ and 🚀.

The whole suite passes now. The change touches one file, and the public interface stays as it was.
"""


def pieces(size=7):
    return [REPLY[i : i + size] for i in range(0, len(REPLY), size)]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        self.reply({"data": [], "models": []})

    def reply(self, value, status=200):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def event(self, value):
        data = f"event: {value['type']}\ndata: {json.dumps(value)}\n\n".encode()
        self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
        self.wfile.flush()

    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length)
        try:
            body = json.loads(raw)
        except ValueError:
            body = {}
        path = self.path.split("?")[0]
        if path.endswith("/count_tokens"):
            return self.reply({"input_tokens": 1200})
        if not (path.endswith("/messages") or path.endswith("/responses")):
            return self.reply({})
        if path.endswith("/messages") and not body.get("stream"):
            return self.reply(self.message([{"type": "text", "text": "ok"}]))
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        # Small requests without tools are titles and the like.
        short = not body.get("tools")
        (self.anthropic if path.endswith("/messages") else self.openai)(short)
        self.wfile.write(b"0\r\n\r\n")

    def message(self, content):
        return {
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-sonnet-5-6",
            "content": content, "stop_reason": "end_turn", "stop_sequence": None,
            "usage": {"input_tokens": 1200, "output_tokens": 1},
        }

    def text(self, short):
        if short:
            return ["Fix the retry loop"]
        time.sleep(4)  # The spinner runs while the model thinks.
        return pieces()

    def anthropic(self, short):
        start = self.message([])
        start["stop_reason"] = None
        self.event({"type": "message_start", "message": start})
        self.event({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})
        for piece in self.text(short):
            self.event({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": piece}})
            time.sleep(0.04)
        self.event({"type": "content_block_stop", "index": 0})
        self.event({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None}, "usage": {"output_tokens": 420}})
        self.event({"type": "message_stop"})

    def openai(self, short):
        item = {"id": "item_1", "type": "message", "role": "assistant", "status": "in_progress", "content": []}
        self.event({"type": "response.created", "response": {"id": "resp_1", "status": "in_progress", "output": []}})
        self.event({"type": "response.output_item.added", "output_index": 0, "item": item})
        full = ""
        for piece in self.text(short):
            full += piece
            self.event({"type": "response.output_text.delta", "item_id": "item_1", "output_index": 0, "content_index": 0, "delta": piece})
            time.sleep(0.04)
        done = {**item, "status": "completed", "content": [{"type": "output_text", "text": full, "annotations": []}]}
        self.event({"type": "response.output_item.done", "output_index": 0, "item": done})
        self.event({"type": "response.completed", "response": {
            "id": "resp_1", "status": "completed", "output": [done],
            "usage": {"input_tokens": 1200, "output_tokens": 420, "total_tokens": 1620,
                      "input_tokens_details": {"cached_tokens": 0}, "output_tokens_details": {"reasoning_tokens": 0}}}})


def start():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}"
