"""Build Maiya, an original rigged puppy for MouseFeat. Requires bpy 5.1.

Run in a new process with 'python tools/blender_dog.py' or in background
Blender using '--factory-startup --background --python tools/blender_dog.py'.
The editable .blend and the portable GLB live in examples/dog.
"""

import json
import struct
from math import acos, atan2, cos, hypot, pi, radians, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
from mathutils import Euler, Vector

OUT = Path(__file__).resolve().parents[1] / "examples" / "dog"
FPS = 30
# Loop endpoints share a pose. Durations agree with the four free-play slots.
FRAMES = dict(
    Idle=90,
    Walk=26,
    Run=18,
    Click=18,
    Drag=24,
    Roll=30,
    Dizzy=44,
    Sleep=90,
    Chase=20,
    Boost=15,
    Portal=18,
    Look=72,
    Stretch=60,
    Groom=72,
    Play=48,
)
COLORS = dict(
    cream="FFF0CE",
    ink="241D29",
    sparkle="FFF9EF",
    rose="F29386",
    coral="EA5C6B",
    lagoon="147577",
    sun="FBB835",
    brown="713A32",
)
ROOT = (0, 0, 0.74)
NECK = (0.50, 0, 0.97)
SIDES = (("L", 1), ("R", -1))


def linear(hex_rgb):
    def decode(c):
        c = int(c, 16) / 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    return tuple(decode(hex_rgb[i : i + 2]) for i in (0, 2, 4)) + (1,)


def joints():
    # Each key identifies one bone, with its parent, pivot and rest direction.
    specs = {
        "Trunk": (None, ROOT, NECK),
        "Pelvis": ("Trunk", (-0.04, 0, 0.74), (-0.5, 0, 0.74)),
        "Head": ("Trunk", NECK, (0.92, 0, 1.44)),
        "Tongue": ("Head", (1.14, 0, 1.05), (1.20, 0, 0.91)),
        "Tail": ("Pelvis", (-0.70, 0, 0.86), (-1.02, 0, 1.29)),
        "Curl": ("Tail", (-1.02, 0, 1.29), (-0.62, 0, 1.31)),
    }
    for suffix, side in SIDES:
        specs["Ear" + suffix] = ("Head", (0.62, 0.31 * side, 1.54), (0.56, 0.46 * side, 2.035))
        specs["Eye" + suffix] = ("Head", (1.085, 0.275 * side, 1.325), (1.20, 0.36 * side, 1.325))
        for name, x, bend in [("Fore", 0.435, -0.126), ("Hind", -0.477, 0.147)]:
            leg = name + suffix
            hip = (x, 0.255 * side, ROOT[2])
            knee = (x + bend, hip[1], 0.458)
            ankle = (x, hip[1], 0.176)
            specs[leg] = ("Trunk" if name == "Fore" else "Pelvis", hip, knee)
            specs[leg + "Shin"] = (leg, knee, ankle)
            specs[leg + "Paw"] = (leg + "Shin", ankle, (x + 0.14, hip[1], 0.10))
    return specs


BONES = joints()
# Lift the whole face together so the collar can clear the lower jaw.
LIFT = Vector((0.076, 0, 0.090))
for key, (parent, base, tip) in BONES.items():
    if parent == "Head":
        BONES[key] = (parent, tuple(Vector(base) + LIFT), tuple(Vector(tip) + LIFT))


