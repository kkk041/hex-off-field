"""Accept one-time room authorizations only from the configured website origin."""
import json
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock


PAIR_PORT = 38717
PAIR_HOST = "127.0.0.1"
PAIR_CODE = re.compile(r"[a-f0-9]{32}\Z")


class LocalPairing:
    def __init__(self, origin):
        self.origin = origin
        self.status = "checking"
        self.code = None
        self.lock = Lock()

    def publish(self, status):
        with self.lock:
            if self.code is None:
                self.status = status

    def take_code(self):
        with self.lock:
            code, self.code = self.code, None
            return code

    def accept(self, code):
        with self.lock:
            if self.status != "available" or self.code is not None:
                return False
            self.code = code
            self.status = "connecting"
            return True


class PairHandler(BaseHTTPRequestHandler):
    timeout = 2

    def log_message(self, *_args):
        pass

    def allowed(self):
        return (self.headers.get("Host") == f"{PAIR_HOST}:{self.server.server_port}"
                and self.headers.get("Origin") in self.server.origins)

    def respond(self, status, payload=None):
        data = json.dumps(payload).encode() if payload is not None else b""
        self.send_response(status)
        if self.allowed():
            self.send_header("Access-Control-Allow-Origin", self.headers["Origin"])
            self.send_header("Vary", "Origin")
            if self.command == "OPTIONS" and status == 204:
                self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
                self.send_header("Access-Control-Allow-Headers", "Content-Type")
                if self.headers.get("Access-Control-Request-Private-Network") == "true":
                    self.send_header("Access-Control-Allow-Private-Network", "true")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if data:
            self.wfile.write(data)

    def do_OPTIONS(self):
        allowed = self.allowed() and (self.path in ("/status", "/pair")
                                      or self.path == "/draft" and self.server.draft_bridge)
        self.respond(204 if allowed else 403)

    def do_GET(self):
        if not self.allowed() or self.path != "/status":
            self.respond(403)
            return
        self.respond(200, {"status": self.server.pairing.status, "draftBridge": self.server.draft_bridge})

    def do_POST(self):
        draft = self.path == "/draft" and self.server.draft_bridge
        if not self.allowed() or not (draft or self.path == "/pair"):
            self.respond(403)
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if self.headers.get_content_type() != "application/json" or not 0 < length <= (65536 if draft else 256):
                self.respond(400)
                return
            data = json.loads(self.rfile.read(length))
            code = data.get("code")
        except (ValueError, AttributeError, RecursionError):
            self.respond(400)
            return
        if draft:
            status, response = self.server.pairing.exchange(self.headers["Origin"], data)
            self.respond(status, response)
            return
        if not isinstance(code, str) or not PAIR_CODE.fullmatch(code):
            self.respond(400)
            return
        pairing = self.server.pairing
        accepted = (pairing.accept_web(code, self.headers["Origin"], data.get("channel"))
                    if self.server.draft_bridge else pairing.accept(code))
        self.respond(202 if accepted else 409)


def create_pair_server(origin, port=PAIR_PORT, *, bridge=None):
    server = ThreadingHTTPServer((PAIR_HOST, port), PairHandler)
    server.origins = {origin}
    if bridge and origin == "https://hexofffield.com":
        server.origins.add("https://www.hexofffield.com")
    server.draft_bridge = bridge is not None
    server.pairing = bridge or LocalPairing(origin)
    return server
