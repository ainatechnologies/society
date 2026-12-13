"""Build the editable Nahrabad citizen. Run with Blender 4.5 LTS."""

import argparse
import json
import math
import random
import sys
from collections import defaultdict
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import bpy
from mathutils import Quaternion, Vector, noise
from mathutils.bvhtree import BVHTree
from mathutils.geometry import barycentric_transform
from mathutils.kdtree import KDTree

ROOT = Path(__file__).resolve().parents[2] / "assets" / "characters"
ARCHIVE = ROOT / "source" / "makehuman-cc0.zip"
TAU = math.tau


def obj_data(data):
    points, uv = [], []
    groups = defaultdict(list)
    group = "mesh"
    for line in data.splitlines():
        fields = line.split()
        if not fields:
            continue
        tag, *args = fields
        if tag == "v":
            points.append(Vector(tuple(map(float, args))))
        elif tag == "vt":
            uv.append(tuple(map(float, args[:2])))
        elif tag == "g":
            group = args[0]
        elif tag == "f":
            groups[group].append([tuple(int(a) - 1 for a in pair.split("/")[:2]) for pair in args])
    return points, uv, groups


def target(archive, name):
    for line in archive.read(f"targets/{name}.target").decode().splitlines():
        if line and line[0].isdigit():
            i, x, y, z = line.split()
            yield int(i), Vector((float(x), float(y), float(z)))


def world(p):
    return offset((p[0], p[1] - FLOOR, p[2]))


def offset(p):
    return Vector((p[0] * SCALE * WIDTH, -p[2] * SCALE * DEPTH, p[1] * SCALE))


def collection(name, parent):
    item = bpy.data.collections.new(name)
    parent.children.link(item)
    return item


def material(name, rgb, roughness, texture=None, metallic=0, scale=0, strength=.16):
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = (*rgb, 1)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    links = mat.node_tree.links
    shader = nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (*rgb, 1)
    shader.inputs["Roughness"].default_value = roughness
    shader.inputs["Metallic"].default_value = metallic
    if texture:
        node = nodes.new("ShaderNodeTexImage")
        node.image = texture
        links.new(node.outputs["Color"], shader.inputs["Base Color"])
    if scale:
        noise = nodes.new("ShaderNodeTexNoise")
        coords = nodes.new("ShaderNodeTexCoord")
        noise.inputs["Scale"].default_value = scale
        noise.inputs["Roughness"].default_value = .7
        links.new(coords.outputs["Object"], noise.inputs["Vector"])
        bump = nodes.new("ShaderNodeBump")
        bump.inputs["Strength"].default_value = strength
        bump.inputs["Distance"].default_value = .00032
        links.new(noise.outputs["Fac"], bump.inputs["Height"])
        links.new(bump.outputs["Normal"], shader.inputs["Normal"])
    return mat


def mesh(name, verts, faces, materials, dest, uvs=None):
    data = bpy.data.meshes.new(name)
    data.from_pydata(verts, [], faces)
    data.update()
    if uvs:
        uv = data.uv_layers.new(name="UVMap")
        for poly, corners in zip(data.polygons, uvs):
            for index, coord in zip(poly.loop_indices, corners):
                uv.data[index].uv = coord
    for m in materials:
        data.materials.append(m)
    for p in data.polygons:
        p.use_smooth = True
    ob = bpy.data.objects.new(name, data)
    dest.objects.link(ob)
    return ob


def obj_part(name, points, uv, source_faces, mat, dest):
    used = sorted({i for row in source_faces for i, _ in row})
    remap = {i: j for j, i in enumerate(used)}
    faces = [[remap[i] for i, _ in row] for row in source_faces]
    corners = [[uv[j] for _, j in row] for row in source_faces]
    return mesh(name, [world(points[i]) for i in used], faces, [mat], dest, corners), remap


def subd(obj, levels=1):
    modifier = obj.modifiers.new("Render smoothing", "SUBSURF")
    modifier.levels = levels
    modifier.render_levels = levels


def attach(obj, rig, weights):
    obj.parent = rig
    groups = {}
    for i, influence in enumerate(weights):
        for name, weight in influence.items():
            if name not in groups:
                groups[name] = obj.vertex_groups.new(name=name)
            groups[name].add([i], weight, "REPLACE")
    skin = obj.modifiers.new("Skin deformation", "ARMATURE")
    skin.object = rig
    skin.use_deform_preserve_volume = True


def bound(obj, rig, name):
    attach(obj, rig, [{name: 1.0}] * len(obj.data.vertices))


def normalize(values):
    values = dict(sorted(values.items(), key=lambda kv: kv[1], reverse=True)[:4])
    influence = sum(values.values())
    return {k: v / influence for k, v in values.items()} if influence else {"root": 1.0}


def make_rig(archive, points, dest):
    data = json.loads(archive.read("rigs/default.mhskel"))
    rig = bpy.data.objects.new("RIG_Nahrabad_Citizen01", bpy.data.armatures.new("Citizen skeleton"))
    dest.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    rig.select_set(True)
    rig.show_in_front = True
    rig.data.display_type = "STICK"
    bpy.ops.object.mode_set(mode="EDIT")

    def loc(name):
        ids = data["joints"][name]
        return sum((world(points[i]) for i in ids), Vector()) / len(ids)

    for name, spec in data["bones"].items():
        bone = rig.data.edit_bones.new(name)
        bone.head, bone.tail = (loc(spec[key]) for key in ("head", "tail"))
        if (bone.tail - bone.head).length < .0001:
            bone.tail.z += .001
        triplet = data["planes"].get(spec["rotation_plane"])
        if isinstance(triplet, list) and len(triplet) == 3:
            a, b, c = (loc(j) for j in triplet)
            normal = (b - a).cross(c - b)
            if normal.length > 1e-8:
                bone.align_roll(normal)
    for name, spec in data["bones"].items():
        if spec["parent"]:
            rig.data.edit_bones[name].parent = rig.data.edit_bones[spec["parent"]]
    bpy.ops.object.mode_set(mode="OBJECT")
    weights = defaultdict(dict)
    for name, entries in json.loads(archive.read("rigs/default_weights.mhw"))["weights"].items():
        for i, w in entries:
            if w > 0:
                weights[i][name] = w
    return rig, weights


