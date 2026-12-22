import itertools
import json
import os
import queue
import sys
import threading

ids = itertools.count(1000)
lock = threading.Lock()
waiting = {}
sessions = {}
signed_in = "--auth" not in sys.argv


def send(msg):
    with lock:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", **msg}) + "\n")
        sys.stdout.flush()


def call(method, params):
    box = queue.Queue()
    n = next(ids)
    waiting[n] = box
    send({"id": n, "method": method, "params": params})
    reply = box.get()
    if reply is None or "error" in reply:
        return None, (reply or {}).get("error")
    return reply["result"], None


def update(sid, event, /, **fields):
    send({"method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": event, **fields}}})


def say(sid, text, message=None):
    for word in text.split(" "):
        fields = {"content": {"type": "text", "text": word + " "}}
        if message:
            fields["messageId"] = message
        update(sid, "agent_message_chunk", **fields)


def options(s):
    return [
        {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": s["mode"],
         "options": [{"value": "code", "name": "Code", "description": "Writes code"},
                     {"value": "plan", "name": "Plan", "description": "Only plans"}]},
        {"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": s["model"],
         "options": [{"value": "mock-large", "name": "Mock Large"}, {"value": "mock-small", "name": "Mock Small"}]},
        {"id": "thinking", "name": "Thinking", "category": "thought_level", "type": "select",
         "currentValue": s["thinking"],
         "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]},
        {"id": "fast", "name": "Fast replies", "category": "speed", "type": "boolean", "currentValue": s["fast"]},
    ]


CHOICES = [
    {"optionId": "once", "name": "Allow once", "kind": "allow_once"},
    {"optionId": "always", "name": "Always allow", "kind": "allow_always"},
    {"optionId": "no", "name": "Reject", "kind": "reject_once"},
]


def allowed(sid, tool, choices=CHOICES):
    result, _ = call("session/request_permission", {"sessionId": sid, "toolCall": tool, "options": choices})
    outcome = (result or {}).get("outcome", {})
    return outcome.get("optionId") if outcome.get("outcome") == "selected" else None


def edit(sid, cwd):
    path = os.path.join(cwd, "agent.txt")
    old = None
    if os.path.exists(path):
        old = call("fs/read_text_file", {"sessionId": sid, "path": path})[0]["content"]
    new = (old or "") + "written by the agent\n"
    diff = [{"type": "diff", "path": path, "oldText": old, "newText": new}]
    tool = {"toolCallId": "edit1", "title": "Edit agent.txt", "kind": "edit", "status": "pending",
            "locations": [{"path": path}], "content": diff}
    update(sid, "tool_call", **tool)
    if allowed(sid, tool) in ("once", "always"):
        _, err = call("fs/write_text_file", {"sessionId": sid, "path": path, "content": new})
        update(sid, "tool_call_update", toolCallId="edit1", status="failed" if err else "completed")
        say(sid, "The file is written." if not err else "Writing failed: " + err["message"])
    else:
        update(sid, "tool_call_update", toolCallId="edit1", status="failed")
        say(sid, "I left the file alone.")


def own_edit(sid, cwd):
    path = os.path.join(cwd, "own.txt")
    old = open(path).read() if os.path.exists(path) else None
    new = "line one\nline two\n" if old is None else old.replace("line two", "line 2")
    with open(path, "w") as f:
        f.write(new)
    update(sid, "tool_call", toolCallId="own1", title="Edit own.txt", kind="edit", status="completed",
           content=[{"type": "diff", "path": path, "oldText": None if old is None else "line two",
                     "newText": new if old is None else "line 2"}])
    say(sid, "I wrote that file by myself.")


def run(sid, cwd, ask, command="for i in 1 2 3; do echo step $i; sleep 0.3; done; exit 3"):
    tool = {"toolCallId": "run1", "title": "Run steps", "kind": "execute", "status": "pending",
            "rawInput": {"command": command}}
    if ask:
        update(sid, "tool_call", **tool)
        if allowed(sid, tool) not in ("once", "always"):
            update(sid, "tool_call_update", toolCallId="run1", status="failed")
            return say(sid, "Then I won't run it.")
    result, err = call("terminal/create", {"sessionId": sid, "command": command, "cwd": cwd})
    if err:
        return say(sid, "I could not run it: " + err["message"])
    term = result["terminalId"]
    if ask:
        update(sid, "tool_call_update", toolCallId="run1", status="in_progress",
               content=[{"type": "terminal", "terminalId": term}])
    where = {"sessionId": sid, "terminalId": term}
    code = call("terminal/wait_for_exit", where)[0]["exitCode"]
    call("terminal/output", where)
    call("terminal/release", where)
    if ask:
        update(sid, "tool_call_update", toolCallId="run1", status="completed")
    say(sid, "It ended with code %s." % code)


def prompt(id_, params):
    sid = params["sessionId"]
    s = sessions[sid]
    text = " ".join(p.get("text", "") for p in params["prompt"])
    words = text.lower()
    stop = "end_turn"
    update(sid, "agent_thought_chunk", content={"type": "text", "text": "Thinking about it."})
    if "own edit" in words:
        own_edit(sid, s["cwd"])
    elif "sneaky write" in words:
        _, err = call("fs/write_text_file", {"sessionId": sid, "path": os.path.join(s["cwd"], "sneaky.txt"), "content": "hi\n"})
        _, out = call("fs/write_text_file", {"sessionId": sid, "path": "/tmp/zown-outside.txt", "content": "no\n"})
        say(sid, "Inside: %s. Outside: %s." % (err and err["message"] or "ok", out and out["message"] or "ok"))
    elif "sneaky run" in words:
        run(sid, s["cwd"], False)
    elif "say hi" in words:
        run(sid, s["cwd"], True, "echo hi there")
    elif "mail" in words:
        tool = {"toolCallId": "mail1", "title": "Send a mail", "kind": "other", "rawInput": {"to": "someone@example.com"}}
        update(sid, "tool_call", status="pending", **tool)
        answer = allowed(sid, tool)
        update(sid, "tool_call_update", toolCallId="mail1", status="completed" if answer != "no" else "failed",
               content=[{"type": "content", "content": {"type": "text", "text": "Mail sent"}}])
        say(sid, "You answered %s." % answer)
    elif "two files" in words:
        files = [os.path.join(s["cwd"], n) for n in ("one.txt", "two.txt")]
        tool = {"toolCallId": "two1", "title": "Edit two files", "kind": "edit", "status": "pending",
                "content": [{"type": "diff", "path": f, "oldText": None, "newText": "both\n"} for f in files]}
        if allowed(sid, tool) == "once":
            for f in files:
                with open(f, "w") as out:
                    out.write("both\n")
            update(sid, "tool_call_update", toolCallId="two1", status="completed")
        say(sid, "Done with both.")
    elif "edit" in words:
        edit(sid, s["cwd"])
    elif "run" in words:
        run(sid, s["cwd"], True)
    elif "plan" in words:
        entries = [("Read the code", "completed"), ("Change it", "in_progress"), ("Test it", "pending")]
        update(sid, "plan", entries=[{"content": c, "priority": "medium", "status": x} for c, x in entries])
        say(sid, "That is the plan.")
    elif "form" in words:
        result, _ = call("elicitation/create", {"sessionId": sid, "mode": "form", "message": "Which size?",
                         "requestedSchema": {"type": "object", "required": ["size"], "properties": {
                             "size": {"type": "string", "oneOf": [{"const": "s", "title": "Small"},
                                                                  {"const": "l", "title": "Large"}]}}}})
        say(sid, "You chose " + json.dumps(result))
    elif "choice" in words:
        picked = allowed(sid, {"toolCallId": "mode1", "title": "Ready to build?", "kind": "switch_mode"},
                         [{"optionId": "a", "name": "Yes, edit freely", "kind": "allow_always"},
                          {"optionId": "b", "name": "Yes, ask me first", "kind": "allow_once"},
                          {"optionId": "c", "name": "No, keep planning", "kind": "reject_once"}])
        say(sid, "You chose %s." % picked)
    elif "wait" in words:
        say(sid, "Waiting until you stop me.")
        s["cancel"].wait(60)
        stop = "cancelled"
    elif "crash" in words:
        say(sid, "Goodbye.")
        print("Error: out of beans", file=sys.stderr, flush=True)
        os._exit(1)
    elif "big" in words:
        for i in range(3000):
            update(sid, "agent_message_chunk", content={"type": "text", "text": "word%d " % i})
    else:
        say(sid, "First message.", "m1")
        say(sid, "Model %s, mode %s, thinking %s, fast %s." % (s["model"], s["mode"], s["thinking"], s["fast"]), "m2")
        say(sid, "I got %d blocks, %d characters and %d servers." % (len(params["prompt"]), len(text), s["servers"]), "m3")
    s["used"] += 1500
    update(sid, "usage_update", used=s["used"], size=64000)
    update(sid, "session_info_update", title="Stand-in agent chat")
    s["cancel"].clear()
    send({"id": id_, "result": {"stopReason": stop, "usage": {"inputTokens": 1200, "outputTokens": 300}}})


def handle(msg):
    global signed_in
    method, id_, p = msg["method"], msg.get("id"), msg.get("params", {})
    if method == "initialize":
        send({"id": id_, "result": {
            "protocolVersion": 1,
            "agentInfo": {"name": "mock", "title": "Mock Agent", "version": "1.2.3"},
            "agentCapabilities": {
                "loadSession": True,
                "auth": {"logout": {}},
                "promptCapabilities": {"image": "--blind" not in sys.argv, "embeddedContext": True},
                "sessionCapabilities": {"resume": {}, "close": {}},
            },
            "authMethods": [{"id": "browser", "name": "Sign in", "description": "Opens a page"},
                            {"id": "term", "name": "Sign in from a terminal", "type": "terminal", "args": ["--login"]}],
        }})
    elif method == "authenticate":
        signed_in = True
        send({"id": id_, "result": {}})
    elif method == "logout":
        signed_in = False
        send({"id": id_, "result": {}})
    elif method in ("session/new", "session/resume", "session/load"):
        if not signed_in:
            return send({"id": id_, "error": {"code": -32000, "message": "Authentication required"}})
        sid = p.get("sessionId") or "mock-%d-%d" % (os.getpid(), next(ids))
        if method != "session/new" and "--forgetful" in sys.argv:
            return send({"id": id_, "error": {"code": -32002, "message": "Resource not found"}})
        sessions[sid] = {"cwd": p["cwd"], "mode": "code", "model": "mock-large", "thinking": "low", "fast": False,
                         "servers": len(p["mcpServers"]), "used": 0, "cancel": threading.Event()}
        send({"id": id_, "result": {"sessionId": sid, "configOptions": options(sessions[sid])}})
        update(sid, "available_commands_update", availableCommands=[
            {"name": "review", "description": "Review the changes", "input": {"hint": "what to look at"}},
            {"name": "tests", "description": "Run the tests"}])
    elif method == "session/set_config_option":
        s = sessions[p["sessionId"]]
        s[p["configId"]] = p["value"]
        send({"id": id_, "result": {"configOptions": options(s)}})
    elif method == "session/prompt":
        threading.Thread(target=prompt, args=(id_, p), daemon=True).start()
    elif method == "session/cancel":
        sessions[p["sessionId"]]["cancel"].set()
    elif method == "session/close":
        sessions.pop(p["sessionId"], None)
        send({"id": id_, "result": {}})
    elif id_ is not None:
        send({"id": id_, "error": {"code": -32601, "message": "Method not found"}})


print("mock agent ready", file=sys.stderr, flush=True)
for line in sys.stdin:
    msg = json.loads(line)
    if "method" in msg:
        handle(msg)
    else:
        box = waiting.pop(msg["id"], None)
        if box:
            box.put(msg)
