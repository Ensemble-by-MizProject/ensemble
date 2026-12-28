"""Exercise the installed Codex CLI with a local Responses fixture on Linux."""

import http.server
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import threading

ENSEMBLE = Path(__file__).resolve().parents[3] / "target/debug/ensemble"


class Fixture(http.server.BaseHTTPRequestHandler):
    requests = []

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        data = self.rfile.read(int(self.headers["Content-Length"]))
        if self.headers.get("Content-Encoding") == "zstd":
            data = subprocess.check_output(["zstd", "-d", "-c"], input=data)
        self.requests.append(json.loads(data))
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()

        def emit(event, **params):
            payload = json.dumps({"type": event, **params})
            self.wfile.write(f"event: {event}\ndata: {payload}\n\n".encode())
            self.wfile.flush()

        msg_id = f"msg_{len(self.requests)}"
        response_id = f"resp_{len(self.requests)}"
        message = dict(id=msg_id, type="message", role="assistant", phase="final_answer", content=[])
        emit("response.created", response=dict(id=response_id, status="in_progress", output=[]))
        emit("response.output_item.added", output_index=0, item=message)
        text = "Ensemble fixture reply."
        emit("response.output_text.delta", item_id=msg_id, output_index=0, content_index=0, delta=text)
        message["content"] = [dict(type="output_text", text=text, annotations=[])]
        emit("response.output_item.done", output_index=0, item=message)
        usage = dict(input_tokens=111, output_tokens=7, total_tokens=118,
                     input_tokens_details={"cached_tokens": 10},
                     output_tokens_details={"reasoning_tokens": 1})
        emit("response.completed", response=dict(id=response_id, status="completed",
                                                 output=[message], usage=usage))


def check_bridge(env):
    messages = [
        {"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "test", "version": "1"}}},
        {"method": "initialized"},
        {"id": 2, "method": "mcpServerStatus/list", "params": {"serverName": "ensemble"}},
    ]
    with subprocess.Popen(
        ["codex", "app-server", "--listen", "stdio://"], cwd=env["HOME"], env=env,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as proc:
        try:
            for request in messages:
                proc.stdin.write(json.dumps(request) + "\n")
                proc.stdin.flush()
                if "id" not in request:
                    continue
                for line in proc.stdout:
                    response = json.loads(line)
                    if response.get("id") == request["id"]:
                        assert "error" not in response, response.get("error")
                        break
                else:
                    raise RuntimeError("CLI exited before responding")
            entry = next(e for e in response["result"]["data"] if e["name"] == "ensemble")
            assert "get_chapter" in entry["tools"], list(entry["tools"])[:5]
            print("Codex discovered", len(entry["tools"]), "Ensemble tools")
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


def smoke(home, port):
    env = dict(PATH=os.environ["PATH"], HOME=home, XDG_CONFIG_HOME=home, XDG_DATA_HOME=home,
               XDG_RUNTIME_DIR=home, CODEX_HOME=home, ENSEMBLE_CONFIG_DIR=home,
               ENSEMBLE_MCP_CONFIG_DIR=home, ENSEMBLE_DATA_DIR=home, LANG="C.UTF-8")
    config = Path(home) / "config.toml"
    config.write_text(f'''model = "gpt-6.3-astra"
model_provider = "fixture"
[model_providers.fixture]
name = "Local test"
base_url = "http://127.0.0.1:{port}/v1"
wire_api = "responses"
requires_openai_auth = false
''')

    def run(*args, fail=False):
        proc = subprocess.run([ENSEMBLE, "agent", *args], env=env, cwd=home,
                              capture_output=True, timeout=60, text=True)
        assert (proc.returncode == 0) != fail, proc.stderr
        return proc.stdout + proc.stderr

    assert run("models", "codex").strip()
    ask = ("ask", "--provider", "codex", "--model", "gpt-6.3-astra")
    reply = run(*ask, "synthetic-first")
    assert reply.count("Ensemble fixture reply.") == 1
    thread_id = re.search(r"Conversation ID: (\S+)", reply)[1]
    assert thread_id in run(*ask, "--conversation", thread_id, "synthetic-second")
    assert "synthetic-first" in str(Fixture.requests[-1]["input"])
    run(*ask, "--side-question", "synthetic-side")
    assert "synthetic-first" not in str(Fixture.requests[-1]["input"])
    before = len(Fixture.requests)
    run("orchestrate", "--planner-provider", "codex", "--worker-provider", "codex",
        "--no-review", "synthetic-plan")
    assert len(Fixture.requests) == before + 2
    run("haa2a", "--provider", "codex", "--agents", "Solo:gpt-6.3-astra", "synthetic-room")
    assert len(Fixture.requests) == before + 3
    assert "MCP config updated: true" in run("install", "codex")
    assert "MCP config updated: false" in run("install", "codex")
    assert "--mcp-bridge" in config.read_text()
    check_bridge(env)
    conflict = config.read_text().replace("--mcp-bridge", "--conflict")
    config.write_text(conflict)
    run("install", "codex", fail=True)
    assert config.read_text() == conflict
    print("PASS", len(Fixture.requests), "local model requests")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp, http.server.ThreadingHTTPServer(
        ("127.0.0.1", 0), Fixture
    ) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            smoke(temp, server.server_port)
        finally:
            server.shutdown()
