import base64
import hashlib
import json
import sys
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

NEW, OLD = "2026-07-28", "2025-06-18"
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
]
CODES, ACCESS, REFRESH, CLIENTS = {}, {}, set(), {"own-app": "app-secret"}
COUNT = {"n": 0, "refreshed": 0, "signed_in": 0}


def token(kind):
    COUNT["n"] += 1
    return f"{kind}-{COUNT['n']}"


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    @property
    def base(self):
        return f"http://127.0.0.1:{self.server.server_port}"

    def send(self, status, body=None, headers=(), kind="application/json"):
        data = b"" if body is None else (body if isinstance(body, bytes) else json.dumps(body).encode())
        self.send_response(status)
        for k, v in headers:
            self.send_header(k, v)
        if data:
            self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self):
        return self.rfile.read(int(self.headers.get("Content-Length") or 0))

    def challenge(self, name):
        meta = f"{self.base}/.well-known/oauth-protected-resource/{name}/mcp"
        self.send(401, {"error": "unauthorized"}, [("WWW-Authenticate", f'Bearer resource_metadata="{meta}", scope="tools"')])

    def do_GET(self):
        url = urllib.parse.urlsplit(self.path)
        ask = dict(urllib.parse.parse_qsl(url.query))
        parts = url.path.strip("/").split("/")
        if parts[:2] == [".well-known", "oauth-protected-resource"] and len(parts) == 4:
            name = parts[2]
            if name in ("auth", "closed"):
                return self.send(200, {
                    "resource": f"{self.base}/{name}/mcp",
                    "authorization_servers": [f"{self.base}/{name}-login"],
                    "scopes_supported": ["tools"],
                })
        if parts[:2] == [".well-known", "oauth-authorization-server"] and parts[-1] in ("auth-login", "closed-login"):
            issuer = f"{self.base}/{parts[-1]}"
            meta = {
                "issuer": issuer,
                "authorization_endpoint": f"{issuer}/authorize",
                "token_endpoint": f"{issuer}/token",
                "response_types_supported": ["code"],
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "code_challenge_methods_supported": ["S256"],
                "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
                "authorization_response_iss_parameter_supported": True,
            }
            if parts[-1] == "auth-login":
                meta["registration_endpoint"] = f"{issuer}/register"
            return self.send(200, meta)
        if parts[-1] == "authorize":
            assert ask["code_challenge_method"] == "S256" and ask["client_id"] in CLIENTS, ask
            back = {"state": ask["state"], "iss": f"{self.base}/{parts[0]}"}
            if ask.get("scope") == "decline":
                back["error"] = "access_denied"
            else:
                code = token("code")
                CODES[code] = (ask["code_challenge"], ask["client_id"], ask["redirect_uri"])
                back["code"] = code
            return self.send(302, None, [("Location", ask["redirect_uri"] + "?" + urllib.parse.urlencode(back))])
        if parts == ["count"]:
            return self.send(200, COUNT)
        self.send(405 if parts[-1] == "mcp" else 404)

    def do_DELETE(self):
        self.send(200)

    def do_POST(self):
        raw = self.body()
        parts = urllib.parse.urlsplit(self.path).path.strip("/").split("/")
        if parts[-1] == "register":
            wanted = json.loads(raw)
            assert wanted["redirect_uris"][0].startswith("http://127.0.0.1:"), wanted
            client = token("client")
            CLIENTS[client] = None
            return self.send(201, {**wanted, "client_id": client})
        if parts[-1] == "token":
            return self.token(dict(urllib.parse.parse_qsl(raw.decode())))
        if parts[-1] != "mcp":
            return self.send(404)
        auth = self.headers.get("Authorization", "")
        if parts[0] == "key" and (auth != "Bearer letmein" or self.headers.get("X-Team") != "blue"):
            return self.send(401, {"error": "bad key"}, [("WWW-Authenticate", "Bearer")])
        if parts[0] in ("auth", "closed"):
            left = ACCESS.get(auth.removeprefix("Bearer "), 0)
            if left <= 0:
                return self.challenge(parts[0])
            ACCESS[auth.removeprefix("Bearer ")] = left - 1
        self.rpc(parts[0], json.loads(raw))

    def token(self, form):
        client = form.get("client_id")
        secret = form.get("client_secret")
        basic = self.headers.get("Authorization", "")
        if basic.startswith("Basic "):
            client, secret = map(urllib.parse.unquote, base64.b64decode(basic[6:]).decode().split(":", 1))
        if client not in CLIENTS or CLIENTS[client] != secret:
            return self.send(401, {"error": "invalid_client"})
        if form["grant_type"] == "authorization_code":
            challenge, owner, redirect = CODES.pop(form["code"], (None, None, None))
            made = base64.urlsafe_b64encode(hashlib.sha256(form["code_verifier"].encode()).digest()).rstrip(b"=").decode()
            if challenge != made or owner != client or redirect != form["redirect_uri"]:
                return self.send(400, {"error": "invalid_grant"})
            COUNT["signed_in"] += 1
        else:
            if form.get("refresh_token") not in REFRESH:
                return self.send(400, {"error": "invalid_grant"})
            REFRESH.discard(form["refresh_token"])
            COUNT["refreshed"] += 1
        access, refresh = token("access"), token("refresh")
        ACCESS[access] = 3
        REFRESH.add(refresh)
        self.send(200, {"access_token": access, "refresh_token": refresh, "token_type": "Bearer", "expires_in": 3600, "scope": "tools"})

    def rpc(self, name, msg):
        method, id_ = msg.get("method"), msg.get("id")
        if id_ is None:
            return self.send(202)
        old = name == "old"
        extra = {} if old else {"resultType": "complete"}
        headers = []

        def fail(code, text, status=200, data=None):
            error = {"code": code, "message": text, **({"data": data} if data else {})}
            self.send(status, {"jsonrpc": "2.0", "id": id_, "error": error})

        if old:
            if method == "initialize":
                headers = [("Mcp-Session-Id", "s1")]
                result = {"protocolVersion": OLD, "capabilities": {"tools": {}}, "serverInfo": {"name": "old", "version": "1"}}
            elif self.headers.get("Mcp-Session-Id") != "s1":
                return self.send(400, {"jsonrpc": "2.0", "id": "server-error", "error": {"code": -32600, "message": "Missing session ID"}})
        elif method == "server/discover":
            result = {"supportedVersions": [NEW], "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private"}
        elif self.headers.get("MCP-Protocol-Version") != NEW:
            return fail(-32022, "Unsupported protocol version", 400, {"supported": [NEW], "requested": OLD})
        if method == "tools/list":
            result = {"tools": TOOLS, **({} if old else {"ttlMs": 0, "cacheScope": "private"})}
        elif method == "tools/call":
            if msg["params"]["name"] == "add":
                args = msg["params"]["arguments"]
                result = {"content": [{"type": "text", "text": str(args["a"] + args["b"])}]}
            else:
                result = {"content": [{"type": "text", "text": "it broke"}], "isError": True}
        elif method not in ("initialize", "server/discover"):
            return fail(-32601, "no such method", 200 if old else 404)
        answer = {"jsonrpc": "2.0", "id": id_, "result": {**result, **extra}}
        if old:
            data = f"event: message\ndata: {json.dumps(answer)}\n\n".encode()
            return self.send(200, data, headers, "text/event-stream")
        self.send(200, answer, headers)


server = ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler)
print(server.server_port, flush=True)
server.serve_forever()
