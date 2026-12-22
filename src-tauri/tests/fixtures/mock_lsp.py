import json
import sys

PUSH = "--push" in sys.argv
docs = {}


def send(message):
    body = json.dumps({"jsonrpc": "2.0", **message}).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()


def errors(uri):
    out = [{"range": {"start": {"line": 0, "character": 0}}, "severity": 2, "message": "only a warning"}]
    for n, line in enumerate(docs[uri].split("\n")):
        if "BAD" in line:
            out.append({"range": {"start": {"line": n, "character": line.index("BAD")}}, "severity": 1, "code": "E1", "message": "BAD is not defined"})
    return out


def read():
    size = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit(0)
        if line == b"\r\n":
            return json.loads(sys.stdin.buffer.read(size))
        if line.lower().startswith(b"content-length"):
            size = int(line.split(b":")[1])


while True:
    m = read()
    method, p = m.get("method"), m.get("params") or {}
    if method == "initialize":
        caps = {"textDocumentSync": 1} if PUSH else {"textDocumentSync": 1, "diagnosticProvider": {}}
        send({"id": m["id"], "result": {"capabilities": caps}})
        send({"id": "cfg", "method": "workspace/configuration", "params": {"items": [{}, {}]}})
    elif method in ("textDocument/didOpen", "textDocument/didChange"):
        d = p["textDocument"]
        docs[d["uri"]] = d.get("text") if "text" in d else p["contentChanges"][0]["text"]
        if PUSH:
            send({"method": "textDocument/publishDiagnostics", "params": {"uri": d["uri"], "diagnostics": []}})
            send({"method": "textDocument/publishDiagnostics", "params": {"uri": d["uri"], "version": d["version"], "diagnostics": errors(d["uri"])}})
    elif method == "textDocument/diagnostic":
        send({"id": m["id"], "result": {"kind": "full", "items": errors(p["textDocument"]["uri"])}})
