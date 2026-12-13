"""Deterministic UV texture bakes for the SOCIETY citizen (Blender Python)."""

import math
import struct
import zlib
from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
import numpy as np

SKIN_SIZE = 2048
MAP_NAMES = {
    "albedo": "Citizen_Skin_Albedo.png",
    "roughness": "Citizen_Skin_Roughness.png",
    "normal": "Citizen_Skin_Normal.png",
    "sss": "Citizen_Skin_Subsurface.png",
    "hair": "Citizen_Hair_Strands.png",
    "scalp": "Citizen_Hair_Scalp.png",
}


def image_bytes(name, pixels, colorspace="sRGB"):
    channels = pixels.shape[2]
    pixels = np.uint8(np.clip(pixels * 255 + .5, 0, 255))
    height, width, _ = pixels.shape

    def chunk(kind, payload):
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload))

    scanlines = b"".join(b"\0" + row.tobytes() for row in pixels[::-1])
    payload = (b"\x89PNG\r\n\x1a\n" +
               chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, {1: 0, 3: 2, 4: 6}[channels], 0, 0, 0)) +
               chunk(b"IDAT", zlib.compress(scanlines, 6)) + chunk(b"IEND", b""))
    with TemporaryDirectory() as directory:
        path = Path(directory) / name
        path.write_bytes(payload)
        image = bpy.data.images.load(str(path))
        image.colorspace_settings.name = colorspace
        image.pack()
        image.filepath = f"//textures/{name}"
        return image


def uv_samples(body, size):
    mesh = body.data
    mesh.calc_loop_triangles()
    values = np.zeros((len(mesh.vertices), 9), dtype=np.float32)
    for i, v in enumerate(mesh.vertices):
        values[i, :3] = v.co
        values[i, 3:6] = mesh.color_attributes["Complexion"].data[i].color[:3]
        values[i, 6:9] = mesh.color_attributes["SkinResponse"].data[i].color[:3]
    uv = np.array([loop.uv for loop in mesh.uv_layers.active.data], dtype=np.float32) * size - .5
    atlas = np.zeros((size, size, values.shape[1]), dtype=np.float32)
    covered = np.zeros((size, size), dtype=bool)
    for tri in mesh.loop_triangles:
        a, b, c = uv[list(tri.loops)]
        lo = np.maximum(np.floor(np.minimum(np.minimum(a, b), c)).astype(int), 0)
        hi = np.minimum(np.ceil(np.maximum(np.maximum(a, b), c)).astype(int), size - 1)
        if np.any(hi < lo):
            continue
        span1, span2 = b - a, c - a
        det = span1[0] * span2[1] - span2[0] * span1[1]
        if abs(det) < 1e-6:
            continue
        iy, ix = np.ogrid[lo[1]:hi[1]+1, lo[0]:hi[0]+1]
        qx, qy = ix - a[0], iy - a[1]
        t = (qx * span2[1] - qy * span2[0]) / det
        u = (qy * span1[0] - qx * span1[1]) / det
        inside = (t >= -.0002) & (u >= -.0002) & (t + u <= 1.0002)
        if not np.any(inside):
            continue
        iy, ix = np.nonzero(inside)
        start, end, last = values[list(tri.vertices)]
        atlas[iy + lo[1], ix + lo[0]] = start + t[inside, None] * (end - start) + u[inside, None] * (last - start)
        covered[iy + lo[1], ix + lo[0]] = True
    return atlas, covered


def padding(covered, radius=12):
    indices = np.arange(covered.size, dtype=np.int32).reshape(covered.shape)
    indices = np.where(covered, indices, -1)
    for _ in range(radius):
        for axis in (0, 1):
            for delta in (-1, 1):
                direction = np.roll(indices, delta, axis)
                if axis == 0:
                    direction[0 if delta == 1 else -1] = -1
                else:
                    direction[:, 0 if delta == 1 else -1] = -1
                np.copyto(indices, direction, where=indices < 0)
    return indices


def field(points, frequency, seed):
    pos = points * np.float32(frequency)
    cell = np.floor(pos).astype(np.int32)
    f = pos - cell
    f = (f * f * (3 - 2 * f)).astype(np.float32)
    value = np.zeros(len(points), dtype=np.float32)
    for i in range(8):
        a, b, c = (i & 1), (i >> 1 & 1), (i >> 2 & 1)
        h = ((cell[:, 0] + a) * 73856093 ^ (cell[:, 1] + b) * 19349663 ^
             (cell[:, 2] + c) * 83492791 ^ seed)
        h = (h ^ (h >> 13)) * 1274126177
        h = ((h ^ (h >> 16)) & 65535) * np.float32(1 / 65535)
        w = (f[:, 0] if a else 1 - f[:, 0]) * (f[:, 1] if b else 1 - f[:, 1]) * (f[:, 2] if c else 1 - f[:, 2])
        value += w * h
    return value