def point_gauss(x, center, width):
    return math.exp(-((x - center) / width) ** 2)


def skin_surface(skin):
    nodes = skin.node_tree.nodes
    links = skin.node_tree.links
    shader = nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (1, 1, 1, 1)
    shader.inputs["Roughness"].default_value = .57
    shader.inputs["Specular IOR Level"].default_value = .31
    shader.inputs["Subsurface Weight"].default_value = .20
    shader.inputs["Subsurface Radius"].default_value = (1, .42, .24)
    shader.inputs["Subsurface Scale"].default_value = .007
    coords = nodes.new("ShaderNodeTexCoord").outputs["Object"]

    def texture(kind, label, scale):
        node = nodes.new(kind)
        node.label = label
        node.inputs["Scale"].default_value = scale
        links.new(coords, node.inputs["Vector"])
        return node

    def math_node(operation, a, b):
        node = nodes.new("ShaderNodeMath")
        node.operation = operation
        for index, source in enumerate((a, b)):
            if isinstance(source, bpy.types.NodeSocket):
                links.new(source, node.inputs[index])
            else:
                node.inputs[index].default_value = source
        return node.outputs[0]

    pore = texture("ShaderNodeTexVoronoi", "Pore depressions", 2700).outputs["Distance"]
    micro = texture("ShaderNodeTexNoise", "Broken skin grain", 1030).outputs["Fac"]
    patches = texture("ShaderNodeTexNoise", "Sebum and dry patches", 75).outputs["Fac"]
    surface = nodes.new("ShaderNodeVertexColor")
    surface.layer_name = "SkinResponse"
    response = nodes.new("ShaderNodeSeparateColor")
    links.new(surface.outputs["Color"], response.inputs["Color"])
    regional = math_node("MULTIPLY", response.outputs["Red"], .17)
    patchy = math_node("MULTIPLY", patches, .19)
    rough = math_node("ADD", math_node("ADD", .40, regional), patchy)
    links.new(rough, shader.inputs["Roughness"])
    oily = math_node("SUBTRACT", .42, math_node("MULTIPLY", response.outputs["Red"], .18))
    spec = math_node("ADD", oily, math_node("MULTIPLY", micro, .065))
    links.new(spec, shader.inputs["Specular IOR Level"])
    grain = math_node("ADD", math_node("MULTIPLY", pore, .43), math_node("MULTIPLY", micro, .57))
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = .43
    bump.inputs["Distance"].default_value = .00031
    links.new(grain, bump.inputs["Height"])
    links.new(bump.outputs["Normal"], shader.inputs["Normal"])
    pigment = texture("ShaderNodeTexNoise", "Pigment clusters", 150).outputs["Fac"]
    pigment = math_node("ADD", .90, math_node("MULTIPLY", pigment, .18))
    spots = texture("ShaderNodeTexVoronoi", "Sparse freckles", 192).outputs["Distance"]
    falloff = nodes.new("ShaderNodeMapRange")
    falloff.inputs["From Min"].default_value = .04
    falloff.inputs["From Max"].default_value = .18
    falloff.inputs["To Min"].default_value = .20
    falloff.inputs["To Max"].default_value = 0
    links.new(spots, falloff.inputs["Value"])
    spots = math_node("MULTIPLY", falloff.outputs["Result"], response.outputs["Green"])
    var = math_node("SUBTRACT", pigment, spots)
    base = nodes.new("ShaderNodeVertexColor")
    base.layer_name = "Complexion"
    combine = nodes.new("ShaderNodeMixRGB")
    combine.blend_type = "MULTIPLY"
    combine.inputs[0].default_value = 1
    links.new(base.outputs["Color"], combine.inputs[1])
    links.new(var, combine.inputs[2])
    links.new(combine.outputs["Color"], shader.inputs["Base Color"])


def skin_paint(body, points, remap, eyes, tone):
    layer = body.data.color_attributes.new(name="Complexion", type="BYTE_COLOR", domain="POINT")
    surface = body.data.color_attributes.new(name="SkinResponse", type="FLOAT_COLOR", domain="POINT")
    body.data.color_attributes.active_color = layer
    for i, j in remap.items():
        lateral, h, front = points[i]
        x = abs(lateral)
        color = Vector((.244, .107, .061))
        dryness = .77
        freckles = 0
        if h > 6.4:
            face = min(1, max(0, (front - .53) * 2.6))
            cheek = point_gauss(x, .5, .255) * point_gauss(h, eyes.y - .35, .25) * face
            cheek *= .9 + .1 * math.sin(lateral * 7 + .3)
            eye = point_gauss(x, eyes.x + .03, .24) * point_gauss(h, eyes.y - .14, .16) * face
            beard = point_gauss(h, 6.70, .25) * min(1, max(0, (front - .35))) * .80
            shape = 6.865 + .023 * point_gauss(x, .095, .06) - .06 * (x / .38) ** 2
            lip = point_gauss(x, .0, .29) * point_gauss(h, shape, .095) * min(1, max(0, (front - 1.30) * 9))
            nose = point_gauss(x, .13, .14) * point_gauss(h, eyes.y - .39, .18) * face
            ear = point_gauss(x, .81, .16) * point_gauss(h, eyes.y - .18, .25)
            color += Vector((.048, -.013, -.009)) * (cheek + nose + ear)
            color = color.lerp(Vector((.130, .055, .041)), .43 * eye)
            color = color.lerp(Vector((.098, .054, .039)), .62 * beard)
            color = color.lerp(Vector((.228, .060, .053)), .72 * lip)
            t_zone = (point_gauss(x, 0, .24) * point_gauss(h, eyes.y - .27, .47) +
                      .56 * point_gauss(x, 0, .42) * point_gauss(h, eyes.y + .49, .24)) * face
            dryness = min(1, .82 + .15 * beard - .57 * t_zone - .18 * lip)
            freckles = min(1, 1.65 * cheek + .75 * nose)
        mottling = noise.noise(Vector((lateral * 8, h * 10, front * 8)))
        color += Vector((.017, .009, .005)) * mottling
        layer.data[j].color = (*(max(0, c) * tone for c in color), 1)
        surface.data[j].color = (dryness, freckles, 0, 1)


