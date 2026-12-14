"""Pack the licensed Three.js distribution of Infinite into a fitted GLB."""
import json
import struct
import sys
from pathlib import Path

source, output = map(Path, sys.argv[1:])
glb = (source / "infinite-src-LeePerrySmith.glb").read_bytes()
length = struct.unpack_from("<I", glb, 12)[0]
original = json.loads(glb[20:20 + length])
data = glb[28 + length:]
primitive = original["meshes"][0]["primitives"][0]


def read(index, fmt):
    accessor = original["accessors"][index]
    view = original["bufferViews"][accessor["bufferView"]]
    offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
    return list(struct.iter_unpack(fmt, data[offset:offset + accessor["count"] * struct.calcsize(fmt)]))


attrs = primitive["attributes"]
positions = read(attrs["POSITION"], "<3f")
normals = read(attrs["NORMAL"], "<3f")
uvs = [(u, 1-v) for u, v in read(attrs["TEXCOORD_0"], "<2f")]
triangles = [index for index, in read(primitive["indices"], "<H")]
kept = []
for i in range(0, len(triangles), 3):
    tri = triangles[i:i + 3]
    if all(positions[v][1] >= -1.48 for v in tri):
        kept.extend(tri)
vertices = sorted(set(kept))
remap = {old: new for new, old in enumerate(vertices)}
scale = (.045, .054, .045)
offset = (.004, 1.545, .045)
fitted = [tuple(v * s + t for v, s, t in zip(positions[i], scale, offset)) for i in vertices]
fitted_normals = []
for i in vertices:
    n = [v / s for v, s in zip(normals[i], scale)]
    magnitude = sum(v * v for v in n) ** .5
    fitted_normals.append(tuple(v / magnitude for v in n))

binary = bytearray()
views = []
accessors = []


def pad(blob, filler):
    return blob + filler * (-len(blob) % 4)


def view(payload):
    views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(payload)})
    binary.extend(pad(payload, b"\0"))
    return len(views) - 1


def accessor(values, components, fmt, kind, *, bounds=False):
    entry = {"bufferView": view(b"".join(struct.pack(fmt, *v) for v in values)),
             "componentType": components, "count": len(values), "type": kind}
    if bounds:
        entry.update(min=list(map(min, zip(*values))), max=list(map(max, zip(*values))))
    accessors.append(entry)
    return len(accessors) - 1


attributes = {
    "POSITION": accessor(fitted, 5126, "<3f", "VEC3", bounds=True),
    "NORMAL": accessor(fitted_normals, 5126, "<3f", "VEC3"),
    "TEXCOORD_0": accessor([uvs[i] for i in vertices], 5126, "<2f", "VEC2"),
}
indices = accessor([(remap[i],) for i in kept], 5123, "<H", "SCALAR")
images = [
    {"bufferView": view((source / f"infinite-src-{file}").read_bytes()), "mimeType": "image/jpeg"}
    for file in ("Map-COL.jpg", "Infinite-Level_02_Tangent_SmoothUV.jpg")
]
doc = {
    "asset": {
        "version": "2.0",
        "copyright": "Infinite, 3D Head Scan by Lee Perry-Smith (Triplegangers). Modified for SOCIETY. Creative Commons Attribution 3.0 Unported: https://creativecommons.org/licenses/by/3.0/",
        "extras": {
            "author": "Lee Perry-Smith (Triplegangers)",
            "source": "https://github.com/mrdoob/three.js/tree/dev/examples/models/gltf/LeePerrySmith",
            "license": "Creative Commons Attribution 3.0 Unported (CC BY 3.0)",
            "licenseUrl": "https://creativecommons.org/licenses/by/3.0/",
            "changes": "Trimmed the bust, fitted it to the Adeel rig, and embedded color and normal maps.",
        },
    },
    "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
    "meshes": [{"name": "Sairun_Head", "primitives": [{"attributes": attributes, "indices": indices, "material": 0}]}],
    "materials": [{"name": "Scanned skin", "normalTexture": {"index": 1, "scale": .75},
                   "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0, "roughnessFactor": .72}}],
    "textures": [{"source": 0}, {"source": 1}], "images": images,
    "buffers": [{"byteLength": len(binary)}], "bufferViews": views, "accessors": accessors,
}
header = pad(json.dumps(doc, separators=(",", ":")).encode(), b" ")
output.write_bytes(struct.pack("<4sII", b"glTF", 2, 28 + len(header) + len(binary))
                   + struct.pack("<I4s", len(header), b"JSON") + header
                   + struct.pack("<I4s", len(binary), b"BIN\0") + binary)
print(f"{len(kept)//3:,} triangles; {output.stat().st_size:,} bytes")
