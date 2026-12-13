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
sys.path.insert(0, str(Path(__file__).resolve().parent))
from character_textures import bake_skin, groom_maps, weave_map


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


def refine_anatomy(points, groups):
    eye_ids = sorted({i for side in ("l", "r") for face in groups[f"helper-{side}-eye"] for i, _ in face})
    eye = sum((points[i] for i in eye_ids if points[i].x > 0), Vector())
    eye /= sum(points[i].x > 0 for i in eye_ids)
    helper_eyes = set(eye_ids)
    for i, p in enumerate(points):
        sign = 1 if p.x >= 0 else -1
        x, h, front = abs(p.x), p.y, p.z
        orbit = 1 if i in helper_eyes else (
            point_gauss(x, eye.x, .31) * point_gauss(h, eye.y, .30) * point_gauss(front, eye.z, .60)
        )
        ear = point_gauss(h, 7.12, .57) * point_gauss(front, .23, .57) * max(0, min(1, (x - .74) / .31))
        jaw = point_gauss(h, 6.58, .35) * point_gauss(front, .88, .72)
        nose = point_gauss(x, .14, .18) * point_gauss(h, 7.13, .17) * point_gauss(front, 1.23, .44)
        p.x += sign * (orbit * (.031 - .055 * (x - eye.x)) + .075 * jaw * x - .045 * ear)
        p.y += orbit * -.085 * (h - eye.y) + .045 * ear - .021 * nose
        p.z += -.042 * orbit + .095 * nose + .036 * jaw + sign * .014 * point_gauss(h, 7.02, .48) * point_gauss(front, 1.12, .37)
        if h > 6.2:
            neck_blend = min(1, (h - 6.2) / .6)
            p.x *= 1 - .040 * neck_blend
            p.y -= .10 * (h - 6.2)
            p.z = .42 + (p.z - .42) * (1 - .026 * neck_blend)


def skin_surface(skin, maps):
    nodes = skin.node_tree.nodes
    links = skin.node_tree.links
    shader = nodes.get("Principled BSDF")
    shader.inputs["Roughness"].default_value = .57
    shader.inputs["Specular IOR Level"].default_value = .31
    shader.inputs["Subsurface Radius"].default_value = (1, .42, .24)
    shader.inputs["Subsurface Scale"].default_value = .006
    tex = {}
    for role, image in maps.items():
        node = nodes.new("ShaderNodeTexImage")
        node.label = role.title()
        node.image = image
        tex[role] = node.outputs["Color"]
    links.new(tex["albedo"], shader.inputs["Base Color"])
    links.new(tex["roughness"], shader.inputs["Roughness"])
    normal = nodes.new("ShaderNodeNormalMap")
    normal.inputs["Strength"].default_value = .83
    links.new(tex["normal"], normal.inputs["Color"])
    links.new(normal.outputs["Normal"], shader.inputs["Normal"])
    scatter = nodes.new("ShaderNodeMath")
    scatter.operation = "MULTIPLY"
    scatter.inputs[1].default_value = .29
    links.new(tex["sss"], scatter.inputs[0])
    links.new(scatter.outputs[0], shader.inputs["Subsurface Weight"])