def blend_shapes(archive, body, remap):
    body.shape_key_add(name="Basis")
    units = "expression/units/asian/"
    names = {
        "Blink_L": units + "eye-left-closure",
        "Blink_R": units + "eye-right-closure",
        "Smile": units + "mouth-corner-puller",
        "Brow_Inner_Up_L": units + "eyebrows-left-inner-up",
        "Brow_Inner_Up_R": units + "eyebrows-right-inner-up",
        "Nose_Projection": "nose/nose-scale-depth-incr",
        "Chin_Width": "chin/chin-width-incr",
    }
    for name, path in names.items():
        key = body.shape_key_add(name=name)
        for index, delta in target(archive, path):
            if index in remap:
                key.data[remap[index]].co += offset(delta)


def make_eyes(archive, points, rig, dest):
    vertices, uv, groups = obj_data(archive.read("eyes/high-poly/high-poly.obj").decode())
    mapping = archive.read("eyes/high-poly/high-poly.mhclo").decode().split("verts 0\n", 1)[1]
    rows = []
    factors = {}
    for line in archive.read("eyes/high-poly/high-poly.mhclo").decode().splitlines():
        if line.startswith(("x_scale", "y_scale", "z_scale")):
            axis, a, b, length = line.split()
            k = "xyz".index(axis[0])
            factors[k] = abs(points[int(a)][k] - points[int(b)][k]) / float(length)
    for line in mapping.splitlines():
        fields = line.split()
        if not fields or not fields[0].isdigit():
            if rows:
                break
            continue
        if len(fields) == 1:
            rows.append(points[int(fields[0])])
        else:
            a, b, c = map(int, fields[:3])
            wa, wb, wc, dx, dy, dz = map(float, fields[3:])
            rows.append(points[a] * wa + points[b] * wb + points[c] * wc +
                        Vector(tuple(v * factors[k] for k, v in enumerate((dx, dy, dz)))))
    assert len(rows) == len(vertices)
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "Iris_HazelBrown_CC0.png"
        path.write_bytes(archive.read("eyes/materials/brown_eye.png"))
        image = bpy.data.images.load(str(path))
        image.pack()
        image.filepath = "//Iris_HazelBrown_CC0.png"
    mat = material("Brown iris · wet sclera", (.25, .19, .14), .25, texture=image)
    shader = mat.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Coat Weight"].default_value = .3
    shader.inputs["Coat Roughness"].default_value = .10
    def opaque_eye_surface(face):
        return not all(uv[i][0] > .86 and uv[i][1] < .14 for _, i in face)

    faces = [face for group in groups.values() for face in group if opaque_eye_surface(face)]
    for sign, side in ((1, "L"), (-1, "R")):
        selected = [face for face in faces if rows[face[0][0]].x * sign > 0]
        obj, _ = obj_part(f"Eye_{side}", rows, uv, selected, mat, dest)
        bound(obj, rig, f"eye.{side}")


def skin_transfer(points, remap, weights):
    indices = list(remap)
    kd = KDTree(len(indices))
    for i in indices:
        kd.insert(points[i], i)
    kd.balance()

    def transfer(p):
        result = defaultdict(float)
        for _, i, dist in kd.find_n(p, 5):
            for name, value in weights[i].items():
                result[name] += value / (dist + .03) ** 2
        return normalize(result)

    return transfer