class Surface:
    """Small indexed mesh. A ring weights all its vertices consistently."""

    def __init__(self):
        self.verts = []
        self.tris = []
        self.colors = []
        self.weights = []
        self.tint = {}

    def ring(self, points, bones):
        first = len(self.verts)
        self.verts.extend(points)
        self.weights.extend([({bones: 1} if isinstance(bones, str) else bones)] * len(points))
        return list(range(first, len(self.verts)))

    def face(self, color, a, b, c):
        self.tris.append((a, b, c))
        self.colors.append(color)

    def join(self, a, b, color):
        # Each ring is CCW as seen from the positive extrusion axis.
        n = max(len(a), len(b))
        for i in range(n):
            c = color(i) if callable(color) else color
            k = (i + 1) % n
            if len(a) > 1:
                self.face(c, a[i], a[k], b[k % len(b)])
            if len(b) > 1:
                self.face(c, a[i % len(a)], b[k], b[i])

    def loft(self, rings, color):
        for j, (a, b) in enumerate(zip(rings, rings[1:])):
            self.join(a, b, color(j) if callable(color) else color)

    def z_ring(self, p, rx, ry, n, bone):
        return self.ring(
            [
                (p[0] + rx * cos(tau * i / n), p[1] + ry * sin(tau * i / n), p[2])
                for i in range(n if rx else 1)
            ],
            bone,
        )

    def egg(self, center, radii, bone, color, n=10, m=6, yaw=0, tilt=0):
        r = Euler((0, tilt, yaw)).to_matrix()
        pos = Vector(center)
        rings = []
        for j in range(m + 1):
            a = pi * (j / m - 0.5)
            points = []
            for i in range(n if 0 < j < m else 1):
                t = tau * i / n
                local = Vector(
                    (cos(t) * radii[0] * cos(a), sin(t) * radii[1] * cos(a), sin(a) * radii[2])
                )
                points.append(tuple(pos + r @ local))
            rings.append(self.ring(points, bone))
        self.loft(rings, color)

    def tube(self, coords, n, bone, colors):
        # Parallel transport avoids twisting along curved strokes.
        rings = []
        u = Vector((0, 1, 0))
        for j, (x, y, z, radius) in enumerate(coords):
            t = Vector(coords[min(j + 1, len(coords) - 1)][:3]) - Vector(
                coords[max(0, j - 1)][:3]
            )
            t.normalize()
            if abs(u.dot(t)) > 0.93:
                u = Vector((1, 0, 0))
            v = t.cross(u).normalized()
            u = v.cross(t)
            points = [
                tuple(Vector((x, y, z)) + radius * (u * cos(tau * i / n) + v * sin(tau * i / n)))
                for i in range(n if radius else 1)
            ]
            rings.append(self.ring(points, bone(j) if callable(bone) else bone))
        self.loft(rings, colors)

    def build(self, arm):
        geo = bpy.data.meshes.new("Maiya")
        geo.from_pydata(self.verts, [], self.tris)
        if geo.validate():
            raise ValueError("Unexpected corrections to the generated geometry")
        geo.update()
        model = bpy.data.objects.new("Maiya", geo)
        bpy.context.collection.objects.link(model)
        coat_attr = geo.color_attributes.new(name="Coat", type="BYTE_COLOR", domain="CORNER")
        # Bake the painted coat and the small accessory colors into one
        # primitive. A white base factor avoids tinting the colors twice.
        mat = bpy.data.materials.new("Maiya.Coat")
        mat.roughness = 0.68
        mat.diffuse_color = LIGHT
        bsdf = mat.node_tree.nodes["Principled BSDF"]
        attr = mat.node_tree.nodes.new("ShaderNodeVertexColor")
        attr.layer_name = "Coat"
        attr.location = (-620, 300)
        mat.node_tree.links.new(attr.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = mat.roughness
        mat.use_backface_culling = True
        geo.materials.append(mat)
        palette = {name: linear(value) for name, value in COLORS.items()}
        for face, color in zip(geo.polygons, self.colors):
            face.use_smooth = True
            for loop in face.loop_indices:
                vertex = geo.loops[loop].vertex_index
                rgba = self.tint[vertex] if color == "fur" else palette[color]
                coat_attr.data[loop].color = rgba
        groups = {name: model.vertex_groups.new(name=name) for name in BONES}
        for i, weight in enumerate(self.weights):
            assert abs(sum(weight.values()) - 1) < 1e-6
            assert 1 <= sum(w > 1e-6 for w in weight.values()) <= 3
            for name, amount in weight.items():
                if amount > 1e-6:
                    groups[name].add([i], amount, "REPLACE")
        model.parent = arm
        model.modifiers.new(name="Skin", type="ARMATURE").object = arm
        return model


def mix(amber, ivory, k):
    return tuple(a + (b - a) * k for a, b in zip(amber, ivory))


# Coat colors live in linear RGB and are painted once, never per rendered frame.
AMBER, LIGHT, IVORY = linear("DE7029"), linear("F89B48"), linear("FFF1D7")


def coat(x, y, z):
    # The warm tan saddle fades to ivory on the breast, tummy and toes.
    base = mix(AMBER, LIGHT, smooth((z - 0.35) / 0.72))
    chest = smooth((x - 0.46) / 0.25) * smooth((0.39 - abs(y)) / 0.2)
    tummy = smooth((0.56 - z) / 0.2) * smooth((0.2 - abs(y)) / 0.17)
    ankle = smooth((0.355 - z) / 0.166)
    return mix(base, IVORY, max(ankle, chest, tummy))


def body(s):
    # A closed surface from the curled tail to the chest. Leave four 3 x 3
    # openings. Each leg will share its twelve boundary vertices with the
    # torso, including the crease under the shoulder.
    sections = [
        (-0.875, 0.82, 0.162, 0.160),
        (-0.818, 0.762, 0.292, 0.268),
        (-0.742, 0.731, 0.356, 0.345),
        (-0.571, 0.735, 0.418, 0.40),
        (-0.390, 0.743, 0.420, 0.39),
        (-0.209, 0.751, 0.38, 0.36),
        (-0.066, 0.762, 0.359, 0.352),
        (0.058, 0.765, 0.371, 0.386),
        (0.178, 0.779, 0.395, 0.437),
        (0.352, 0.781, 0.439, 0.465),
        (0.514, 0.785, 0.437, 0.462),
        (0.680, 0.787, 0.350, 0.403),
        (0.809, 0.780, 0.245, 0.298),
        (0.892, 0.772, 0.110, 0.150),
        (0.914, 0.762, 0, 0),
    ]
    rings = []
    # Denser edge loops low on the barrel let the legs fold up to the chest.
    angles = (0, 23, 45, 67, 90, 113, 135, 157, 180, 210, 235, 256, 270, 284, 305, 330)
    for j, (x, z, width, height) in enumerate(sections):
        pelvic = smooth((0.286 - x) / 0.816)
        bones = {"Trunk": 1 - pelvic, "Pelvis": pelvic}
        arc = []
        for i in range(16 if width else 1):
            cut = j in (3, 4, 9, 10) and i in (9, 10, 14, 15)
            if cut:
                arc.append(None)
                continue
            a = radians(angles[i]) if j != 0 else tau * i / 16
            p = (x, width * cos(a), z + height * sin(a))
            arc.extend(s.ring([p], bones.copy()))
        rings.append(arc)
    for a, b in zip(rings, rings[1:]):
        if len(b) == 1:
            s.join(a, b, "fur")
            continue
        for i in range(16):
            k = (i + 1) % 16
            if None in (a[i], a[k], b[i], b[k]):
                continue
            s.face("fur", a[i], a[k], b[k])
            s.face("fur", a[i], b[k], b[i])

    for suffix, side in SIDES:
        for name, start in (("Fore", 8), ("Hind", 2)):
            # Walk the perimeter CCW about world +Z, offset by half a quadrant.
            rim = []
            for i in range(12):
                dx, dy = ((3, i), (6 - i, 3), (0, 9 - i), (i - 9, 0))[i // 3]
                index = rings[start + dx][(13 + dy) % 16 if side > 0 else 8 + dy]
                rim.append(index)
            paw_leg(s, name + suffix, side, rim)

    tail_plume(s, rings[0])
    smooth_body(s, rings[-1][0])


def tail_plume(s, root_ring):
    # The plume is also joined to the back. Follow its arc with a transported
    # ring so it untwists gradually during the wag instead of pivoting as a rod.
    tail = [
        (-0.875, 0.82, 0.16),
        (-0.966, 0.925, 0.148),
        (-1.052, 1.032, 0.149),
        (-1.101, 1.154, 0.157),
        (-1.104, 1.263, 0.163),
        (-1.065, 1.368, 0.166),
        (-0.994, 1.443, 0.164),
        (-0.901, 1.481, 0.160),
        (-0.799, 1.485, 0.146),
        (-0.705, 1.449, 0.128),
        (-0.634, 1.391, 0.103),
        (-0.592, 1.316, 0.072),
        (-0.609, 1.251, 0.053),
        (-0.654, 1.227, 0),
    ]
    # The loop starts on +Y and now advances towards -Z.
    plume = [[root_ring[(-i) % 16] for i in range(16)]]
    for idx in plume[0]:
        s.weights[idx] = {"Pelvis": 0.65, "Tail": 0.35}
    for j, (x, z, r) in enumerate(tail[1:], 1):
        tip = tail[min(j + 1, len(tail) - 1)]
        dx, dz = tip[0] - tail[j - 1][0], tip[1] - tail[j - 1][1]
        k = r / hypot(dx, dz)
        points = []
        for i in range(16 if r else 1):
            a = tau * i / 16
            points.append((x - k * dz * sin(a), r * cos(a), z + k * dx * sin(a)))
        curl = smooth((j - 2) / 6)
        pelvis = 0.18 if j == 1 else 0
        bones = {"Tail": 1 - curl - pelvis, "Curl": curl, "Pelvis": pelvis}
        ring = s.ring(points, bones)
        for idx in ring:
            s.tint[idx] = mix(LIGHT, IVORY, smooth((j - 7.2) / 2.8))
        plume.append(ring)
    s.loft(plume, "fur")


def smooth_body(s, chest):
    # Relax the shoulder/hip joints while preserving the spine, pads and curl.
    neighbors = [set() for _ in s.verts]
    for a, b, c in s.tris:
        for i, j in ((a, b), (b, c), (c, a)):
            neighbors[i].add(j)
            neighbors[j].add(i)
    # Check the wrists, ankles and plume all lead back to the same shell.
    shell = {chest}
    stack = list(shell)
    while stack:
        for idx in neighbors[stack.pop()] - shell:
            shell.add(idx)
            stack.append(idx)
    assert shell == {idx for tri, c in zip(s.tris, s.colors) if c == "fur" for idx in tri}
    for _ in range(3):
        old = [Vector(p) for p in s.verts]
        for i, v in enumerate(old):
            x, _, z = v
            if x < -0.858 or x > 0.78 or z < 0.23 or z > 1:
                continue
            mean = sum((old[j] for j in sorted(neighbors[i])), Vector()) / len(neighbors[i])
            s.verts[i] = tuple(v.lerp(mean, 0.275))
    for i in shell:
        s.tint.setdefault(i, coat(*s.verts[i]))


def paw_leg(s, leg, side, socket):
    x, y, _ = BONES[leg][1]
    dx = BONES[leg][2][0] - x
    shin, paw = leg + "Shin", leg + "Paw"
    anchor = "Pelvis" if leg.startswith("Hind") else "Trunk"
    # Each paw is rolled into the same surface as its wrist. The outer surface
    # continues up the thigh while the inner one turns under the rib cage.
    # Rows: height, X offset, radii X/Y, paw weight, upper weight, outer rise.
    profile = [
        (0.006, 0.052, 0, 0, 1.0, 0, 0),
        (0.012, 0.052, 0.125, 0.094, 1.0, 0, 0),
        (0.054, 0.055, 0.182, 0.143, 0.98, 0, 0),
        (0.123, 0.047, 0.194, 0.151, 0.84, 0, 0),
        (0.175, 0.025, 0.155, 0.132, 0.44, 0, 0),
        (0.218, 0.006, 0.127, 0.117, 0.13, 0, 0),
        (0.277, dx * 0.35, 0.128, 0.118, 0, 0.03, 0),
        (0.338, dx * 0.54, 0.151, 0.130, 0, 0.20, 0.018),
        (0.409, dx * 0.65, 0.178, 0.150, 0, 0.49, 0.061),
        (0.500, dx * 0.51, 0.212, 0.175, 0, 0.78, 0.117),
    ]
    rings = []
    for h, offset, rx, ry, toe, upper, rise in profile:
        ring = []
        for i in range(12 if rx else 1):
            a = tau * (i / 12 - 0.125)
            outer = side * sin(a)
            z = h + outer * rise
            out = y + ry * sin(a)
            limb = smooth((h - 0.345) / 0.214) * (0.18 - 0.035 * outer)
            influence = {paw: toe, shin: 1 - toe - upper, leg: upper}
            bones = {key: value * (1 - limb) for key, value in influence.items() if value > 0.001}
            bones[anchor] = limb
            ring.extend(s.ring([(x + offset + rx * cos(a), out, z)], bones))
        rings.append(ring)
    for i, idx in enumerate(socket):
        a = tau * (i / 12 - 0.125)
        amount = 0.12 + 0.23 * (1 - abs(cos(a)))
        s.weights[idx] = {key: w * (1 - amount) for key, w in s.weights[idx].items()}
        s.weights[idx][leg] = amount
    s.loft(rings + [socket], "fur")
    s.egg((x + 0.020, y, 0.012), (0.067, 0.066, 0.017), paw, "brown", 7, 4)
    for dy in (-0.049, 0.049):
        s.egg((x + 0.121, y + dy, 0.013), (0.033, 0.032, 0.016), paw, "rose", 6, 3)


def collar(s):
    # The ruff under the collar bends with the head. Angle the low rings to
    # follow the neckline so that the tag stays on the chest as the dog nods.
    rings = []
    for x, z, rx, ry, slope, head in (
        (0.432, 0.732, 0, 0, 0, 0),
        (0.432, 0.812, 0.4, 0.4, 0.138, 0),
        (0.459, 0.961, 0.452, 0.433, 0.166, 0),
        (0.49, 1.035, 0.426, 0.420, 0.145, 0.09),
        (0.539, 1.127, 0.410, 0.409, 0.108, 0.29),
        (0.594, 1.246, 0.375, 0.382, 0.064, 0.62),
        (0.625, 1.357, 0.304, 0.298, 0.046, 0.92),
        (0.67, 1.432, 0, 0, 0, 1),
    ):
        points = []
        for i in range(20 if rx else 1):
            a = tau * i / 20
            points.append((x + rx * cos(a), ry * sin(a), z - slope * cos(a)))
        ring = s.ring(points, {"Head": head, "Trunk": 1 - head})
        for idx in ring:
            px = s.verts[idx][0]
            s.tint[idx] = mix(LIGHT, IVORY, smooth((px - 0.39) / 0.32))
        rings.append(ring)
    s.loft(rings, "fur")

    # Tilt the band along the shoulders, with a small round tag at the front.
    rings = []
    for radius, z in (
        (0.92, -0.064),
        (1.014, -0.065),
        (1.036, -0.046),
        (1.036, 0.047),
        (1.014, 0.064),
        (0.92, 0.064),
    ):
        pts = []
        for i in range(22):
            a = tau * i / 22
            pts.append(
                (
                    0.444 + 0.486 * cos(a) * radius + 0.28 * z,
                    0.451 * sin(a) * radius,
                    0.949 - 0.181 * cos(a) * radius + z,
                )
            )
        rings.append(s.ring(pts, "Trunk"))
    s.loft(rings, "lagoon")
    s.join(rings[-1], rings[0], "lagoon")
    s.egg((0.936, -0.048, 0.66), (0.043, 0.103, 0.109), "Trunk", "sun", 10, 5, tilt=0.17)
    s.egg((0.975, -0.048, 0.669), (0.013, 0.047, 0.049), "Trunk", "cream", 8, 4)
    for y in (-0.469, 0.469):
        s.egg((0.447, y, 0.943), (0.07, 0.018, 0.054), "Trunk", "sun", 8, 4, tilt=0.33)


def head(s):
    # Flared cheeks, a rounded crown, white muzzle and white eyebrow spots.
    sections = [
        (0.45, 0.841, 0, 0),
        (0.67, 0.86, 0.286, 0.276),
        (0.71, 0.918, 0.419, 0.412),
        (0.71, 1.044, 0.50, 0.522),
        (0.698, 1.162, 0.524, 0.558),
        (0.691, 1.294, 0.515, 0.54),
        (0.667, 1.436, 0.473, 0.488),
        (0.627, 1.556, 0.386, 0.402),
        (0.603, 1.644, 0.246, 0.267),
        (0.59, 1.68, 0, 0),
    ]
    rings = []
    for row, (x, z, rx, ry) in enumerate(sections):
        points = []
        for i in range(20 if rx else 1):
            a = tau * i / 20
            taper = max(0, 1 - abs(4 - row) * 0.5)
            ivory = -0.195 * max(-cos(a), 0)
            if cos(a) > 0:
                ivory = 0.065 * (1 - cos(a)) - 0.030 * sin(3 * a) ** 2
            points.append((x + rx * cos(a), ry * sin(a), z + taper * ivory))
        rings.append(s.ring(points, "Head"))
        for idx in rings[-1]:
            s.tint[idx] = mix(IVORY, LIGHT, smooth((row - 3.35) / 1.30))
    s.loft(rings, "fur")
    for suffix, side in SIDES:
        ear = "Ear" + suffix
        sections = [
            (0.545, 0.268, 1.384, 0, 0),
            (0.58, 0.33, 1.465, 0.143, 0.199),
            (0.578, 0.369, 1.59, 0.145, 0.178),
            (0.565, 0.402, 1.75, 0.124, 0.138),
            (0.546, 0.43, 1.885, 0.084, 0.085),
            (0.539, 0.449, 1.954, 0.05, 0.048),
            (0.541, 0.451, 1.981, 0, 0),
        ]
        rings = [s.z_ring((x, side * y, z), rx, ry, 12, ear) for x, y, z, rx, ry in sections]

        for i, ring in enumerate(rings):
            for idx in ring:
                s.tint[idx] = mix(LIGHT, linear("BD602F"), smooth((i - 2.5) / 3))

        def ear_coat(j):
            return (
                lambda i: "rose"
                if 1 <= j <= 3 and (i < 2 or i >= 10)
                else "fur"
            )

        s.loft(rings, ear_coat)
        s.egg(
            (1.012, 0.278 * side, 1.461),
            (0.057, 0.083, 0.039),
            "Head",
            "cream",
            8,
            4,
            0.52 * side,
            -0.24,
        )
        eye = "Eye" + suffix
        s.egg(
            (1.094, 0.275 * side, 1.316), (0.067, 0.110, 0.126), eye, "ink", 12, 8, 0.595 * side
        )
        s.egg(
            (1.138, 0.319 * side, 1.356),
            (0.022, 0.034, 0.034),
            eye,
            "sparkle",
            8,
            4,
            0.595 * side,
        )
        s.egg(
            (1.14, 0.287 * side, 1.242), (0.023, 0.052, 0.021), eye, "brown", 8, 4, 0.595 * side
        )
        s.egg(
            (1.027, 0.413 * side, 1.199), (0.026, 0.081, 0.032), "Head", "rose", 8, 4, 0.88 * side
        )
        s.egg((1.154, 0.085 * side, 1.127), (0.194, 0.179, 0.141), "Head", "cream", 10, 6)
        s.tube(
            [
                (1.331, 0, 1.133, 0),
                (1.328, 0, 1.099, 0.013),
                (1.318, 0.045 * side, 1.061, 0.014),
                (1.298, 0.088 * side, 1.045, 0.013),
                (1.31, 0.168 * side, 1.069, 0.012),
                (1.284, 0.216 * side, 1.11, 0),
            ],
            6,
            "Head",
            "ink",
        )
    s.egg((1.281, 0, 1.225), (0.101, 0.139, 0.084), "Head", "ink", 12, 6)
    s.egg((1.347, -0.038, 1.277), (0.016, 0.034, 0.014), "Head", "sparkle", 8, 4)
    s.egg((1.202, 0, 1.004), (0.066, 0.112, 0.089), "Tongue", "brown", 10, 5)
    s.egg((1.24, 0, 0.978), (0.067, 0.083, 0.119), "Tongue", "coral", 10, 6, tilt=-0.37)


def armature():
    data = bpy.data.armatures.new("Maiya")
    arm = bpy.data.objects.new("Maiya.Rig", data)
    bpy.context.collection.objects.link(arm)
    bpy.context.view_layer.objects.active = arm
    arm.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    for name, (parent, head, tip) in BONES.items():
        bone = data.edit_bones.new(name)
        bone.head = head
        bone.tail = tip
        if parent:
            bone.parent = data.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    data.display_type = "STICK"
    arm.animation_data_create()
    return arm


def smooth(x):
    x = max(0, min(1, x))
    return x * x * (3 - 2 * x)


def pulse(t, begin, end):
    x = max(0, min(1, (t - begin) / (end - begin)))
    return sin(pi * x) ** 2


def pose(arm, action, t, frame):
    def rotate(name, x=0, y=0, z=0):
        bone = arm.pose.bones[name]
        basis = bone.bone.matrix_local.to_quaternion()
        q = Euler((radians(x), radians(y), radians(z))).to_quaternion()
        q = basis.inverted() @ q @ basis
        if q.dot(bone.rotation_quaternion) < 0:
            q.negate()
        bone.rotation_quaternion = q
        bone.keyframe_insert("rotation_quaternion", frame=frame, group=name)

    a = t * tau
    w = pulse(t, 0, 1)
    is_run = action in ("Run", "Chase", "Boost")
    yaw = -31 + 3 * sin(a)
    nod = 1.9 * sin(a)
    tilt = 1.6 * cos(a)
    ear = 5 * pulse(t, 0.2, 0.38)
    blink = pulse(t, 0.71, 0.77)
    tail = 19 * sin(3 * a)
    up = 0.014 * sin(a)
    forward = roll = pitch = legs_fold = reach = lick = wave = 0
    if is_run:
        up = 0.003 - 0.037 * cos(2 * a - 1.28)
        pitch = 5.2 * sin(a + 0.86)
        yaw = -15
        tail = 18 * sin(a)
        ear = 19 + 8 * cos(2 * a - 0.83)
        nod = 4 - 4 * sin(a - 0.4) + 1.4 * cos(2 * a - 1.82)
    elif action == "Walk":
        up = 0.023 * sin(2 * a)
        roll = 1.25 * sin(a - 0.9)
        yaw = -16 + 4 * sin(a)
        nod = 2.5 * cos(2 * a)
        tail = 16 * sin(a)
    elif action == "Click":
        wave = pulse(t, 0.08, 0.86)
        up = 0.09 * w
        pitch = -13 * w
        nod = 14 * w
        yaw -= 18 * w
        tail = 36 * sin(2 * a)
    elif action == "Drag":
        up = 0.07 + 0.035 * sin(a)
        pitch = -13
        legs_fold = 0.55 + 0.2 * sin(a)
        nod = 21
        tail = 27 * sin(a)
    elif action == "Roll":
        roll = 360 * smooth(t)
        legs_fold = w
        up = 0.44 * w
        pitch = 6 * sin(a)
        nod = 16 * w
    elif action == "Dizzy":
        roll = 13 * sin(3 * a) * w
        tilt = 22 * sin(3 * a + 0.5) * w
        yaw -= 22 * cos(2 * a) * w
        blink = w
        up = -0.10 * w
    elif action == "Sleep":
        up = -0.328 + 0.018 * sin(a)
        nod = 36 + 1.4 * sin(a)
        yaw = -53
        blink = 1
        tail = 3 * sin(a)
        ear = 28
        tilt = -12
    elif action == "Portal":
        up = 0.33 * w
        legs_fold = 0.85 * w
        pitch = -18 * sin(a)
        nod = 12 * w
        tail = 26 * w
    elif action == "Look":
        yaw += 28 * pulse(t, 0.06, 0.43) - 42 * pulse(t, 0.42, 0.93)
        tilt = 18 * pulse(t, 0.51, 0.86)
        nod = -10 * pulse(t, 0.12, 0.84)
        ear -= 16 * pulse(t, 0.46, 0.56)
    elif action == "Stretch":
        stretch = smooth(t / 0.32) * smooth((1 - t) / 0.35)
        pitch = 21 * stretch
        up = -0.148 * stretch
        reach = 0.355 * stretch
        nod = -5 * stretch
        blink = stretch
        tail = 26 * sin(2 * a)
    elif action == "Groom":
        wave = smooth(t / 0.27) * smooth((1 - t) / 0.28)
        lick = pulse(t, 0.23, 0.48) + pulse(t, 0.49, 0.74)
        up = -0.110 * wave
        nod = 15 * wave + 11 * lick
        yaw -= 15 * wave
        blink = wave
    elif action == "Play":
        spring = pulse(t, 0.26, 0.74)
        crouch = pulse(t, 0.04, 0.34) + pulse(t, 0.67, 0.95)
        up = 0.50 * spring - 0.146 * crouch
        pitch = -15 * sin(a) * w + 6 * crouch
        nod = 9 * crouch
        legs_fold = 0.6 * spring
        reach = 0.27 * spring
        tail = 25 * sin(3 * a)
    # Breathing is subtle but continuous, including while sleeping. Keeping
    # each keyed channel moving lets the exporter use only LINEAR tracks.
    pitch += 0.6 * sin(a)
    # A leading chest and a trailing pelvis make the back flex at push-off.
    pelvic = 1.1 * sin(a - 0.2)
    if is_run:
        pelvic = 7.7 * sin(a - 1.22)
    elif action == "Walk":
        pelvic = 2.5 * sin(2 * a - 0.6)
    elif action == "Stretch":
        pelvic -= 7 * stretch
    rotate("Pelvis", 0, pelvic)
    rotate("Trunk", roll, pitch)
    root = arm.pose.bones["Trunk"]
    root.location = root.bone.matrix_local.to_quaternion().inverted() @ Vector((forward, 0, up))
    root.keyframe_insert("location", frame=frame, group="Trunk")
    rotate("Head", tilt, nod, yaw)
    rotate("Tongue", 0, 6 * sin(3 * a) - 20 * lick)
    # The tip lags behind the tail base and settles almost still in sleep.
    sway = 0.15 if action == "Sleep" else 1
    rotate("Tail", 0.54 * tail, -8 * sway * sin(a), tail)
    rotate("Curl", 0, sway * 7 * sin(a - 0.8), 0.34 * tail - 4 * sway * cos(a))
    tongue = arm.pose.bones["Tongue"]
    tongue_size = 0.10 if action == "Sleep" else 1
    tongue.scale = (tongue_size * (1 + 0.032 * sin(3 * a)),) * 3
    tongue.keyframe_insert("scale", frame=frame, group="Tongue")
    for suffix, side in SIDES:
        rotate("Ear" + suffix, side * (ear * 0.35), -ear + 3 * sin(2 * a + side))
        eye = arm.pose.bones["Eye" + suffix]
        eye.scale = (1, 1, 1 - 0.918 * blink + 0.006 * sin(a) * blink)
        eye.keyframe_insert("scale", frame=frame, group=eye.name)
        for front in (True, False):
            name = ("Fore" if front else "Hind") + suffix
            hip, knee, ankle = BONES[name][1], BONES[name][2], BONES[name + "Shin"][2]
            extension = reach if front else 0
            high = legs_fold * 0.24
            toe_roll = 0
            if is_run or action == "Walk":
                phase = (
                    t + (0.0 if side < 0 else (0.13 if is_run else 0.5)) + (0 if front else 0.5)
                ) % 1
                d = {"Walk": 0.196, "Run": 0.305, "Chase": 0.284, "Boost": 0.335}[action]
                contact = 0.38 if is_run else 0.56
                if phase < contact:
                    extension = d * (1 - 2 * phase / contact)
                else:
                    f = (phase - contact) / (1 - contact)
                    # Match the ground speed at both ends of a swinging step.
                    drift = (1 - contact) / contact * f * (1 - f) * (1 - 2 * f)
                    extension = d * (2 * (smooth(f) - drift) - 1)
                    high = (0.226 if is_run else 0.137) * sin(pi * f) ** 2
                    toe_roll = (27 if is_run else 16) * sin(tau * f) * sin(pi * f) ** 2
            wave_side = 0
            if front and side < 0:
                extension += 0.48 * wave
                high += 0.437 * wave
                wave_side = -24 * wave
            # Two-link IK in the sagittal plane, with alternate elbow bends.
            p = 0 if front else BONES["Pelvis"][1][0]
            local_pitch = pitch if front else pitch + pelvic
            span = hip[0] - p
            hip_x = p * cos(radians(pitch)) + span * cos(radians(local_pitch))
            hip_drop = p * sin(radians(pitch)) + span * sin(radians(local_pitch))
            dx = hip[0] - hip_x + extension
            dz = ankle[2] - hip[2] + hip_drop + high
            if action not in ("Drag", "Portal", "Roll", "Play"):
                dz -= up
            length = hypot(knee[0] - hip[0], knee[2] - hip[2])
            bend = -1 if front else 1
            rest = atan2(abs(knee[0] - hip[0]), hip[2] - knee[2])
            # As the limb nears full extension, taper the last few degrees.
            # This removes the sudden knee snap of acos(clamp(distance)).
            ratio = hypot(dx, dz) / (2 * length)
            if ratio > 0.969:
                ratio = 1 - 0.031 ** 2 / (ratio - 0.938)
            bend_delta = bend * (acos(ratio) - rest)
            lean = atan2(dx, -dz)
            rotate(name, wave_side, -(lean + bend_delta) * 180 / pi - local_pitch)
            rotate(name + "Shin", wave_side * 0.5, 2 * bend_delta * 180 / pi)
            rotate(name + "Paw", 0, (lean - bend_delta) * 180 / pi + high * 70 + toe_roll)


def actions(arm):
    for name, duration in FRAMES.items():
        action = bpy.data.actions.new(name="Dog_" + name)
        action.use_fake_user = True
        arm.animation_data.action = action
        for bone in arm.pose.bones:
            bone.matrix_basis.identity()
        for frame in range(duration + 1):
            pose(arm, name, frame / duration, frame)
        for layer in action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    for curve in bag.fcurves:
                        for key in curve.keyframe_points:
                            key.interpolation = "LINEAR"
    arm.animation_data.action = bpy.data.actions["Dog_Idle"]


def main():
    if not bpy.app.background:
        raise RuntimeError("Use a separate background process to avoid replacing an open scene.")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.frame_start = 0
    scene.frame_end = max(FRAMES.values())
    scene.render.fps = FPS
    arm = armature()
    mesh = Surface()
    body(mesh)
    collar(mesh)
    head_start = len(mesh.verts)
    head(mesh)
    for i in range(head_start, len(mesh.verts)):
        mesh.verts[i] = tuple(Vector(mesh.verts[i]) + LIFT)
    model = mesh.build(arm)
    model.select_set(True)
    actions(arm)
    scene.frame_set(0)
    for screen in bpy.data.screens:
        for area in screen.areas:
            # A factory-startup file browser can retain an absolute home path.
            # Overwrite the backing buffer before setting a portable location.
            for space in area.spaces:
                if space.type == "FILE_BROWSER" and space.params:
                    space.params.directory = b"/" * max(2, len(space.params.directory))
                    space.params.directory = b"//"
            if area.type == "VIEW_3D":
                view = area.spaces.active
                view.shading.color_type = "VERTEX"
                view.overlay.show_overlays = False
                view.region_3d.view_rotation = Vector((-1.5, 4, -0.68)).to_track_quat("-Z", "Y")
                view.region_3d.view_location = (0, 0, 1)
                view.region_3d.view_distance = 4.2
                view.region_3d.view_perspective = "ORTHO"
    OUT.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=OUT) as temp:
        dst = Path(temp)
        bpy.ops.export_scene.gltf(
            filepath=str(dst / "dog.glb"),
            export_format="GLB",
            export_texcoords=False,
            export_yup=True,
            export_animations=True,
            export_animation_mode="ACTIONS",
            export_frame_range=False,
            export_anim_single_armature=True,
            export_force_sampling=True,
            export_optimize_animation_size=True,
            export_reset_pose_bones=True,
            export_optimize_animation_keep_anim_armature=False,
            export_rest_position_armature=True,
            export_morph=False,
            export_vertex_color="MATERIAL",
            export_all_vertex_colors=False,
            export_skins=True,
            export_cameras=False,
        )
        raw = (dst / "dog.glb").read_bytes()
        j = json.loads(raw[20 : 20 + struct.unpack_from("<I", raw, 12)[0]])
        assert len(j["skins"]) == 1
        assert len(j["skins"][0]["joints"]) == len(BONES)
        assert len(j["meshes"]) == 1
        assert len(j["meshes"][0]["primitives"]) == len(j["materials"]) == 1
        assert "COLOR_0" in j["meshes"][0]["primitives"][0]["attributes"]
        pbr = j["materials"][0]["pbrMetallicRoughness"]
        assert pbr.get("baseColorFactor", [1, 1, 1, 1]) == [1, 1, 1, 1]
        assert not any(key in j for key in ("images", "extensionsRequired", "textures"))
        for animation in j["animations"]:
            expected = FRAMES[animation["name"].removeprefix("Dog_")] / FPS
            for sampler in animation["samplers"]:
                timeline = j["accessors"][sampler["input"]]
                assert sampler["interpolation"] == "LINEAR", animation["name"]
                assert abs(timeline["max"][0] - expected) < 1e-5, animation["name"]
        assert {a["name"] for a in j["animations"]} == {"Dog_" + s for s in FRAMES}
        tris = sum(
            j["accessors"][p["indices"]]["count"] // 3 for p in j["meshes"][0]["primitives"]
        )
        assert tris < 5000 and len(raw) < 1024 * 1024
        print(
            len(raw),
            "bytes GLB",
            len(j["animations"]),
            "actions",
            len(j["skins"][0]["joints"]),
            "joints",
            tris,
            "triangles",
        )
        bpy.ops.wm.save_as_mainfile(
            filepath=str(dst / "dog.blend"), check_existing=False, compress=True
        )
        (OUT / "dog.glb").write_bytes(raw)
        (OUT / "dog.blend").write_bytes((dst / "dog.blend").read_bytes())


if __name__ == "__main__":
    main()