def skin_paint(body, points, remap, eyes, tone, hero=False):
    layer = body.data.color_attributes.new(name="Complexion", type="BYTE_COLOR", domain="POINT")
    surface = body.data.color_attributes.new(name="SkinResponse", type="FLOAT_COLOR", domain="POINT")
    body.data.color_attributes.active_color = layer
    for i, j in remap.items():
        lateral, h, front = points[i]
        x = abs(lateral)
        color = Vector((.244, .107, .061))
        dryness = .77
        freckles = 0
        beard = 0
        if h > 6.4:
            face = min(1, max(0, (front - .53) * 2.6))
            cheek = point_gauss(x, .5, .255) * point_gauss(h, eyes.y - .35, .25) * face
            cheek *= .9 + .1 * math.sin(lateral * 7 + .3)
            eye = point_gauss(x, eyes.x + .03, .24) * point_gauss(h, eyes.y - .14, .16) * face
            beard = min(1, max(0, (front - .4) * 2.0))
            beard *= min(1, .84 * point_gauss(h, 6.73, .20) + .45 * point_gauss(h, 7.00, .069) *
                         point_gauss(x, .15, .20))
            if hero:
                beard = min(1, beard * 1.38 + .40 * point_gauss(x, .58, .23) *
                            point_gauss(h, 6.82, .29) * min(1, max(0, (front - .30) * 2)))
            shape = 6.865 + .023 * point_gauss(x, .095, .06) - .06 * (x / .38) ** 2
            lip = point_gauss(x, .0, .29) * point_gauss(h, shape, .095) * min(1, max(0, (front - 1.30) * 9))
            nose = point_gauss(x, .13, .14) * point_gauss(h, eyes.y - .39, .18) * face
            ear = point_gauss(x, .81, .16) * point_gauss(h, eyes.y - .18, .25)
            color += Vector((.062, -.013, -.011)) * (cheek + nose + ear)
            color = color.lerp(Vector((.116, .052, .043)), .56 * eye)
            color = color.lerp(Vector((.111, .067, .047)), .39 * beard)
            color = color.lerp(Vector((.228, .060, .053)), .72 * lip)
            t_zone = (point_gauss(x, 0, .24) * point_gauss(h, eyes.y - .27, .47) +
                      .56 * point_gauss(x, 0, .42) * point_gauss(h, eyes.y + .49, .24)) * face
            dryness = min(1, .82 + .15 * beard - .57 * t_zone - .18 * lip)
            freckles = min(1, 1.65 * cheek + .75 * nose)
        mottling = noise.noise(Vector((lateral * 8, h * 10, front * 8)))
        color += Vector((.017, .009, .005)) * mottling
        layer.data[j].color = (*(max(0, c) * tone for c in color), 1)
        surface.data[j].color = (dryness, freckles, beard, 1)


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


def drape_rows(rows, steps):
    return [tuple(x + (y - x) * k / steps for x, y in zip(a, b))
            for a, b in zip(rows, rows[1:]) for k in range(steps)] + [rows[-1]]