def loft(name, rings, mats, dest, rig, skin, caps=False, material_rows=None):
    count = len(rings[0])
    faces, uv = [], []
    for j in range(len(rings) - 1):
        v0, v1 = j / (len(rings) - 1), (j + 1) / (len(rings) - 1)
        for i in range(count):
            nxt = (i + 1) % count
            faces.append((j * count + i, j * count + nxt, (j + 1) * count + nxt, (j + 1) * count + i))
            u0, u1 = i / count, (i + 1) / count
            uv.append(((u0, v0), (u1, v0), (u1, v1), (u0, v1)))
    if caps:
        faces.extend((tuple(reversed(range(count))), tuple(range((len(rings) - 1) * count, len(rings) * count))))
        uv.extend([tuple((.5 + .5 * math.cos(i * TAU / count), .5 + .5 * math.sin(i * TAU / count))
                         for i in order) for order in (reversed(range(count)), range(count))])
    positions = [v for row in rings for v in row]
    ob = mesh(name, [world(p) for p in positions], faces, mats, dest, uv)
    if material_rows:
        for poly in ob.data.polygons:
            poly.material_index = material_rows.get(poly.index // count, 0)
    attach(ob, rig, [skin(p) for p in positions])
    return ob


def detail_tubes(name, lines, radii, mats, dest, rig, skin, seed=0):
    rng = random.Random(seed)
    verts, faces, color = [], [], []
    for line, radius in zip(lines, radii):
        if len(line) < 2:
            continue
        start = len(verts)
        shade = rng.randrange(len(mats))
        for j, p in enumerate(line):
            tangent = (line[min(j + 1, len(line) - 1)] - line[max(j - 1, 0)]).normalized()
            axis = tangent.cross(Vector((0, 0, 1))).normalized()
            if axis.length < .1:
                axis = tangent.cross(Vector((0, 1, 0))).normalized()
            other = tangent.cross(axis).normalized()
            rr = radius * (1 - .83 * (j / (len(line) - 1)) ** 4)
            for k in range(4):
                t = k * TAU / 4
                verts.append(p + rr * (math.cos(t) * axis + math.sin(t) * other))
            if j:
                for k in range(4):
                    n = (k + 1) % 4
                    faces.append(tuple(start + i for i in ((j - 1) * 4 + k, (j - 1) * 4 + n, j * 4 + n, j * 4 + k)))
                    color.append(shade)
    ob = mesh(name, [world(p) for p in verts], faces, mats, dest)
    for f, index in zip(ob.data.polygons, color):
        f.material_index = index
    attach(ob, rig, [skin(p) for p in verts])
    return ob


def torso_ring(row, count=64):
    h, width, back, front, fold = row
    for i in range(count):
        t = i * TAU / count
        wave = fold * (.48 * math.sin(5 * t + 1.4 * h) +
                       .28 * math.cos(9 * t - .9 * h) + .24 * math.sin(13 * t + .8 * h))
        s, c = math.sin(t), math.cos(t)
        x = (width + wave) * s
        depth = (front - back) / 2
        mid = (front + back) / 2
        yield Vector((x, h, mid + (depth + wave) * c))


def garment(rig, bvh, transfer, dest, sleeve_axis, palette):
    swatch = Vector((.027, .115, .105) if palette == "mineral-teal" else (.142, .055, .034))
    cotton = material(f"Kurta · {palette} cotton", swatch, .82, scale=620)
    trim = material("Kurta · bias binding", swatch * .58, .77, scale=650)
    thread = material("Kurta · pale topstitch", swatch * 1.8 + Vector((.06, .04, .03)), .86)
    placket = material("Kurta · panel facing", swatch * 1.23, .81, scale=630)
    buttons = material("Kurta · natural horn", (.092, .058, .033), .4)
    pants = material("Trousers · warm undyed twill", (.32, .248, .157), .84, scale=590)
    pants_trim = material("Trousers · folded cuff", (.255, .194, .121), .85, scale=590)
    rows = [
        (-2.62, 1.99, -.87, 1.30, .105), (-2.57, 2.00, -.88, 1.32, .108),
        (-2.35, 2.02, -.86, 1.34, .1), (-1.83, 2.00, -.84, 1.36, .10),
        (-1.25, 2.01, -.82, 1.38, .07), (-.68, 2.02, -.98, 1.37, .07),
        (.02, 1.99, -1.12, 1.39, .07), (.68, 1.84, -1.11, 1.45, .06),
        (1.36, 1.71, -.96, 1.49, .073), (2.04, 1.60, -.88, 1.53, .076),
        (2.72, 1.60, -.91, 1.54, .064), (3.35, 1.72, -.96, 1.57, .055),
        (3.92, 1.78, -.98, 1.54, .059), (4.47, 1.85, -1.06, 1.54, .048),
        (4.94, 1.87, -1.02, 1.41, .036), (5.33, 1.85, -.94, 1.24, .025),
        (5.57, 1.69, -.82, 1.08, .023), (5.84, 1.42, -.72, .96, .017),
        (6.01, 1.22, -.63, .91, .012), (6.12, 1.01, -.53, .89, .009),
    ]

    def shirt_weights(p):
        x, h, _ = p
        if h < 1.2:
            return {"root": 1.0}
        w = transfer(p)
        filtered = {n: v for n, v in w.items()
                    if n.startswith(("spine", "clavicle", "shoulder", "root", "neck"))}
        if h > 3.7 and abs(x) > 1.35:
            filtered.update({n: v for n, v in w.items() if n.startswith("upperarm")})
        return normalize(filtered)

    def torso_at(h):
        for a, b in zip(rows, rows[1:]):
            if a[0] <= h <= b[0]:
                f = (h - a[0]) / (b[0] - a[0])
                return tuple(v + (w - v) * f for v, w in zip(a, b))
        return rows[-1]

    def front(x, h, delta=.02):
        _, width, b, f, fold = torso_at(h)
        t = math.asin(max(-1, min(1, x / width)))
        wave = fold * (.48 * math.sin(5 * t + 1.4 * h) +
                       .28 * math.cos(9 * t - .9 * h) + .24 * math.sin(13 * t + .8 * h))
        return Vector((x, h, (f + b) / 2 + ((f - b) / 2 + wave) * math.cos(t) + delta))

    bodice = [list(torso_ring(r)) for r in rows]
    for ring, (h, width, *_) in zip(bodice, rows):
        for p in ring:
            p.y -= .13 * (abs(p.x) / width) ** 3 * point_gauss(h, 5.52, .60)
    kurta = loft("Kurta_Body", bodice, [cotton, trim], dest, rig,
                 shirt_weights, material_rows={0: 1, len(rows) - 2: 1})
    subd(kurta)
    collar = [(6.10, 1.015, -.540, .903, .006), (6.13, 1.012, -.539, .896, .006),
              (6.33, .754, -.422, .910, .004), (6.35, .745, -.413, .897, .004)]
    ring_set = []
    for j, row in enumerate(collar):
        ring = list(torso_ring(row))
        for p in ring:
            p.y -= (j / 3) * .16 * point_gauss(p.x, 0, .15) if p.z > .55 else 0
        ring_set.append(ring)
    ob = loft("Kurta_StandCollar", ring_set, [trim, cotton], dest, rig, shirt_weights,
              material_rows={1: 1})
    subd(ob)
    for sign, side in ((1, "L"), (-1, "R")):
        arm = [Vector((sign * v.x, v.y, v.z)) for v in sleeve_axis]
        sleeve = []
        angles = 48
        for j in range(25):
            t = j / 24
            if t < .54:
                center = arm[0].lerp(arm[1], t / .54)
                tangent = (arm[1] - arm[0]).normalized()
            else:
                center = arm[1].lerp(arm[2], (t - .54) / .46)
                tangent = (arm[2] - arm[1]).normalized()
            tangent = (arm[1] - arm[0]).normalized().lerp(tangent, min(1, abs(t - .54) * 8))
            across = Vector((0, 0, 1)).cross(tangent).normalized() * sign
            fore = tangent.cross(across).normalized() * sign
            ring = []
            for i in range(angles):
                a = i * TAU / angles
                ray = across * math.cos(a) + fore * math.sin(a)
                hit, _, _, dist = bvh.ray_cast(center, ray, 1.1)
                base = .54 - .23 * t
                if hit is not None:
                    base = max(base, min(.59 + .08 * (1 - t), dist))
                seam = .046 + .026 * math.sin(5 * a + 10 * t) ** 4
                crease = (.032 * point_gauss(t, .87, .19) + .032 * point_gauss(t, .53, .14))
                crease *= math.sin(55 * t + 2 * a)
                fit = min(1.0, .51 + 3.5 * t)
                ring.append(center + ray * (base + seam + crease) * fit)
            sleeve.append(ring if sign > 0 else ring[::-1])
        ob = loft(f"Kurta_Sleeve_{side}", sleeve, [cotton, trim], dest, rig, transfer,
                  material_rows={22: 1, 23: 1})
        subd(ob)
        contour = sleeve[22] + [sleeve[22][0]]
        detail_tubes(f"Kurta_CuffTopstitch_{side}", [contour], [.008], [thread], dest, rig, transfer)

        def leg_weights(p):
            z = p.y
            if z > -1.85:
                return normalize({"root": .36, f"upperleg01.{side}": .64})
            return normalize({n: v for n, v in transfer(p).items() if n.endswith(f".{side}") and
                              n.startswith(("upperleg", "lowerleg", "foot"))})

        leg_rows = [
            (-7.62, 1.88, .38, -.30, .61, .050), (-7.55, 1.88, .41, -.33, .64, .050),
            (-7.42, 1.87, .45, -.37, .62, .065), (-7.21, 1.86, .48, -.42, .65, .085),
            (-6.96, 1.84, .48, -.48, .63, .068), (-6.58, 1.78, .52, -.52, .60, .050),
            (-5.95, 1.74, .55, -.58, .61, .042), (-5.39, 1.69, .57, -.66, .66, .045),
            (-4.84, 1.68, .63, -.73, .74, .055), (-4.27, 1.65, .65, -.66, .82, .05),
            (-3.71, 1.56, .70, -.57, .96, .059), (-3.22, 1.48, .72, -.51, 1.08, .050),
            (-2.83, 1.34, .62, -.51, .92, .043), (-2.52, 1.28, .50, -.42, .85, .04),
            (-1.93, 1.20, .45, -.40, .80, .027),
        ]
        rings = [[v + Vector((sign * cx, 0, 0)) for v in torso_ring((h, w, b, f, fold), 48)]
                 for h, cx, w, b, f, fold in leg_rows]
        ob = loft(f"Trousers_{side}", rings, [pants, pants_trim], dest, rig, leg_weights,
                  material_rows={0: 1, 1: 1})
        subd(ob)

    # The overlap panel and chest pocket follow the sewn bodice rather than the body.
    verts = [front(x, h) for h in (4.39, 4.46, 4.8, 5.16, 5.52, 6.10) for x in (-.14, .15)]
    ob = mesh("Kurta_ButtonPlacket", [world(v) for v in verts],
              [(i, i + 1, i + 3, i + 2) for i in range(0, 10, 2)], [placket], dest)
    attach(ob, rig, [shirt_weights(p) for p in verts])
    pocket = [front(x, z, lift) for x, z, lift in ((.68, 4.85, .025), (1.24, 4.85, .028),
              (1.23, 4.31, .035), (1.13, 4.20, .055), (.77, 4.22, .059), (.68, 4.32, .035),
              (.96, 4.53, .083))]
    ob = mesh("Kurta_WeltPocket", [world(v) for v in pocket], [(i, (i + 1) % 6, 6) for i in range(6)],
              [placket], dest)
    attach(ob, rig, [shirt_weights(p) for p in pocket])
    pen = material("Pen · oxblood enamel", (.10, .020, .014), .31)
    clip = material("Pen · brushed brass", (.31, .19, .069), .34, metallic=.69)
    pen_rings = [[front(1.08 + radius * math.sin(TAU * k / 20), h,
                       .06 + radius * math.cos(TAU * k / 20)) for k in range(20)]
                 for h, radius in ((4.78, .036), (4.96, .037), (4.98, .041), (5.01, .035))]
    loft("PocketPen", pen_rings, [pen, clip], dest, rig, shirt_weights, caps=True, material_rows={2: 1})
    stitch = []
    for x in (-.11, .118):
        for j in range(24):
            h = 4.47 + j * .055
            stitch.append([front(x, h, .033), front(x, h + .031, .035)])
    for a, b in zip(pocket[:6], pocket[1:6] + pocket[:1]):
        for j in range(max(4, round((b - a).length / .055))):
            t = j / max(4, round((b - a).length / .055))
            stitch.append([a.lerp(b, t) + Vector((0, 0, .012)), a.lerp(b, min(1, t + .038)) + Vector((0, 0, .012))])
    detail_tubes("Kurta_VisibleTopstitch", stitch, [.006] * len(stitch), [thread], dest, rig, shirt_weights)
    for j in range(4):
        p = front(.008, 4.68 + j * .29, .025)
        rings = [[p + Vector((radius * math.sin(t * TAU / 18), radius * math.cos(t * TAU / 18), d))
                  for t in range(18)] for d, radius in ((0, .059), (.022, .063), (.042, .053))]
        loft(f"Kurta_HornButton_{j + 1}", rings, [buttons], dest, rig, shirt_weights, caps=True)


def shoes(rig, dest):
    leather = material("Shoes · waxed walnut upper", (.103, .044, .022), .38, scale=410)
    welt_mat = material("Shoes · stitched welt", (.067, .034, .018), .66)
    rubber = material("Shoes · charcoal rubber", (.028, .023, .019), .82)
    thread = material("Shoes · flax thread", (.29, .166, .075), .8)
    for sign, side in ((1, "L"), (-1, "R")):
        def foot_weights(_):
            return {f"foot.{side}": 1.0}

        def shoe_ring(h, width, front, back, center):
            values = []
            for j in range(64):
                t = j * TAU / 64
                sa, ca = math.sin(t), math.cos(t)
                x = sign * (center + width * sa * (1 + .20 * ca) - .22 * max(0, ca))
                depth = (front + back) / 2 + (front - back) / 2 * ca
                values.append(Vector((x, h, depth)))
            return values if sign > 0 else values[::-1]

        rows = [(-8.02, .53, 2.37, -.56, 1.95), (-7.99, .56, 2.43, -.60, 1.95),
                (-7.90, .57, 2.44, -.61, 1.95), (-7.87, .54, 2.39, -.57, 1.95),
                (-7.85, .52, 2.34, -.54, 1.95), (-7.74, .515, 2.28, -.53, 1.95),
                (-7.64, .497, 2.07, -.51, 1.94), (-7.53, .472, 1.67, -.49, 1.91),
                (-7.37, .43, 1.02, -.46, 1.88), (-7.27, .41, .69, -.41, 1.86),
                (-7.23, .40, .60, -.39, 1.86)]
        rings = [shoe_ring(*r) for r in rows]
        ob = loft(f"LeatherSlipOn_{side}", rings, [leather, rubber, welt_mat], dest, rig,
                  foot_weights, caps=True, material_rows={0: 1, 1: 1, 2: 2, 3: 2})
        subd(ob)
        edge = rings[3]
        stitches = []
        for i, a in enumerate(edge):
            b = edge[(i + 1) % len(edge)]
            shift = Vector((0, .018, 0))
            stitches.append([a + shift, a.lerp(b, .54) + shift])
        detail_tubes(f"LeatherSlipOn_Welt_{side}", stitches, [.012] * len(stitches), [thread],
                     dest, rig, foot_weights)


def brow_morphs(body, brows):
    data = body.data
    data.calc_loop_triangles()
    verts = [v.co for v in data.vertices]
    triangles = [tuple(tri.vertices) for tri in data.loop_triangles]
    surface = BVHTree.FromPolygons(verts, triangles, all_triangles=True)
    for side, brow in brows.items():
        name = f"Brow_Inner_Up_{side}"
        source = data.shape_keys.key_blocks[name]
        brow.shape_key_add(name="Basis")
        key = brow.shape_key_add(name=name)
        for vertex in key.data:
            point, _, triangle, _ = surface.find_nearest(vertex.co)
            indices = triangles[triangle]
            moved = barycentric_transform(point, *(verts[i] for i in indices),
                                          *(source.data[i].co for i in indices))
            vertex.co += moved - point
        driver = key.driver_add("value").driver
        driver.type = "AVERAGE"
        variable = driver.variables.new()
        variable.type = "SINGLE_PROP"
        variable.targets[0].id_type = "KEY"
        variable.targets[0].id = data.shape_keys
        variable.targets[0].data_path = source.path_from_id("value")


def hair_and_brows(bvh, eyes, rig, dest, crop):
    rng = random.Random(37)
    shades = [material(f"Hair · pigment {i:02}", (v, v * .71, v * .53), .55)
              for i, v in enumerate((.012, .016, .021, .027, .036))]
    for mat in shades:
        mat.node_tree.nodes.get("Principled BSDF").inputs["Specular IOR Level"].default_value = .29
    cap_mat = material("Hair · close-cropped roots", (.018, .011, .008), .76, scale=800)
    center = Vector((0, eyes.y + .13, .44))

    def hair_surface(a, t):
        front = math.cos(a)
        # Temple recession, low nape, and a slightly off-center part.
        rim = 1.27 - .53 * max(0, front) ** 2 + .59 * max(0, -front) ** .6
        rim += .13 * math.sin(a) ** 2 - .027 * math.sin(3 * a + .4)
        theta = rim * t
        direction = Vector((math.sin(a) * math.sin(theta), math.cos(theta), front * math.sin(theta)))
        surface, _, _, _ = bvh.ray_cast(center + direction * 2.5, -direction, 2.5)
        if surface is None:
            surface = center + direction * .85
        volume = .026 + .13 * (1 - t ** 1.5)
        volume += .14 * max(0, math.cos(a - .50)) ** 4 * math.sin(t * math.pi) ** 4
        volume *= 1 + .21 * math.sin(4 * a + .7)
        return surface + direction * volume * (.48 if crop == "short" else 1), direction

    rings = [[hair_surface(i * TAU / 96, t)[0] for i in range(96)]
             for t in [1 - i * .99 / 24 for i in range(25)]]
    head_weights = lambda _: {"head": 1.0}
    loft("Hair_SweptCrop_Base", rings, [cap_mat], dest, rig, head_weights, caps=True)
    lines, radii = [], []
    for _ in range(1320):
        a, t = rng.uniform(0, TAU), rng.uniform(.08, 1)
        sweep = (.21 if crop == "short" else .33) + rng.uniform(-.085, .085)
        length = rng.uniform(.12, .28) * (1 - .53 * t)
        row = []
        for j in range(6):
            s = j / 5
            phi = a + sweep * math.sin(s * math.pi / 2)
            throat = min(1.013, t + s * length)
            p, normal = hair_surface(phi, throat)
            lift = (.018 + .051 * (1 - t)) * math.sin(s * math.pi) + rng.uniform(.003, .014)
            row.append(p + normal * lift)
        lines.append(row)
        radii.append(rng.uniform(.004, .012))
    detail_tubes("Hair_SweptCrop_Groom", lines, radii, shades, dest, rig, head_weights, seed=14)
    brows = {}
    for sign, side in ((1, "L"), (-1, "R")):
        lines, radii = [], []
        for i in range(208):
            f = rng.uniform(0, 1)
            x = .128 + .46 * f
            h = eyes.y + .18 + .11 * math.sin(f * math.pi * .93) - .036 * f
            h += rng.uniform(-.040, .040) * math.sin(.23 + f * 2.86)
            strand = rng.uniform(.032, .064) * (1 - .49 * f)
            row = []
            for j in range(4):
                t = j / 3
                p, _, _, _ = bvh.ray_cast(Vector((sign * (x + strand * t), h + (.034 - .052 * f) * t, 2.4)),
                                           Vector((0, 0, -1)), 2.0)
                if p:
                    row.append(p + Vector((0, 0, .009 + .009 * math.sin(t * math.pi))))
            lines.append(row)
            radii.append(rng.uniform(.0023, .0045))
        brows[side] = detail_tubes(f"Brows_{side}", lines, radii, shades[:3], dest, rig, head_weights, seed=50)
    return brows


def studio(scene, dest):
    backdrop = material("Studio · basalt gray", (.043, .055, .057), .91)
    walls = [(0, 0), (5.5, 0)] + [(5.5 + 1.3 * math.sin(TAU * j / 48),
                                   1.3 * (1 - math.cos(TAU * j / 48))) for j in range(1, 13)] + [(6.8, 6)]
    ring = 96
    verts = [(r * math.cos(TAU * i / ring), r * math.sin(TAU * i / ring), z)
             for r, z in walls for i in range(ring)]
    faces = [(n * ring + i, (n + 1) * ring + i, (n + 1) * ring + (i + 1) % ring, n * ring + (i + 1) % ring)
             for n in range(len(walls) - 1) for i in range(ring)]
    mesh("Studio cyclorama", verts, faces, [backdrop], dest)
    scene.world.use_nodes = True
    scene.world.node_tree.nodes.get("Background").inputs[0].default_value = (.29, .33, .38, 1)
    scene.world.node_tree.nodes.get("Background").inputs[1].default_value = .24

    def aim(obj, target):
        obj.rotation_euler = (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()

    for name, pos, power, color, size in [
        ("Key · softbox", (-2.35, -2.7, 3.05), 405, (1, .89, .80), 1.65),
        ("Fill · bounce", (2.6, -1.9, 2.15), 113, (.74, .86, 1), 2.4),
        ("Rim · warm", (1.5, 1.7, 2.6), 225, (1, .83, .65), 1.9),
        ("Backdrop wash", (-1.5, 2.2, 1.5), 175, (.57, .74, .81), 2.3),
    ]:
        lamp = bpy.data.lights.new(name, "AREA")
        lamp.energy, lamp.color, lamp.shape, lamp.size = power, color, "DISK", size
        obj = bpy.data.objects.new(name, lamp)
        dest.objects.link(obj)
        obj.location = pos
        aim(obj, (0, 0, 1.15))
    for name, pos, target, focal in [
        ("Front", (0, -4.25, 1.16), (0, -.02, .91), 62),
        ("ThreeQuarter", (2.65, -3.72, 1.40), (0, 0, .91), 63),
        ("Profile", (4.35, -.07, 1.18), (0, -.015, .91), 63),
        ("Portrait", (.61, -1.50, 1.71), (0, -.025, 1.57), 104),
    ]:
        camera = bpy.data.cameras.new(name)
        camera.lens = focal
        obj = bpy.data.objects.new(name, camera)
        dest.objects.link(obj)
        obj.location = pos
        aim(obj, target)
    scene.camera = bpy.data.objects["ThreeQuarter"]
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 32
    scene.cycles.use_denoising = True
    scene.view_settings.view_transform = "AgX"
    scene.render.resolution_x = 960
    scene.render.resolution_y = 1200
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"


def animation(scene, rig, body):
    def rotation(name, axis, magnitude, frame):
        bone = rig.pose.bones[name]
        bone.rotation_mode = "QUATERNION"
        basis = bone.bone.matrix_local.to_quaternion().inverted()
        bone.rotation_quaternion = Quaternion(basis @ Vector(axis), math.radians(magnitude))
        bone.keyframe_insert(data_path="rotation_quaternion", frame=frame, group=name)

    for frame, shift in ((1, 0), (24, 1), (48, 0)):
        for sign, side in ((1, "L"), (-1, "R")):
            rotation(f"upperarm01.{side}", (0, sign, 0), 32 + shift * sign * 1.6, frame)
            rotation(f"lowerarm01.{side}", (1, 0, 0), 3 + shift * 1.3, frame)
            for digit in range(2, 6):
                rotation(f"finger{digit}-1.{side}", (0, 0, sign), 15 + (digit - 2) * 3, frame)
        rotation("head", (0, 0, 1), -2.2 * shift, frame)
        rotation("spine02", (1, 0, 0), .8 * shift, frame)
    for side in ("L", "R"):
        shape = body.data.shape_keys.key_blocks[f"Blink_{side}"]
        for frame, value in ((1, 0), (29, 0), (32, 1), (35, 0), (48, 0)):
            shape.value = value
            shape.keyframe_insert(data_path="value", frame=frame)
    arm_action = rig.animation_data.action
    face_action = body.data.shape_keys.animation_data.action
    arm_action.name, face_action.name = "Idle_Loop", "Idle_Blink"
    for item in (rig, body.data.shape_keys):
        action = item.animation_data.action
        track = item.animation_data.nla_tracks.new()
        track.name = "Idle_Loop"
        track.strips.new(action.name, 1, action)
        item.animation_data.action = None
    scene.frame_start, scene.frame_end = 1, 48
    scene.render.fps = 24
    scene.frame_set(17)


def main():
    global SCALE, FLOOR, WIDTH, DEPTH
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "nahrabad-citizen-01.blend")
    parser.add_argument("--height-m", type=float, default=1.76)
    parser.add_argument("--hair", choices=("swept", "short"), default="swept")
    parser.add_argument("--build", choices=("slender", "regular", "broad"), default="regular")
    parser.add_argument("--complexion", choices=("warm", "deep"), default="warm")
    parser.add_argument("--palette", choices=("mineral-teal", "brick"), default="mineral-teal")
    options = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    if not 1.62 <= options.height_m <= 1.93:
        parser.error("--height-m must be between 1.62 and 1.93")
    WIDTH, DEPTH = {"slender": (.96, .94), "regular": (1, 1), "broad": (1.06, 1.04)}[options.build]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.world = bpy.data.worlds.new("Studio environment")
    character = collection("CHARACTER", scene.collection)
    anatomy = collection("Anatomy", character)
    wardrobe = collection("Wardrobe", character)
    grooming = collection("Grooming", character)
    stage = collection("STUDIO · not exported", scene.collection)
    authoring = collection("AUTHORING · full body fitting mesh", scene.collection)
    authoring.hide_render = True
    authoring.hide_viewport = True
    with ZipFile(ARCHIVE) as archive:
        points, uv, groups = obj_data(archive.read("3dobjs/base.obj").decode())
        for path, weight in [
            ("macrodetails/asian-male-young", .48), ("macrodetails/caucasian-male-young", .52),
            ("macrodetails/universal-male-young-averagemuscle-averageweight", 1),
            ("nose/nose-scale-depth-incr", .18), ("chin/chin-width-incr", .18),
        ]:
            for index, delta in target(archive, path):
                points[index] += weight * delta
        body_faces = groups["body"]
        ids = sorted({i for row in body_faces for i, _ in row})
        FLOOR = -8.02
        SCALE = options.height_m / (max(points[i].y for i in ids) - FLOOR)
        bvh = BVHTree.FromPolygons(points, [[i for i, _ in row] for row in body_faces])
        rig, weights = make_rig(archive, points, anatomy)
        skin = material("Skin · warm umber complexion", (.244, .107, .061), .57)
        skin_surface(skin)
        fitting, fitting_map = obj_part("Body_Fitting", points, uv, body_faces, skin, authoring)
        def exposed(index):
            x, h, _ = points[index]
            return h > 6.26 or (h > 6.07 and abs(x) < .77) or (abs(x) > 4.67 and h < 2.45)
        visible_faces = [f for f in body_faces if all(exposed(i) for i, _ in f)]
        body, remap = obj_part("Body", points, uv, visible_faces, skin, anatomy)
        eyes = sum((points[i] for i in sorted({i for f in groups["helper-l-eye"] for i, _ in f})), Vector()) / 72
        for item, mapping in ((body, remap), (fitting, fitting_map)):
            skin_paint(item, points, mapping, eyes, .66 if options.complexion == "deep" else 1)
            blend_shapes(archive, item, mapping)
            attach(item, rig, [normalize(weights[i]) for i in mapping])
        subd(body, 2)
        make_eyes(archive, points, rig, anatomy)
        enamel = material("Enamel", (.77, .69, .54), .29)
        mouth = material("Oral mucosa", (.30, .059, .057), .46)
        for group, name, mat, joint in [
            ("helper-upper-teeth", "Teeth_Upper", enamel, "head"),
            ("helper-lower-teeth", "Teeth_Lower", enamel, "jaw"),
            ("helper-tongue", "Tongue", mouth, "tongue00"),
        ]:
            ob, _ = obj_part(name, points, uv, groups[group], mat, anatomy)
            bound(ob, rig, joint)
            subd(ob)
        brows = hair_and_brows(bvh, eyes, rig, grooming, options.hair)
        brow_morphs(body, brows)
        transfer = skin_transfer(points, fitting_map, weights)
        garment(rig, bvh, transfer, wardrobe, [Vector(v) for v in ((1.40, 5.13, .14),
                (3.37, 3.43, .14), (4.63, 2.28, 1.79))], options.palette)
        shoes(rig, wardrobe)
    rig["asset_id"] = "nahrabad-citizen-01"
    rig["fictional_name"] = "Adeel Mehran"
    rig["starting_age_years"] = 24
    rig["height_m"] = options.height_m
    rig["hair_style"] = options.hair
    rig["body_build"] = options.build
    rig["complexion"] = options.complexion
    rig["wardrobe_palette"] = options.palette
    rig["style"] = "Nahrabad everyday: cotton kurta, twill trousers, leather slip-ons"
    rig["voice_key"] = "unassigned"
    studio(scene, stage)
    animation(scene, rig, body)
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                area.spaces.active.region_3d.view_perspective = "CAMERA"
                area.spaces.active.overlay.show_overlays = False
                area.spaces.active.shading.color_type = "MATERIAL"
    bpy.context.view_layer.objects.active = body
    rig.select_set(False)
    body.select_set(True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(options.output.resolve()), compress=True)


if __name__ == "__main__":
    main()
