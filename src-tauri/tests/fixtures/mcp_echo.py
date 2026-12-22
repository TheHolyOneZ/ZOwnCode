import json
import sys
import threading

LOCK = threading.Lock()
SLOW = {}

TOOLS = [
    {
        "name": "add",
        "description": "Add two numbers.",
        "inputSchema": {
            "type": "object",
            "properties": {"a": {"type": "number"}, "b": {"type": "number"}},
            "required": ["a", "b"],
        },
    },
    {"name": "fail", "description": "Always fails.", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "slow", "description": "Answers after 30 seconds.", "inputSchema": {"type": "object", "properties": {}}},
]


def reply(id_, result):
    with LOCK:
        SLOW.pop(id_, None)
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": id_, "result": result}) + "\n")
        sys.stdout.flush()


for line in sys.stdin:
    msg = json.loads(line)
    method, id_ = msg.get("method"), msg.get("id")
    if id_ is None:
        if method == "notifications/cancelled":
            timer = SLOW.pop(msg["params"]["requestId"], None)
            if timer:
                timer.cancel()
        continue
    if method == "initialize":
        reply(id_, {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "echo", "version": "1"}})
    elif method == "tools/list":
        reply(id_, {"tools": TOOLS})
    elif method == "tools/call":
        name, args = msg["params"]["name"], msg["params"].get("arguments", {})
        if name == "add":
            reply(id_, {"content": [{"type": "text", "text": str(args["a"] + args["b"])}]})
        elif name == "slow":
            timer = threading.Timer(30, reply, (id_, {"content": [{"type": "text", "text": "done"}]}))
            timer.daemon = True
            SLOW[id_] = timer
            timer.start()
        else:
            reply(id_, {"content": [{"type": "text", "text": "it broke"}], "isError": True})
    else:
        with LOCK:
            sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": id_, "error": {"code": -32601, "message": "no such method"}}) + "\n")
            sys.stdout.flush()