def garment(rig, bvh, transfer, dest, sleeve_axis, palette, hero=False):
    swatch = Vector((.027, .115, .105) if palette == "mineral-teal" else (.142, .055, .034))
    cotton = material(f"Kurta · {palette} cotton", swatch, .82)
    trim = material("Kurta · bias binding", swatch * .72, .77)
    thread = material("Kurta · pale topstitch", swatch * 1.8 + Vector((.06, .04, .03)), .86)
    placket = material("Kurta · panel facing", swatch * 1.23, .81, scale=630)
    buttons = material("Kurta · natural horn", (.092, .058, .033), .4)
    pants = material("Trousers · warm undyed twill", (.32, .248, .157), .84)
    pants_trim = material("Trousers · folded cuff", (.255, .194, .121), .85)
    if hero:
        cotton = material("Shirt · flax linen", (.49, .365, .228), .87)
        trim = material("Shirt · folded linen", (.423, .303, .19), .86)
        thread = material("Shirt · flax topstitch", (.59, .458, .309), .88)
        placket = material("Shirt · linen facing", (.455, .333, .205), .86)
        buttons = material("Shirt · matte olivewood", (.193, .121, .064), .53)
        pants = material("Trousers · charcoal twill", (.042, .048, .046), .83)
        pants_trim = material("Trousers · charcoal cuff", (.034, .040, .038), .84)
    for mats, twill in (((cotton, trim), False), ((pants, pants_trim), True)):
        image = weave_map(twill)
        for mat in mats:
            nodes, links = mat.node_tree.nodes, mat.node_tree.links
            tex = nodes.new("ShaderNodeTexImage")
            tex.image = image
            normal = nodes.new("ShaderNodeNormalMap")
            normal.inputs["Strength"].default_value = .25
            links.new(tex.outputs["Color"], normal.inputs["Color"])
            links.new(normal.outputs["Normal"], nodes.get("Principled BSDF").inputs["Normal"])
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
    if hero:
        rows = [(-.93, 1.91, -1.00, 1.41, .071), (-.87, 1.92, -1.01, 1.42, .072),
                (-.48, 1.90, -1.10, 1.42, .081), (.02, 1.88, -1.15, 1.43, .083)] + rows[7:]
    rows = drape_rows(rows, 3)

    def tailor(p, a):
        if hero:
            h = p.y
            p.y += .26 * math.sin(a) ** 4 * point_gauss(h, -.93, .29)
            p.y -= .33 * math.cos(a) ** 34 * point_gauss(h, 6.12, .34)
            p.z += .055 * math.sin(10 * h - 5.8 * a + .9 * math.sin(2 * a)) * (
                point_gauss(h, .05 + .32 * math.sin(a), 1.3) +
                .66 * point_gauss(h, 3.44 + .46 * math.sin(a), .44)
            )
        return p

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
        return tailor(Vector((x, h, (f + b) / 2 + ((f - b) / 2 + wave) * math.cos(t) + delta)), t)

    bodice = [list(torso_ring(r)) for r in rows]
    for ring, (h, width, *_) in zip(bodice, rows):
        for i, p in enumerate(ring):
            a = i * TAU / len(ring)
            if hero:
                tailor(p, a)
                p.y -= .10 * (abs(p.x) / width) ** 3 * point_gauss(h, 5.52, .60)
                continue
            fall = point_gauss(h, -2.60, 1.50)
            p.z += fall * (.087 * math.sin(7 * a + .34 * h) + .066 * math.cos(4 * a - .48 * h)) * math.cos(a)
            p.y += fall * (.055 * math.sin(3 * a + .63) + .042 * math.cos(7 * a))
            p.y -= .13 * (abs(p.x) / width) ** 3 * point_gauss(h, 5.52, .60)
    style = "LinenShirt" if hero else "Kurta"
    kurta = loft(f"{style}_Body", bodice, [cotton, trim], dest, rig,
                 shirt_weights, material_rows={0: 1, len(rows) - 2: 1})
    subd(kurta)
    collar = [(6.08, 1.061, -.552, .887, .006), (6.13, 1.012, -.539, .896, .006),
              (6.33, .754, -.422, .910, .004), (6.35, .745, -.413, .897, .004)]
    ring_set = []
    for j, row in enumerate(collar):
        ring = list(torso_ring(row))
        for p in ring:
            p.y -= (j / 3) * .16 * point_gauss(p.x, 0, .15) if p.z > .55 else 0
        ring_set.append(ring)
    if hero:
        collar_points, collar_faces = [], []
        for side in (-1, 1):
            start = len(collar_points)
            for angle in (.29, .43, .62, .83, 1.03, 1.25, 1.51, 1.83, 2.2, 2.58, 2.86, math.pi):
                a = angle * side
                flare = point_gauss(angle, .54, .32)
                root = Vector((.72 * math.sin(a), 6.30 - .26 * max(0, math.cos(a)) ** 2,
                               .21 + .66 * math.cos(a)))
                fold = Vector((.83 * math.sin(a), root.y + .035, .21 + .76 * math.cos(a)))
                edge = Vector(((.96 + .60 * flare) * math.sin(a), 6.07 - .45 * flare,
                               .22 + (.76 + .42 * flare) * math.cos(a)))
                collar_points.extend((root, fold, edge))
            for j in range(11):
                for k in range(2):
                    i = start + j * 3 + k
                    face = (i, i + 3, i + 4, i + 1)
                    collar_faces.append(face if side > 0 else face[::-1])
        ob = mesh("LinenShirt_PointCollar", [world(p) for p in collar_points], collar_faces, [trim], dest)
        attach(ob, rig, [shirt_weights(p) for p in collar_points])
    else:
        ob = loft("Kurta_StandCollar", ring_set, [trim, cotton], dest, rig, shirt_weights,
                  material_rows={1: 1})
        subd(ob)
    hero_legs = []
    for sign, side in ((1, "L"), (-1, "R")):
        arm = [Vector((sign * v.x, v.y, v.z)) for v in sleeve_axis]
        sleeve = []
        angles = 48
        for j in range(49):
            t = j / 48 * (.76 if hero else 1)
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
                bend = .53 + .065 * math.sin(a + .4 * sign)
                crease = .095 * point_gauss(t, bend, .138) * math.sin(66 * (t - bend) + .65 * math.cos(a))
                crease *= .53 + .47 * math.cos(a - .55) ** 2
                crease += .048 * point_gauss(t, .90, .16) * math.sin(78 * t + 3 * a)
                fit = min(1.0, .51 + 3.5 * t)
                if hero:
                    seam += (.095 * point_gauss(t, .721, .015) + .070 * point_gauss(t, .752, .013)
                             - .032 * point_gauss(t, .28, .22))
                    crease += .046 * point_gauss(t, .65, .10) * math.sin(84 * t - 2.3 * a)
                ring.append(center + ray * (base + seam + crease) * fit)
            sleeve.append(ring if sign > 0 else ring[::-1])
        ob = loft(f"{style}_Sleeve_{side}", sleeve, [cotton, trim], dest, rig, transfer,
                  material_rows={j: 1 for j in range(44, 48)})
        subd(ob)
        contour = sleeve[44] + [sleeve[44][0]]
        detail_tubes(f"{style}_CuffTopstitch_{side}", [contour], [.008], [thread], dest, rig, transfer)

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
        rings = []
        for h, cx, w, b, f, fold in drape_rows(leg_rows, 4):
            if hero:
                if h > -3.22:
                    break
                w *= .94
                b, f = b * .94, f * .94
                fold *= .74
            ring = []
            for i, v in enumerate(torso_ring((h, w, b, f, fold), 48)):
                a = i * TAU / 48
                knee = h + 4.55 + .12 * sign + .31 * math.sin(a + .35 * sign)
                ankle = h + 7.24 + .19 * math.cos(2 * a + sign)
                gather = .076 * point_gauss(knee, 0, .82) * math.sin(knee * 10 + .62 * math.sin(2 * a))
                gather *= .64 + .36 * math.cos(a + .6 * sign)
                gather += .078 * point_gauss(ankle, 0, .48) * math.sin(ankle * 20)
                if hero:
                    ring.append(Vector((sign * (cx + v.x + .7 * gather * math.sin(a)),
                                        v.y, v.z + .7 * gather * math.cos(a))))
                else:
                    ring.append(v + Vector((sign * cx + gather * math.sin(a), 0, gather * math.cos(a))))
            rings.append(ring)
        if hero:
            hero_legs.append((sign, rings))
            continue
        ob = loft(f"Trousers_{side}", rings, [pants, pants_trim], dest, rig, leg_weights,
                  material_rows={j: 1 for j in range(8)})
        subd(ob)

    if hero:
        hero_trousers(hero_legs, [pants, pants_trim], dest, rig, transfer)
        heights = [-.93 + i * .14 for i in range(47)] + [5.58, 5.73]
        verts = [front(x, h, .043) for h in heights for x in (-.139, .139)]
        ob = mesh("LinenShirt_ButtonPlacket", [world(p) for p in verts],
                  [(i, i + 1, i + 3, i + 2) for i in range(0, len(verts) - 2, 2)], [placket], dest)
        attach(ob, rig, [shirt_weights(p) for p in verts])
        for i, h in enumerate((-.48, .49, 1.46, 2.43, 3.40, 4.37, 5.34)):
            p = front(.011, h, .061)
            rings = [[p + Vector((radius * math.sin(t * TAU / 18), radius * math.cos(t * TAU / 18), d))
                      for t in range(18)] for d, radius in ((0, .064), (.024, .069), (.041, .056))]
            loft(f"LinenShirt_Button_{i + 1}", rings, [buttons], dest, rig, shirt_weights, caps=True)
        return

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


