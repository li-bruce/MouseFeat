"""In-memory MouseFeat room demo. Run python rooms/server.py from the repo."""
import argparse
import json
import re
import secrets
import threading
import time
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from flock import Flock, HZ, Walker

LIMIT = 8
MAX_ROOMS = 64
TTL = 45
ALPHABET = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"
HERE = Path(__file__).resolve().parent
STATIC = {
    "/": (HERE / "client/index.html", "text/html; charset=utf-8"),
    "/room.css": (HERE / "client/room.css", "text/css; charset=utf-8"),
    "/room.js": (HERE / "client/room.js", "text/javascript; charset=utf-8"),
    "/ink.wasm": (HERE.parent / "docs/site/ink.wasm", "application/wasm"),
}


@dataclass
class Member:
    id: str
    name: str
    pet: int
    walker: Walker
    seen: float
    next_cue: float = 0


class Room:
    def __init__(self, code, now):
        self.code = code
        self.flock = Flock(code)
        self.created = now
        self.serial = 0
        self.members = {}

    def advance(self, now):
        # Advance only on demand. All readers in one 250 ms interval see the
        # same world. Inactive rooms have no timers or background simulations.
        target = int((now - self.created) * HZ)
        if target > self.flock.tick and self.members:
            pets = [m.walker for m in self.members.values()]
            while self.flock.tick < target:
                self.flock.step(pets)

    def join(self, name, pet, now):
        self.serial += 1
        token = secrets.token_urlsafe(24)
        walker = self.flock.spawn([m.walker for m in self.members.values()])
        member = Member(str(self.serial), name, pet, walker, now)
        self.members[token] = member
        return dict(code=self.code, id=member.id, token=token, state=self.state())

    def state(self):
        # Explicitly select public fields. Credentials never enter a snapshot.
        return dict(code=self.code, tick=self.flock.tick, hz=HZ, limit=LIMIT,
                    members=[dict(id=m.id, name=m.name, pet=m.pet, **m.walker.pose())
                             for m in self.members.values()])


class Lobby:
    def __init__(self):
        self.rooms = {}
        self.lock = threading.Lock()
        self.next_sweep = 0

    def sweep(self, now):
        for code, room in list(self.rooms.items()):
            for key, member in list(room.members.items()):
                if now - member.seen >= TTL:
                    del room.members[key]
            if not room.members:
                del self.rooms[code]
        self.next_sweep = now + 1

    def request(self, code, op, key, body):
        # Only state operations are serialized. Network I/O is outside the lock.
        with self.lock:
            now = time.monotonic()
            if now >= self.next_sweep:
                self.sweep(now)
            room = self.rooms.get(code)
            if op != "create" and room is None:
                return 404, dict(error="房间不存在或已关闭")
            if op in ("create", "join"):
                name, pet = body.get("name"), body.get("pet")
                if (not isinstance(name, str) or not name.isprintable()
                        or not 1 <= len(name.strip()) <= 16 or type(pet) is not int
                        or pet not in (0, 1, 2) or set(body) != {"name", "pet"}):
                    return 400, dict(error="昵称限 1 至 16 个字符，请选择一种毛色")
                if op == "create":
                    if len(self.rooms) >= MAX_ROOMS:
                        return 503, dict(error="房间数量已达上限")
                    while True:
                        code = "".join(secrets.choice(ALPHABET) for _ in range(6))
                        if code not in self.rooms:
                            break
                    room = self.rooms[code] = Room(code, now)
                if len(room.members) >= LIMIT:
                    return 409, dict(error="房间已满")
                room.advance(now)
                return 200, room.join(name.strip(), pet, now)

            member = room.members.get(key)
            if member is None or now - member.seen >= TTL:
                return 401, dict(error="座位已失效，请重新加入")
            room.advance(now)
            if op == "leave":
                del room.members[key]
                if not room.members:
                    del self.rooms[code]
                return 200, dict(ok=True)
            if op == "action":
                if set(body) != {"action"} or body["action"] not in ("jump", "look"):
                    return 400, dict(error="请选择跳跃或张望")
                if now < member.next_cue:
                    return 429, dict(error="等动作完成再试")
                member.walker.cue(body["action"], room.flock.tick)
                member.next_cue = now + 2
            member.seen = now
            return 200, room.state()


class Server(ThreadingHTTPServer):
    def __init__(self, address):
        self.lobby = Lobby()
        super().__init__(address, Handler)

    def service_actions(self):
        with self.lobby.lock:
            now = time.monotonic()
            if now >= self.lobby.next_sweep:
                self.lobby.sweep(now)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    timeout = 12

    def handle(self):
        # Closing a tab during a poll is a normal disconnect.
        try:
            super().handle()
        except ConnectionError:
            pass

    def log_message(self, *_):
        pass  # No request, room-code or IP logs.

    def reply(self, status, data, content_type="application/json; charset=utf-8"):
        if not isinstance(data, bytes):
            data = json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()
        if status >= 400:
            self.close_connection = True
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy",
                         "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; "
                         "style-src 'self' 'unsafe-inline'; img-src 'self' data:; "
                         "frame-ancestors 'none'; object-src 'none'; base-uri 'none'")
        if self.close_connection:
            self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        path = self.path.partition("?")[0]
        if path == "/healthz":
            return self.reply(200, dict(ok=True))
        if path in STATIC:
            file, content_type = STATIC[path]
            if not file.is_file():
                return self.reply(404, dict(error="缺少网页资源"))
            return self.reply(200, file.read_bytes(), content_type)
        self.route(path, {})

    def do_POST(self):
        try:
            origin = self.headers.get("Origin")
            if (self.headers.get("Sec-Fetch-Site") == "cross-site"
                    or (origin and urlsplit(origin).netloc != self.headers.get("Host"))):
                return self.reply(403, dict(error="请从房间页面操作"))
            size = int(self.headers.get("Content-Length", "0"))
            if (not 0 <= size <= 1024 or "Transfer-Encoding" in self.headers
                    or self.headers.get_content_type() != "application/json"):
                return self.reply(400, dict(error="请求必须为不超过 1 KiB 的 JSON"))
            body = json.loads(self.rfile.read(size).decode("utf-8")) if size else {}
            if not isinstance(body, dict):
                raise ValueError
        except (ValueError, RecursionError):
            return self.reply(400, dict(error="无效的请求内容"))
        self.route(self.path.partition("?")[0], body)

    def route(self, path, body):
        if path == "/api/rooms" and self.command == "POST":
            code, op = None, "create"
        else:
            match = re.fullmatch(r"/api/rooms/([a-zA-Z0-9]{6})(?:/(join|leave|action))?", path)
            if not match or (self.command == "GET") != (match[2] is None):
                return self.reply(404, dict(error="未找到请求的资源"))
            code, op = match[1].upper(), match[2] or "state"
        auth = self.headers.get("Authorization", "")
        key = auth[7:] if auth.startswith("Bearer ") else ""
        self.reply(*self.server.lobby.request(code, op, key, body))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="MouseFeat local room demo")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    args = parser.parse_args()
    with Server((args.host, args.port)) as server:
        print(f"MouseFeat rooms at http://{args.host}:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
