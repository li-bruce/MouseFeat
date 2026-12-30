"""Fixed-step wandering in a shared 16:10 field. No display coordinates."""
import math
import random
from dataclasses import dataclass

HZ = 4
HEIGHT = 10 / 16
WALK, RUN = 0.085, 0.165
GAP = 0.14


def limit(x, y, speed):
    scale = speed / max(speed, math.hypot(x, y))
    return x * scale, y * scale


@dataclass
class Walker:
    x: float
    y: float
    vx: float = 0
    vy: float = 0
    action: str = "idle"
    since: int = 0
    intent: str = "walk"
    until: int = 0
    offset_x: float = 0
    offset_y: float = 0

    def cue(self, action, tick):
        self.intent = self.action = action
        self.since = tick
        self.until = tick + (HZ if action == "jump" else 2 * HZ)

    def pose(self):
        # Express y and vy in fractions of the field height on the wire.
        return dict(x=round(self.x, 5), y=round(self.y / HEIGHT, 5),
                    vx=round(self.vx, 5), vy=round(self.vy / HEIGHT, 5),
                    action=self.action, actionTick=self.since)


class Flock:
    def __init__(self, seed):
        self.rng = random.Random(seed)
        self.tick = 0
        self.target = (0.5, HEIGHT / 2)
        self.next_turn = 0

    def point(self):
        return self.rng.uniform(.12, .88), self.rng.uniform(.16, .84) * HEIGHT

    def spawn(self, others):
        # Farthest of a few candidates. Existing pets never jump on a join.
        def clearance(pos):
            return min((math.dist(pos, (p.x, p.y)) for p in others), default=1)

        best = max((self.point() for _ in range(24)), key=clearance)
        # Walk into the group before choosing the first idle activity.
        return Walker(*best, since=self.tick, until=self.tick + 2 * HZ)

    def choose(self, p):
        p.offset_x = self.rng.uniform(-.14, .14)
        p.offset_y = self.rng.uniform(-.09, .09)
        roll = self.rng.random()
        if roll < .19:
            p.cue("look" if roll < .09 else "jump", self.tick)
        else:
            p.intent = "idle" if roll < .33 else "run" if roll < .53 else "walk"
            p.until = self.tick + self.rng.randint(6, 12 if p.intent != "walk" else 22)

    def step(self, pets):
        self.tick += 1
        if self.tick >= self.next_turn:
            self.target = self.point()
            self.next_turn = self.tick + self.rng.randint(4 * HZ, 7 * HZ)

        # Compute all desired velocities from the same snapshot. A member's
        # position in the iteration must not give it a head start.
        n = len(pets)
        cx = sum(p.x for p in pets) / n
        cy = sum(p.y for p in pets) / n
        vx = sum(p.vx for p in pets) / n
        vy = sum(p.vy for p in pets) / n
        desired = []
        for p in pets:
            if self.tick >= p.until:
                self.choose(p)
            if p.intent in ("idle", "look"):
                desired.append((0., 0.))
                continue
            speed = RUN if p.intent == "run" else WALK
            # Group heading, personal offset, cohesion and alignment.
            dx = self.target[0] + p.offset_x - p.x + .22 * (cx - p.x) + .55 * vx
            dy = self.target[1] + p.offset_y - p.y + .22 * (cy - p.y) + .55 * vy
            dx, dy = limit(dx, dy, speed)
            for other in pets:
                if other is p:
                    continue
                # Predict less than one tick ahead. A longer forecast can
                # make two neighbours overcorrect in opposite directions.
                x = p.x - other.x + .1 * (p.vx - other.vx)
                y = p.y - other.y + .1 * (p.vy - other.vy)
                distance = max(math.hypot(x, y), 1e-6)
                if distance < GAP * 1.5:
                    force = 2.8 * (GAP * 1.5 - distance) / distance
                    dx += force * x
                    dy += force * y
            desired.append(limit(dx, dy, speed))

        for p, (dx, dy) in zip(pets, desired):
            # Ease into turns. Bound the step before integrating at the wall,
            # so the transmitted velocity always matches actual displacement.
            ax, ay = limit((dx - p.vx) * .4, (dy - p.vy) * .4, .32 / HZ)
            p.vx = max((.04 - p.x) * HZ, min((.96 - p.x) * HZ, p.vx + ax))
            p.vy = max((.04 - p.y) * HZ, min((HEIGHT - .04 - p.y) * HZ, p.vy + ay))
            speed = math.hypot(p.vx, p.vy)
            if speed < (.009 if p.action == "idle" else .005):
                p.vx = p.vy = 0.
            p.x += p.vx / HZ
            p.y += p.vy / HZ
            if p.intent in ("jump", "look"):
                continue
            if p.vx == p.vy == 0:
                action = "idle"
            elif speed > (.102 if p.action == "run" else .115):
                action = "run"
            else:
                action = "walk"
            if action != p.action:
                p.action, p.since = action, self.tick