def hero_trousers(legs, mats, dest, rig, transfer):
    points, faces, uv, cuffs, crotch = [], [], [], [], {}
    count = len(legs[0][1][0])
    for sign, rings in legs:
        last = rings[-1]
        waist = []
        for i in range(count):
            a = i * TAU / count
            outer = i < count // 2
            waist.append(Vector((sign * 1.75 * max(0, math.sin(a)),
                                 -.49 if outer else -.49 - 1.88 * abs(math.sin(a)) ** .74,
                                 .17 + .80 * math.cos(a))))
        rows = rings + [[a.lerp(b, j / 15) for a, b in zip(last, waist)] for j in range(1, 16)]
        indices = []
        for j, row in enumerate(rows):
            ring = []
            for i, p in enumerate(row):
                shared = j == len(rows) - 1 and (i == 0 or i >= count // 2)
                if shared and i in crotch:
                    ring.append(crotch[i])
                else:
                    ring.append(len(points))
                    if shared:
                        crotch[i] = len(points)
                    points.append(p)
            indices.append(ring)
        for j, (lower, upper) in enumerate(zip(indices, indices[1:])):
            for i in range(count):
                n = (i + 1) % count
                face = (lower[i], lower[n], upper[n], upper[i])
                tex = ((i/count, j/(len(rows)-1)), ((i+1)/count, j/(len(rows)-1)),
                       ((i+1)/count, (j+1)/(len(rows)-1)), (i/count, (j+1)/(len(rows)-1)))
                faces.append(face if sign > 0 else face[::-1])
                uv.append(tex if sign > 0 else tex[::-1])
                if j < 7:
                    cuffs.append(len(faces) - 1)
    ob = mesh("Trousers_Tailored", [world(p) for p in points], faces, mats, dest, uv)
    for i in cuffs:
        ob.data.polygons[i].material_index = 1
    attach(ob, rig, [transfer(p) for p in points])
    subd(ob)


def shoes(rig, dest, hero=False):
    leather = material("Shoes · waxed walnut upper", (.103, .044, .022), .38, scale=410)
    if hero:
        upper = leather.node_tree.nodes.get("Principled BSDF")
        upper.inputs["Base Color"].default_value = (.062, .035, .021, 1)
        upper.inputs["Roughness"].default_value = .58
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


def hair_and_brows(bvh, eyes, rig, dest, crop, tone):
    rng = random.Random(37)
    shades = [material(f"Hair · pigment {i:02}", (v, v * .71, v * .53), .55)
              for i, v in enumerate((.012, .016, .021, .027, .036))]
    for mat in shades:
        mat.node_tree.nodes.get("Principled BSDF").inputs["Specular IOR Level"].default_value = .29
    fibers, scalp = groom_maps(tone)
    cap_mat = material("Hair · scalp and root fade", (.018, .011, .008), .76, texture=scalp)
    card_mat = material("Hair · alpha strand cards", (.021, .014, .010), .64, texture=fibers)
    for mat in (cap_mat, card_mat):
        tree = mat.node_tree
        image = next(node for node in tree.nodes if node.type == "TEX_IMAGE")
        shader = tree.nodes.get("Principled BSDF")
        shader.inputs["Specular IOR Level"].default_value = .22
        tree.links.new(image.outputs["Alpha"], shader.inputs["Alpha"])
        mat.surface_render_method = "DITHERED"
    center = Vector((0, eyes.y + .13, .44))

    def hair_surface(a, t):
        front = math.cos(a)
        # Temple recession, low nape, and a slightly off-center part.
        rim = 1.27 - .53 * max(0, front) ** 2 + .59 * max(0, -front) ** .6
        rim += .105 * math.sin(a) ** 2 - .023 * math.sin(3 * a + .4)
        rim += .017 * math.sin(11 * a + .4) + .008 * math.sin(31 * a)
        theta = rim * t
        direction = Vector((math.sin(a) * math.sin(theta), math.cos(theta), front * math.sin(theta)))
        surface, _, _, _ = bvh.ray_cast(center + direction * 2.5, -direction, 2.5)
        if surface is None:
            surface = center + direction * .85
        volume = .008 + .070 * max(0, 1 - t ** 1.5)
        volume += .091 * max(0, math.cos(a - .50)) ** 4 * math.sin(t * math.pi) ** 4
        volume *= 1 + .21 * math.sin(4 * a + .7)
        return surface + direction * volume * (.48 if crop == "short" else 1), direction

    rings = [[hair_surface(i * TAU / 96, t)[0] for i in range(96)]
             for t in [1.01 * (1 - i / 24) + .001 for i in range(25)]]
    head_weights = lambda _: {"head": 1.0}
    loft("Hair_SweptCrop_Base", rings, [cap_mat], dest, rig, head_weights)
    verts, faces, uv = [], [], []
    for layer, count in enumerate((40, 56, 76, 96, 118, 142)):
        for i in range(count):
            a = ((i + rng.uniform(-.28, .28)) / count) * TAU
            t = .14 + .157 * layer + rng.uniform(-.042, .042)
            length = rng.uniform(.16, .28) * (.71 if crop == "short" else 1)
            sweep = (.29 if crop == "short" else .53) * rng.uniform(.73, 1.2)
            sweep *= .58 + .42 * math.cos(a - .52) ** 2
            width = rng.uniform(.096, .155)
            crown = rng.uniform(.027, .063) * (1.21 - .49 * t)
            reach = .975 + rng.uniform(0, .016) + .079 * math.sin(a * 13 + .2) ** 2
            start = len(verts)
            sections = 8
            for j in range(sections):
                s = j / (sections - 1)
                phi = a + sweep * s
                throat = min(reach, t + length * s)
                p, n = hair_surface(phi, throat)
                q, _ = hair_surface(phi + .025, throat + .025 * length / sweep)
                across = (q - p).cross(n).normalized()
                lift = .005 + crown * math.sin(math.pi * s)
                for k in range(3):
                    w = (k - 1) * width * (.76 + .24 * math.sin(s * math.pi) - .44 * s * s)
                    verts.append(world(p + across * w * .5 + n * (lift + .005 * (1 - abs(k - 1)))))
            for j in range(sections - 1):
                for k in range(2):
                    i0 = start + j * 3 + k
                    faces.append((i0, i0 + 1, i0 + 4, i0 + 3))
                    v0, v1 = j / (sections - 1), (j + 1) / (sections - 1)
                    uv.append(((k / 2, v0), ((k + 1) / 2, v0), ((k + 1) / 2, v1), (k / 2, v1)))
    bound(mesh("Hair_SweptCrop_Cards", verts, faces, [card_mat], dest, uv), rig, "head")

    brows = {}
    for sign, side in ((1, "L"), (-1, "R")):
        lines, radii = [], []
        for i in range(168):
            f = rng.uniform(0, 1)
            x = .138 + .455 * f
            h = eyes.y + .162 + .101 * math.sin(f * math.pi * .93) - .043 * f
            h += rng.uniform(-.033, .033) * math.sin(.23 + f * 2.86)
            strand = rng.uniform(.032, .064) * (1 - .49 * f)
            row = []
            for j in range(4):
                t = j / 3
                p, _, _, _ = bvh.ray_cast(Vector((sign * (x + strand * t), h + (.034 - .052 * f) * t, 2.4)),
                                           Vector((0, 0, -1)), 2.0)
                if p:
                    row.append(p + Vector((0, 0, .006 + .006 * math.sin(t * math.pi))))
            lines.append(row)
            radii.append(rng.uniform(.0015, .0030))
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


def wire_glasses(eyes, rig, dest):
    center = world(eyes)
    lines, radii = [], []
    for side in (-1, 1):
        ring = []
        for i in range(65):
            a = i * TAU / 64
            x = center.x + .024 * math.cos(a)
            ring.append(Vector((side * x, center.y - .030 + .16 * x,
                                center.z + .015 * math.sin(a) - .001 * math.cos(a))))
        lines.append(ring)
        lines.append([Vector((side * x, y, center.z + z)) for x, y, z in [
            (center.x + .024, center.y - .021, -.001), (.066, -.136, .001),
            (.074, -.104, .001), (.079, -.039, .000), (.079, -.008, -.005),
            (.074, .004, -.012)
        ]])
        radii.extend((.00083, .00100))
    lines.append([Vector((x, center.y + y, center.z + z)) for x, y, z in [
        (-.010, -.028, .001), (-.006, -.040, .007), (0, -.044, .009),
        (.006, -.040, .007), (.010, -.028, .001)
    ]])
    radii.append(.00081)
    bronze = material("Eyewear · aged bronze", (.24, .15, .073), .31, metallic=.82)
    # detail_tubes works in the fitting mesh's decimeter coordinates.
    fitting = [[Vector((p.x / (SCALE * WIDTH), FLOOR + p.z / SCALE, -p.y / (SCALE * DEPTH)))
                for p in line] for line in lines]
    detail_tubes("Hero_Glasses", fitting, [radius / SCALE for radius in radii],
                 [bronze], dest, rig, lambda _: {"head": 1})


def load_hero_stage(scene, path):
    names = ["Hero lighting · GoldenHour", "Hero lighting · DuskTeaHouse"]
    cameras = ["GoldenHour", "DuskTeaHouse"]
    with bpy.data.libraries.load(str(path.resolve())) as (source, target):
        if not (set(names) <= set(source.collections) and set(cameras) <= set(source.objects)):
            raise ValueError("The stage blend must contain both hero lighting collections and cameras")
        target.collections = names
        target.objects = cameras
    for item in target.collections:
        scene.collection.children.link(item)
    for camera in target.objects:
        scene.collection.objects.link(camera)
    golden = bpy.data.objects["GoldenHour"]
    golden.data.dof.focus_distance = 2.83
    golden.rotation_euler = (Vector((.29, .31, 1.42)) - golden.location).to_track_quat("-Z", "Y").to_euler()
    bpy.data.objects["DuskTeaHouse"].data.dof.focus_distance = 2.48
    bpy.data.lights["Late sun · street"].energy = 3.3
    bpy.data.lights["Warm storefront bounce"].energy = 265
    bpy.data.lights["Pendant above the chai"].energy = 125
    bpy.data.lights["Amber light inside"].energy = 92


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
    parser.add_argument("--output", type=Path)
    parser.add_argument("--height-m", type=float, default=1.76)
    parser.add_argument("--hair", choices=("swept", "short"), default="swept")
    parser.add_argument("--build", choices=("slender", "regular", "broad"), default="regular")
    parser.add_argument("--complexion", choices=("warm", "deep"), default="warm")
    parser.add_argument("--palette", choices=("mineral-teal", "brick"), default="mineral-teal")
    parser.add_argument("--hero", action="store_true")
    parser.add_argument("--stage-from", type=Path)
    options = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    if options.stage_from and not options.hero:
        parser.error("--stage-from requires --hero")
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
    stage = collection("Hero lighting · Studio" if options.hero else "STUDIO · not exported", scene.collection)
    authoring = collection("AUTHORING · full body fitting mesh", scene.collection)
    authoring.hide_render = True
    authoring.hide_viewport = True
    with ZipFile(ARCHIVE) as archive:
        points, uv, groups = obj_data(archive.read("3dobjs/base.obj").decode())
        for path, weight in [
            ("macrodetails/asian-male-young", .48), ("macrodetails/caucasian-male-young", .52),
            ("macrodetails/universal-male-young-averagemuscle-averageweight", 1),
            ("nose/nose-scale-depth-incr", .27), ("chin/chin-width-incr", .24),
        ]:
            for index, delta in target(archive, path):
                points[index] += weight * delta
        refine_anatomy(points, groups)
        if options.hero:
            for point in points:
                jaw = point_gauss(point.y, 6.73, .23) * point_gauss(abs(point.x), .54, .30)
                point.x *= 1 + .026 * jaw
        body_faces = groups["body"]
        ids = sorted({i for row in body_faces for i, _ in row})
        FLOOR = -8.02
        SCALE = options.height_m / (max(points[i].y for i in ids) - FLOOR)
        bvh = BVHTree.FromPolygons(points, [[i for i, _ in row] for row in body_faces])
        rig, weights = make_rig(archive, points, anatomy)
        tone = .66 if options.complexion == "deep" else 1
        skin = material("Skin · warm umber complexion", tuple(tone * c for c in (.244, .107, .061)), .57)
        fitting, fitting_map = obj_part("Body_Fitting", points, uv, body_faces, skin, authoring)
        def exposed(index):
            x, h, forward = points[index]
            if options.hero:
                neck = h > 5.40 + .69 * min(1, abs(x) / .58)
                upper_chest = h > 5.23 and abs(x) < .78 and forward > .63
                forearm = abs(x) > 3.65 and h < 3.34
                return h > 6.26 or (neck and abs(x) < .74) or upper_chest or forearm
            return h > 6.26 or (h > 6.07 and abs(x) < .77) or (abs(x) > 4.67 and h < 2.45)
        visible_faces = [f for f in body_faces if all(exposed(i) for i, _ in f)]
        body, remap = obj_part("Body", points, uv, visible_faces, skin, anatomy)
        eyes = sum((points[i] for i in sorted({i for f in groups["helper-l-eye"] for i, _ in f})), Vector()) / 72
        for item, mapping in ((body, remap), (fitting, fitting_map)):
            skin_paint(item, points, mapping, eyes, tone, options.hero)
            blend_shapes(archive, item, mapping)
            attach(item, rig, [normalize(weights[i]) for i in mapping])
        skin_surface(skin, bake_skin(fitting, stubble=options.hero))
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
        crop = "short" if options.hero else options.hair
        brows = hair_and_brows(bvh, eyes, rig, grooming, crop, tone)
        brow_morphs(body, brows)
        transfer = skin_transfer(points, fitting_map, weights)
        garment(rig, bvh, transfer, wardrobe, [Vector(v) for v in ((1.40, 5.13, .14),
                (3.37, 3.43, .14), (4.63, 2.28, 1.79))], options.palette, options.hero)
        if options.hero:
            wire_glasses(eyes, rig, wardrobe)
        shoes(rig, wardrobe, options.hero)
    rig["asset_id"] = "nahrabad-hero-01" if options.hero else "nahrabad-citizen-01"
    rig["fictional_name"] = "Adeel Mehran"
    rig["starting_age_years"] = 27 if options.hero else 24
    rig["height_m"] = options.height_m
    rig["hair_style"] = crop
    rig["body_build"] = options.build
    rig["complexion"] = options.complexion
    rig["wardrobe_palette"] = "flax-charcoal" if options.hero else options.palette
    rig["style"] = ("Flax linen shirt, charcoal trousers, leather slip-ons, wire glasses" if options.hero else
                    "Nahrabad everyday: cotton kurta, twill trousers, leather slip-ons")
    rig["voice_key"] = "unassigned"
    studio(scene, stage)
    if options.stage_from:
        load_hero_stage(scene, options.stage_from)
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
    output = options.output or ROOT / f"{rig['asset_id']}.blend"
    bpy.ops.wm.save_as_mainfile(filepath=str(output.resolve()), compress=True)


if __name__ == "__main__":
    main()