def bake_skin(body, stubble=False):
    atlas, covered = uv_samples(body, SKIN_SIZE)
    p, rgb, dry, freckles, beard = np.split(atlas[covered], (3, 6, 7, 8), axis=1)
    pigment = field(p, 122, 971)[:, None]
    grain = field(p, 1290, 2351)
    pore = field(p, 2410, 7013)
    spots = np.maximum(0, (field(p, 820, 11213)[:, None] - .76) / .24)
    albedo = rgb * (.88 + .24 * pigment - .35 * spots * freckles)
    follicle = np.maximum(0, (field(p, 1480, 9391)[:, None] - .62) / .38) * beard
    albedo = albedo * (1 - (.70 if stubble else .42) * follicle)
    albedo = np.where(albedo < .0031308, albedo * 12.92, 1.055 * np.maximum(albedo, 0) ** (1 / 2.4) - .055)
    rough = np.clip(.40 + .17 * dry + .20 * field(p, 77, 7913)[:, None], .35, .78)
    sss = np.clip(.34 + .52 * (1 - dry) + .12 * pigment, .22, .86)
    padded = padding(covered)
    valid = padded >= 0

    def expand(values, background):
        out = np.full((SKIN_SIZE, SKIN_SIZE, values.shape[1]), background, dtype=np.float32)
        out[covered] = values
        out[valid] = out.reshape(-1, values.shape[1])[padded[valid]]
        return out

    height = expand((.58 * grain + .42 * pore)[:, None], .5)[..., 0]
    dy, dx = np.gradient(height)
    slope = .61
    normal = np.stack((-slope * dx, -slope * dy, np.ones_like(dx)), axis=2)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    return {
        "albedo": image_bytes(MAP_NAMES["albedo"], expand(albedo, .45)),
        "roughness": image_bytes(MAP_NAMES["roughness"], expand(rough, .58), "Non-Color"),
        "normal": image_bytes(MAP_NAMES["normal"], normal * .5 + .5, "Non-Color"),
        "sss": image_bytes(MAP_NAMES["sss"], expand(sss, .4), "Non-Color"),
    }


def groom_maps(tone):
    rng = np.random.default_rng(5291)
    v, u = np.mgrid[0:512, 0:256].astype(np.float32)
    u = (u + .5) / 256
    v = (v + .5) / 512
    alpha = np.zeros_like(u)
    hue = np.zeros_like(u)
    for i in range(51):
        root = (i + .5 + rng.uniform(-.4, .4)) / 51
        tip = .5 + (root - .5) * rng.uniform(.31, 1)
        radius = rng.uniform(.0024, .0063)
        end = rng.uniform(.72, 1.02)
        trace = root + (tip - root) * v ** 1.5 + .012 * np.sin(rng.uniform(0, math.tau) + v * 4)
        strand = np.clip(1.46 - (abs(u - trace) / radius), 0, 1)
        strand *= np.clip((end - v) * 13, 0, 1) * np.clip(v * 25, 0, 1)
        hue = np.where(strand > alpha, rng.uniform(.62, 1.32), hue)
        alpha = np.maximum(alpha, strand)
    base = np.array((.166, .122, .094)) * np.maximum(.65, hue)[..., None]
    fibers = image_bytes(MAP_NAMES["hair"], np.dstack((base, alpha)))
    v, u = np.mgrid[0:128, 0:512].astype(np.float32)
    v, u = v / 127, u / 511
    fringe = np.clip((v - .041 - .053 * np.sin(u * math.tau * 19) - .029 * np.sin(u * math.tau * 53)) / .39, 0, 1)
    root = np.array((.15, .105, .075))
    skin = np.array((.41, .26, .19)) * tone ** .45
    rgb = skin + (root - skin) * fringe[..., None]
    scalp = image_bytes(MAP_NAMES["scalp"], np.dstack((rgb, fringe)))
    return fibers, scalp


def weave_map(twill):
    v, u = np.mgrid[0:1024, 0:1024].astype(np.float32) / 1024
    a = math.tau * (176 * u + (19 * v if twill else 0))
    b = math.tau * 192 * v
    shift = .4 * a + .32 * b if twill else .5 * (a + b)
    height = .42 * (np.sin(a) + np.sin(b)) + .34 * np.sin(a) * np.sin(b) * np.cos(shift)
    du = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * .24
    dv = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * .24
    normal = np.stack((-du, -dv, np.ones_like(du)), axis=2)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    name = "Citizen_Twill_Normal.png" if twill else "Citizen_Cotton_Normal.png"
    return image_bytes(name, .5 * normal + .5, "Non-Color")
