"""Run the real Windows Codex transport with an isolated profile and synthetic SSE responses."""
import json
import os
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import subprocess
import tempfile
import threading
import time


def event(kind, **params):
    payload = json.dumps(dict(type=kind, **params))
    return f'event: {kind}\ndata: {payload}\n\n'.encode()


class Loopback(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        assert self.path == "/v1/responses"
        self.rfile.read(int(self.headers['content-length']))
        self.server.count += 1
        n = self.server.count
        if n > 18:
            time.sleep(30)  # Leave the final turn pending for turn/interrupt.
            return
        text = "local-test"
        item = dict(type="message", id=f"msg_{n}", role="assistant", status="completed",
                    content=[dict(type="output_text", text=text, annotations=[])])
        data = b''.join([
            event("response.created", response=dict(id=f"resp_{n}", output=[], status="in_progress")),
            event("response.output_item.added", output_index=0, item=dict(item, content=[], status="in_progress")),
            event("response.output_text.delta", delta=text, output_index=0, item_id=item['id'], content_index=0),
            event("response.output_item.done", output_index=0, item=item),
            event("response.completed", response=dict(id=f"resp_{n}", output=[item], status="completed")),
        ])
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    result = subprocess.check_output(["cargo", "test", "--release", "--locked", "--no-run", "--message-format=json"])
    exe = next(obj["executable"] for obj in map(json.loads,result.splitlines())
               if obj.get("executable") and obj.get("profile",{}).get("test"))
    with tempfile.TemporaryDirectory(dir=Path(".work").resolve(), ignore_cleanup_errors=True) as tmp, \
            ThreadingHTTPServer(("127.0.0.1", 0), Loopback) as server:
        server.count = 0
        threading.Thread(target=server.serve_forever, daemon=True).start()
        allowed = ("systemroot", "comspec", "path", "temp", "tmp", "windir", "pathext", "programdata", "systemdrive")
        env = {k:v for k,v in os.environ.items() if k.lower() in allowed}
        env.update(USERPROFILE=tmp, CODEX_HOME=tmp, CODEXBOX_FIXTURE=tmp, HOME=tmp, APPDATA=tmp, LOCALAPPDATA=tmp,
                   NO_PROXY="localhost,127.0.0.1", HTTPS_PROXY="http://127.0.0.1:1")
        Path(tmp,"config.toml").write_text(f'''model_provider="local_test"
model="gpt-5.4"
[model_providers.local_test]
name="local_test"
base_url="http://127.0.0.1:{server.server_port}/v1"
wire_api="responses"
''', encoding="utf8")
        try:
            env["RUST_BACKTRACE"]="1"
            run=subprocess.run([exe,"--ignored","--exact","agent::tests::local_provider"],env=env,cwd=tmp,capture_output=True,timeout=120)
            print((run.stdout+run.stderr).decode("utf8",errors="replace"))
            print(f"Local turns: {server.count}, result {run.returncode}")
            if run.returncode:
                import sqlite3
                db=Path(tmp,"state_5.sqlite")
                if db.is_file():
                    with sqlite3.connect(db) as conn:
                        print(conn.execute("SELECT source,thread_source,archived,rollout_path IS NOT NULL FROM threads").fetchall())
                raise SystemExit(1)
            assert server.count == 19
        finally:
            server.shutdown()
