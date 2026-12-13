"""Shared Blender PBR material, UV, vehicle, tree, and character helpers for Nahrabad scenes.

Produces glTF-2.0-compatible Principled BSDF node trees using photo-derived PBR maps
from assets/blender/textures/ so Cycles renders and Three.js GLTFLoader match closely.
"""

from __future__ import annotations

import math
import random
from pathlib import Path

import bmesh
import bpy
from mathutils import Euler, Matrix, Quaternion, Vector

REPO_ROOT = Path(__file__).resolve().parents[2]
TEX_DIR = REPO_ROOT / "assets" / "blender" / "textures"
HERO_BLEND = REPO_ROOT / "assets" / "characters" / "nahrabad-hero-01.blend"


def _load_image(path: Path, colorspace: str = "sRGB") -> bpy.types.Image:
    key = path.name
    img = bpy.data.images.get(key)
    if img is None:
        img = bpy.data.images.load(str(path), check_existing=True)
        img.name = key
    img.colorspace_settings.name = colorspace
    return img


def make_pbr_mat(
    name: str,
    tex_key: str,
    uv_scale: tuple[float, float] = (1.0, 1.0),
    tint: tuple[float, float, float] = (1.0, 1.0, 1.0),
    rough_mult: float = 1.0,
    normal_strength: float = 0.85,
    metallic: float = 0.0,
    use_web_albedo: bool = True,
) -> bpy.types.Material:
    """Create a glTF-2.0-compatible Principled BSDF material from photo PBR maps."""
    existing = bpy.data.materials.get(name)
    if existing is not None:
        return existing

    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputMaterial")
    out.location = (600, 0)
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.location = (260, 0)
    bsdf.inputs["Metallic"].default_value = metallic
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    uv_node = nt.nodes.new("ShaderNodeTexCoord")
    uv_node.location = (-780, 0)
    mapping = nt.nodes.new("ShaderNodeMapping")
    mapping.location = (-580, 0)
    mapping.inputs["Scale"].default_value = (uv_scale[0], uv_scale[1], 1.0)
    nt.links.new(uv_node.outputs["UV"], mapping.inputs["Vector"])

    # Albedo
    albedo_path = TEX_DIR / (f"{tex_key}_web.jpg" if use_web_albedo else f"{tex_key}_albedo.jpg")
    if not albedo_path.exists():
        albedo_path = TEX_DIR / f"{tex_key}_albedo.jpg"
    tex_col = nt.nodes.new("ShaderNodeTexImage")
    tex_col.location = (-320, 260)
    tex_col.image = _load_image(albedo_path, "sRGB")
    nt.links.new(mapping.outputs["Vector"], tex_col.inputs["Vector"])

    if tint != (1.0, 1.0, 1.0):
        mix = nt.nodes.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        mix.blend_type = "MULTIPLY"
        mix.location = (-20, 260)
        mix.inputs["Factor"].default_value = 1.0
        mix.inputs[7].default_value = (tint[0], tint[1], tint[2], 1.0)
        nt.links.new(tex_col.outputs["Color"], mix.inputs[6])
        nt.links.new(mix.outputs[2], bsdf.inputs["Base Color"])
    else:
        nt.links.new(tex_col.outputs["Color"], bsdf.inputs["Base Color"])

    # Roughness
    rough_path = TEX_DIR / f"{tex_key}_rough.jpg"
    if rough_path.exists():
        tex_r = nt.nodes.new("ShaderNodeTexImage")
        tex_r.location = (-320, -20)
        tex_r.image = _load_image(rough_path, "Non-Color")
        nt.links.new(mapping.outputs["Vector"], tex_r.inputs["Vector"])
        if abs(rough_mult - 1.0) > 0.01:
            math_n = nt.nodes.new("ShaderNodeMath")
            math_n.operation = "MULTIPLY"
            math_n.use_clamp = True
            math_n.location = (-20, -20)
            math_n.inputs[1].default_value = rough_mult
            nt.links.new(tex_r.outputs["Color"], math_n.inputs[0])
            nt.links.new(math_n.outputs["Value"], bsdf.inputs["Roughness"])
        else:
            nt.links.new(tex_r.outputs["Color"], bsdf.inputs["Roughness"])

    # Normal
    norm_path = TEX_DIR / f"{tex_key}_normal.jpg"
    if norm_path.exists() and normal_strength > 0.0:
        tex_n = nt.nodes.new("ShaderNodeTexImage")
        tex_n.location = (-320, -320)
        tex_n.image = _load_image(norm_path, "Non-Color")
        nt.links.new(mapping.outputs["Vector"], tex_n.inputs["Vector"])
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nmap.location = (-20, -320)
        nmap.inputs["Strength"].default_value = normal_strength
        nt.links.new(tex_n.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])

    return mat


def make_foliage_mat(
    name: str = "Mat_Banyan_Foliage",
    tint: tuple[float, float, float] = (1.0, 1.0, 1.0),
) -> bpy.types.Material:
    """Alpha-clipped photographic banyan/peepal leaf card material."""
    existing = bpy.data.materials.get(name)
    if existing is not None:
        return existing

    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    mat.use_backface_culling = False
    nt = mat.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputMaterial")
    out.location = (520, 0)
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.location = (200, 0)
    bsdf.inputs["Roughness"].default_value = 0.52
    if "Subsurface Weight" in bsdf.inputs:
        bsdf.inputs["Subsurface Weight"].default_value = 0.25
        bsdf.inputs["Subsurface Scale"].default_value = 0.02
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.location = (-260, 120)
    tex.image = _load_image(TEX_DIR / "foliage_banyan_rgba.png", "sRGB")

    if tint != (1.0, 1.0, 1.0):
        mix = nt.nodes.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        mix.blend_type = "MULTIPLY"
        mix.location = (-20, 180)
        mix.inputs["Factor"].default_value = 1.0
        mix.inputs[7].default_value = (tint[0], tint[1], tint[2], 1.0)
        nt.links.new(tex.outputs["Color"], mix.inputs[6])
        nt.links.new(mix.outputs[2], bsdf.inputs["Base Color"])
    else:
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])

    # Crisp alpha cutout for Cycles + glTF MASK mode
    gt = nt.nodes.new("ShaderNodeMath")
    gt.operation = "GREATER_THAN"
    gt.location = (-20, -120)
    gt.inputs[1].default_value = 0.35
    nt.links.new(tex.outputs["Alpha"], gt.inputs[0])
    nt.links.new(gt.outputs["Value"], bsdf.inputs["Alpha"])

    return mat


def make_solid_mat(
    name: str,
    color: tuple[float, float, float],
    roughness: float = 0.55,
    metallic: float = 0.0,
    coat: float = 0.0,
) -> bpy.types.Material:
    existing = bpy.data.materials.get(name)
    if existing is not None:
        return existing
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Metallic"].default_value = metallic
    if coat > 0.0 and "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = coat
    return mat


def make_emissive_mat(
    name: str,
    color: tuple[float, float, float],
    strength: float = 8.0,
) -> bpy.types.Material:
    existing = bpy.data.materials.get(name)
    if existing is not None:
        return existing
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Emission Color"].default_value = (*color, 1.0)
    bsdf.inputs["Emission Strength"].default_value = strength
    bsdf.inputs["Roughness"].default_value = 0.2
    return mat


def make_glass_mat(
    name: str = "Mat_Glass",
    tint: tuple[float, float, float] = (0.88, 0.93, 0.96),
    roughness: float = 0.06,
    transmission: float = 0.85,
) -> bpy.types.Material:
    existing = bpy.data.materials.get(name)
    if existing is not None:
        return existing
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*tint, 1.0)
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["IOR"].default_value = 1.5
    if "Transmission Weight" in bsdf.inputs:
        bsdf.inputs["Transmission Weight"].default_value = transmission
    return mat


def box_uv(obj: bpy.types.Object, tile_size: float = 2.0) -> None:
    """Apply clean world-scale box projection UVs (in metres per texture repeat)."""
    data = obj.data
    if not isinstance(data, bpy.types.Mesh) or not data.polygons:
        return
    uv = data.uv_layers.get("UVMap") or data.uv_layers.new(name="UVMap")
    inv_tile = 1.0 / max(tile_size, 1e-4)
    mw = obj.matrix_world
    nmat = mw.to_3x3().inverted().transposed()
    for poly in data.polygons:
        n = nmat @ poly.normal
        ax = max(range(3), key=lambda i: abs(n[i]))
        if ax == 0:  # X-facing wall: U = Y, V = Z
            ui, vi = 1, 2
        elif ax == 1:  # Y-facing wall: U = X, V = Z
            ui, vi = 0, 2
        else:  # Z-facing floor/roof: U = X, V = Y
            ui, vi = 0, 1
        for li in poly.loop_indices:
            co = mw @ data.vertices[data.loops[li].vertex_index].co
            uv.data[li].uv = (co[ui] * inv_tile, co[vi] * inv_tile)


def set_smooth(obj: bpy.types.Object, smooth: bool = True) -> None:
    if isinstance(obj.data, bpy.types.Mesh):
        obj.data.polygons.foreach_set("use_smooth", [smooth] * len(obj.data.polygons))
        obj.data.update()


def add_box(
    name: str,
    center: tuple[float, float, float],
    size: tuple[float, float, float],
    mat: bpy.types.Material,
    col: bpy.types.Collection,
    bevel: float = 0.0,
    tile: float = 2.0,
    rot: tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> bpy.types.Object:
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    if bevel > 0.0:
        bmesh.ops.bevel(
            bm,
            geom=list(bm.edges),
            offset=bevel,
            segments=2,
            affect="EDGES",
            clamp_overlap=True,
        )
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    obj.location = Vector(center)
    obj.rotation_euler = Euler(rot)
    obj.data.materials.append(mat)
    col.objects.link(obj)
    bpy.context.view_layer.update()
    box_uv(obj, tile_size=tile)
    return obj


def add_cylinder(
    name: str,
    center: tuple[float, float, float],
    radius: float,
    depth: float,
    mat: bpy.types.Material,
    col: bpy.types.Collection,
    segs: int = 16,
    rot: tuple[float, float, float] = (0.0, 0.0, 0.0),
    r2: float | None = None,
    tile: float = 1.5,
) -> bpy.types.Object:
    bm = bmesh.new()
    bmesh.ops.create_cone(
        bm,
        cap_ends=True,
        cap_tris=False,
        segments=segs,
        radius1=radius,
        radius2=radius if r2 is None else r2,
        depth=depth,
    )
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    obj.location = Vector(center)
    obj.rotation_euler = Euler(rot)
    obj.data.materials.append(mat)
    col.objects.link(obj)
    set_smooth(obj, True)
    bpy.context.view_layer.update()
    box_uv(obj, tile_size=tile)
    return obj


def build_rickshaw(
    name: str,
    loc: tuple[float, float, float],
    rot_z: float,
    col: bpy.types.Collection,
    headlights_on: bool = False,
) -> bpy.types.Object:
    """Build a sculpted South Asian green-and-yellow auto-rickshaw."""
    parent = bpy.data.objects.new(name, None)
    parent.location = Vector(loc)
    parent.rotation_euler = Euler((0.0, 0.0, rot_z))
    col.objects.link(parent)

    mat_green = make_solid_mat("Mat_Rickshaw_Green", (0.08, 0.27, 0.11), roughness=0.34, coat=0.45)
    mat_yellow = make_solid_mat("Mat_Rickshaw_Yellow", (0.82, 0.56, 0.06), roughness=0.36, coat=0.35)
    mat_canopy = make_solid_mat("Mat_Rickshaw_Canopy", (0.04, 0.04, 0.045), roughness=0.82)
    mat_chrome = make_solid_mat("Mat_Rickshaw_Chrome", (0.76, 0.78, 0.80), roughness=0.18, metallic=0.92)
    mat_rubber = make_solid_mat("Mat_Tire_Rubber", (0.035, 0.035, 0.038), roughness=0.88)
    mat_interior = make_solid_mat("Mat_Rickshaw_Seat", (0.14, 0.09, 0.07), roughness=0.72)
    mat_glass = make_glass_mat("Mat_Windshield", (0.78, 0.86, 0.90), roughness=0.05, transmission=0.75)
    mat_light = (
        make_emissive_mat("Mat_Rickshaw_Headlight_On", (1.0, 0.84, 0.52), strength=32.0)
        if headlights_on
        else make_solid_mat("Mat_Rickshaw_Headlight_Off", (0.85, 0.84, 0.78), roughness=0.15, coat=0.6)
    )
    mat_amber = (
        make_emissive_mat("Mat_Rickshaw_Amber_On", (1.0, 0.52, 0.08), strength=14.0)
        if headlights_on
        else make_solid_mat("Mat_Rickshaw_Amber_Off", (0.75, 0.35, 0.05), roughness=0.25)
    )

    def _link(obj):
        obj.parent = parent
        return obj

    # Rickshaw faces -Y in local space (so rot_z=0 faces camera at -Y)
    # Wheels: 1 front (-Y), 2 rear (+Y)
    for wname, wx, wy in [("FL", 0.0, -0.92), ("RL", -0.56, 0.68), ("RR", 0.56, 0.68)]:
        _link(add_cylinder(f"{name}_Tire_{wname}", (wx, wy, 0.24), 0.24, 0.14, mat_rubber, col, segs=20, rot=(0, math.pi / 2, 0)))
        _link(add_cylinder(f"{name}_Rim_{wname}", (wx, wy, 0.24), 0.13, 0.15, mat_chrome, col, segs=16, rot=(0, math.pi / 2, 0)))

    # Front mudguard
    _link(add_box(f"{name}_Mudguard", (0.0, -0.94, 0.48), (0.24, 0.44, 0.08), mat_green, col, bevel=0.03))
    # Lower chassis & floor
    _link(add_box(f"{name}_Chassis", (0.0, 0.02, 0.32), (1.22, 2.05, 0.12), mat_canopy, col, bevel=0.02))
    # Sculpted front cowl (green lower + yellow upper nose band)
    _link(add_box(f"{name}_NoseLower", (0.0, -0.82, 0.66), (1.16, 0.62, 0.56), mat_green, col, bevel=0.09))
    _link(add_box(f"{name}_NoseBand", (0.0, -0.83, 1.02), (1.14, 0.58, 0.22), mat_yellow, col, bevel=0.05))
    # Side body panels (green) & rear cabin
    _link(add_box(f"{name}_RearBody", (0.0, 0.58, 0.72), (1.26, 0.96, 0.72), mat_green, col, bevel=0.06))
    _link(add_box(f"{name}_RearYellow", (0.0, 0.58, 1.12), (1.24, 0.94, 0.14), mat_yellow, col, bevel=0.03))
    # Front bumper bar
    _link(add_cylinder(f"{name}_Bumper", (0.0, -1.16, 0.42), 0.022, 1.05, mat_chrome, col, segs=10, rot=(0, math.pi / 2, 0)))
    # Windshield frame & glass
    _link(add_box(f"{name}_WFrame", (0.0, -0.78, 1.38), (1.10, 0.08, 0.54), mat_yellow, col, bevel=0.02, rot=(-0.18, 0, 0)))
    _link(add_box(f"{name}_WGlass", (0.0, -0.80, 1.38), (0.98, 0.04, 0.44), mat_glass, col, rot=(-0.18, 0, 0)))
    # Curved canopy roof & pillars
    _link(add_box(f"{name}_Roof", (0.0, 0.08, 1.72), (1.24, 1.88, 0.14), mat_canopy, col, bevel=0.06))
    _link(add_box(f"{name}_RoofRear", (0.0, 0.96, 1.44), (1.22, 0.14, 0.62), mat_canopy, col, bevel=0.04))
    for px, py in [(-0.56, -0.68), (0.56, -0.68), (-0.58, 0.15), (0.58, 0.15), (-0.58, 0.92), (0.58, 0.92)]:
        _link(add_cylinder(f"{name}_Pillar_{px:.1f}_{py:.1f}", (px, py, 1.36), 0.02, 0.68, mat_canopy, col, segs=8))
    # Driver & passenger seats
    _link(add_box(f"{name}_DriverSeat", (0.0, -0.22, 0.68), (0.48, 0.42, 0.24), mat_interior, col, bevel=0.04))
    _link(add_box(f"{name}_PassSeat", (0.0, 0.62, 0.74), (1.08, 0.48, 0.28), mat_interior, col, bevel=0.05))
    # Central round headlight + side indicator lamps
    _link(add_cylinder(f"{name}_HeadlightRim", (0.0, -1.13, 0.80), 0.105, 0.06, mat_chrome, col, segs=16, rot=(math.pi / 2, 0, 0)))
    _link(add_cylinder(f"{name}_HeadlightLens", (0.0, -1.16, 0.80), 0.085, 0.03, mat_light, col, segs=16, rot=(math.pi / 2, 0, 0)))
    for sx in (-0.42, 0.42):
        _link(add_cylinder(f"{name}_Ind_{sx:.1f}", (sx, -1.13, 0.96), 0.045, 0.04, mat_amber, col, segs=12, rot=(math.pi / 2, 0, 0)))
    # Side mirrors
    for sx in (-0.64, 0.64):
        _link(add_box(f"{name}_Mirror_{sx:.1f}", (sx, -0.82, 1.24), (0.06, 0.04, 0.14), mat_canopy, col, bevel=0.01))

    return parent


def build_banyan_tree(
    name: str,
    loc: tuple[float, float, float],
    col: bpy.types.Collection,
    scale: float = 1.0,
    seed: int = 42,
    overhang_dir: tuple[float, float] = (0.7, -0.2),
    leaf_cards: int = 260,
    aerial_roots: bool = True,
) -> tuple[bpy.types.Object, bpy.types.Object]:
    """Build a real 3D multi-branch banyan/peepal tree mesh + layered alpha leaf cards."""
    rng = random.Random(seed)
    mat_bark = make_pbr_mat("Mat_Banyan_Bark", "bark_banyan", uv_scale=(1.2, 1.2), normal_strength=1.15)
    mat_leaf = make_foliage_mat("Mat_Banyan_Foliage")

    bm_wood = bmesh.new()
    bm_leaf = bmesh.new()
    uv_leaf = bm_leaf.loops.layers.uv.new("UVMap")

    def add_tube(pts: list[Vector], radii: list[float], segs: int = 8):
        rings = []
        for idx, (pt, rad) in enumerate(zip(pts, radii)):
            if idx < len(pts) - 1:
                tangent = (pts[idx + 1] - pt).normalized()
            else:
                tangent = (pt - pts[idx - 1]).normalized()
            up = Vector((0, 0, 1)) if abs(tangent.z) < 0.92 else Vector((1, 0, 0))
            side1 = tangent.cross(up).normalized()
            side2 = tangent.cross(side1).normalized()
            ring = []
            for s in range(segs):
                ang = 2.0 * math.pi * s / segs
                jitter = 1.0 + 0.10 * math.sin(ang * 3.0 + idx)
                v = bm_wood.verts.new(pt + (side1 * math.cos(ang) + side2 * math.sin(ang)) * rad * jitter)
                ring.append(v)
            rings.append(ring)
        for r0, r1 in zip(rings, rings[1:]):
            for s in range(segs):
                sn = (s + 1) % segs
                try:
                    bm_wood.faces.new((r0[s], r0[sn], r1[sn], r1[s]))
                except ValueError:
                    pass

    def add_leaf_cluster(center: Vector, card_size: float):
        # 2 crossed curved cards per cluster for rich 3D volume from every angle
        for _ in range(2):
            rx = rng.uniform(-0.85, 0.85)
            ry = rng.uniform(-0.85, 0.85)
            rz = rng.uniform(0.0, math.tau)
            rot_m = Euler((rx, ry, rz)).to_matrix()
            hs = card_size * rng.uniform(0.75, 1.30) * 0.5
            corners = [
                Vector((-hs, -hs, 0.0)),
                Vector((hs, -hs, 0.0)),
                Vector((hs, hs, 0.0)),
                Vector((-hs, hs, 0.0)),
            ]
            # Slight dome bend
            verts = [bm_leaf.verts.new(center + rot_m @ c) for c in corners]
            try:
                f = bm_leaf.faces.new(verts)
                uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                for loop, uv_co in zip(f.loops, uvs):
                    loop[uv_leaf].uv = uv_co
            except ValueError:
                pass

    # Gnarled multi-fluted main trunk
    trunk_h = 4.6 * scale
    ox, oy = overhang_dir
    trunk_pts = [
        Vector((0.0, 0.0, -0.2)),
        Vector((ox * 0.15 * scale, oy * 0.15 * scale, trunk_h * 0.35)),
        Vector((ox * 0.45 * scale, oy * 0.30 * scale, trunk_h * 0.72)),
        Vector((ox * 0.75 * scale, oy * 0.45 * scale, trunk_h)),
    ]
    trunk_rads = [0.95 * scale, 0.76 * scale, 0.65 * scale, 0.56 * scale]
    add_tube(trunk_pts, trunk_rads, segs=12)

    # Fluted buttress roots / aerial roots descending to ground
    if aerial_roots:
        for i in range(9):
            ang = i * (math.tau / 9.0) + rng.uniform(-0.2, 0.2)
            start_h = rng.uniform(2.2, 4.4) * scale
            r_off = rng.uniform(0.4, 1.3) * scale
            p_top = Vector((ox * 0.4 * scale + math.cos(ang) * r_off * 0.7,
                            oy * 0.3 * scale + math.sin(ang) * r_off * 0.7, start_h))
            p_mid = Vector((math.cos(ang) * r_off, math.sin(ang) * r_off, start_h * 0.45))
            p_bot = Vector((math.cos(ang) * r_off * 1.15, math.sin(ang) * r_off * 1.15, -0.1))
            rad = rng.uniform(0.06, 0.16) * scale
            add_tube([p_bot, p_mid, p_top], [rad * 1.3, rad, rad * 0.7], segs=6)

    # Major sprawling primary limbs + secondary twigs + foliage tips
    canopy_centers: list[Vector] = []
    n_limbs = 8
    for i in range(n_limbs):
        # Bias several limbs strongly across the street along overhang_dir
        if i < 4:
            ang = math.atan2(oy, ox) + rng.uniform(-0.85, 0.85)
            reach = rng.uniform(5.5, 9.2) * scale
            lift = rng.uniform(3.2, 6.4) * scale
        else:
            ang = math.tau * (i / n_limbs) + rng.uniform(-0.35, 0.35)
            reach = rng.uniform(3.8, 6.8) * scale
            lift = rng.uniform(3.5, 7.2) * scale

        p0 = trunk_pts[-1] + Vector((rng.uniform(-0.2, 0.2), rng.uniform(-0.2, 0.2), -0.3 * scale))
        p1 = p0 + Vector((math.cos(ang) * reach * 0.38, math.sin(ang) * reach * 0.38, lift * 0.55))
        p2 = p0 + Vector((math.cos(ang) * reach * 0.76, math.sin(ang) * reach * 0.76, lift * 0.90))
        p3 = p0 + Vector((math.cos(ang) * reach, math.sin(ang) * reach, lift))
        r0 = rng.uniform(0.28, 0.42) * scale
        add_tube([p0, p1, p2, p3], [r0, r0 * 0.74, r0 * 0.48, r0 * 0.24], segs=8)
        canopy_centers.extend([p2, p3])

        # Short natural aerial roots near trunk (staying close to trunk, not blocking road)
        if aerial_roots and i < 2:
            ar_top = p0.lerp(p1, rng.uniform(0.35, 0.70))
            ar_bot = Vector((ar_top.x + rng.uniform(-0.15, 0.15), ar_top.y + rng.uniform(-0.15, 0.15), rng.uniform(2.6, 3.8) * scale))
            add_tube([ar_bot, ar_top], [0.025 * scale, 0.045 * scale], segs=5)

        # Secondary branches
        for s in range(3):
            base = p1.lerp(p3, rng.uniform(0.30, 0.92))
            sang = ang + rng.uniform(-1.05, 1.05)
            sreach = rng.uniform(1.8, 3.8) * scale
            slift = rng.uniform(0.6, 2.4) * scale
            sp1 = base + Vector((math.cos(sang) * sreach * 0.55, math.sin(sang) * sreach * 0.55, slift * 0.6))
            sp2 = base + Vector((math.cos(sang) * sreach, math.sin(sang) * sreach, slift))
            add_tube([base, sp1, sp2], [r0 * 0.36, r0 * 0.20, r0 * 0.09], segs=6)
            canopy_centers.extend([sp1, sp2])

    # Populate dense layered leaf clusters around all canopy nodes
    for _ in range(leaf_cards):
        node = rng.choice(canopy_centers)
        offset = Vector((
            rng.gauss(0.0, 1.35 * scale),
            rng.gauss(0.0, 1.35 * scale),
            rng.gauss(0.35 * scale, 0.90 * scale),
        ))
        add_leaf_cluster(node + offset, card_size=rng.uniform(1.55, 2.45) * scale)

    mesh_wood = bpy.data.meshes.new(f"{name}_Trunk")
    bm_wood.to_mesh(mesh_wood)
    bm_wood.free()
    obj_wood = bpy.data.objects.new(f"{name}_Trunk", mesh_wood)
    obj_wood.location = Vector(loc)
    obj_wood.data.materials.append(mat_bark)
    col.objects.link(obj_wood)
    set_smooth(obj_wood, True)
    bpy.context.view_layer.update()
    box_uv(obj_wood, tile_size=1.4)

    mesh_leaf = bpy.data.meshes.new(f"{name}_Canopy")
    bm_leaf.to_mesh(mesh_leaf)
    bm_leaf.free()
    obj_leaf = bpy.data.objects.new(f"{name}_Canopy", mesh_leaf)
    obj_leaf.location = Vector(loc)
    obj_leaf.data.materials.append(mat_leaf)
    col.objects.link(obj_leaf)

    return obj_wood, obj_leaf


def append_hero_character(
    col: bpy.types.Collection,
    name_prefix: str = "Hero",
    loc: tuple[float, float, float] = (0.0, 0.0, 0.0),
    rot_z: float = 0.0,
    blend_path: Path = HERO_BLEND,
) -> tuple[bpy.types.Object, list[bpy.types.Object]]:
    """Append the merged PR #26 hero character (CHARACTER collection) into col."""
    before = set(bpy.data.objects)
    with bpy.data.libraries.load(str(blend_path), link=False) as (data_from, data_to):
        if "CHARACTER" in data_from.collections:
            data_to.collections = ["CHARACTER"]
        else:
            raise RuntimeError(f"CHARACTER collection missing in {blend_path}")

    appended_col = data_to.collections[0]
    new_objs = [o for o in appended_col.all_objects if o not in before]
    arm = next(o for o in new_objs if o.type == "ARMATURE")
    arm.name = f"{name_prefix}_Rig"
    arm.location = Vector(loc)
    arm.rotation_euler = Euler((0.0, 0.0, rot_z))

    meshes = []
    for obj in new_objs:
        # Move into target collection
        for c in list(obj.users_collection):
            c.objects.unlink(obj)
        col.objects.link(obj)
        if obj != arm:
            obj.name = f"{name_prefix}_{obj.name}"
            if obj.type == "MESH":
                meshes.append(obj)

    # Remove empty temporary collections
    for child in list(appended_col.children):
        bpy.data.collections.remove(child)
    bpy.data.collections.remove(appended_col)
    bpy.context.view_layer.update()
    return arm, meshes


def pose_bone(arm: bpy.types.Object, bone_name: str, deg_xyz: tuple[float, float, float]) -> None:
    pb = arm.pose.bones.get(bone_name)
    if pb is None:
        return
    pb.rotation_mode = "XYZ"
    pb.rotation_euler = Euler(tuple(math.radians(a) for a in deg_xyz), "XYZ")


def pose_bone_armature_axis(
    arm: bpy.types.Object,
    bone_name: str,
    axis_armature: tuple[float, float, float],
    deg: float,
    reset: bool = False,
) -> None:
    """Rotate a pose bone around an armature-space axis, independent of bone roll."""
    pb = arm.pose.bones.get(bone_name)
    if pb is None:
        return
    pb.rotation_mode = "QUATERNION"
    if reset:
        pb.rotation_quaternion = Quaternion((1.0, 0.0, 0.0, 0.0))
    rest_rot = pb.bone.matrix_local.to_3x3()
    local_axis = rest_rot.inverted() @ Vector(axis_armature).normalized()
    q = Quaternion(local_axis, math.radians(deg))
    pb.rotation_quaternion = pb.rotation_quaternion @ q


def optimize_images_for_web_glb(max_dim: int = 768) -> None:
    """Deduplicate .001 appended images and cap image dimensions for lightweight browser GLBs."""
    # Deduplicate images sharing the same base name (e.g. Citizen_Skin_Albedo.png.001 -> .png)
    for img in list(bpy.data.images):
        base = img.name.rsplit(".", 1)[0] if img.name[-4:-3] == "." and img.name[-3:].isdigit() else None
        if base and base in bpy.data.images and bpy.data.images[base] is not img:
            img.user_remap(bpy.data.images[base])
            bpy.data.images.remove(img)
    # Cap oversized embedded textures (e.g. 2048px character maps) to max_dim for fast web loading
    for img in bpy.data.images:
        if img.size[0] > max_dim or img.size[1] > max_dim:
            scale = max_dim / max(img.size[0], img.size[1])
            nw = max(64, int(img.size[0] * scale))
            nh = max(64, int(img.size[1] * scale))
            img.scale(nw, nh)
            img.pack()


def bake_posed_meshes(
    arm: bpy.types.Object,
    meshes: list[bpy.types.Object],
    decimate_ratio: float = 1.0,
) -> list[bpy.types.Object]:
    """Apply armature pose to meshes (optional decimation) for lightweight static GLB export."""
    bpy.context.view_layer.update()
    depsgraph = bpy.context.evaluated_depsgraph_get()
    baked = []
    for obj in meshes:
        eval_obj = obj.evaluated_get(depsgraph)
        new_mesh = bpy.data.meshes.new_from_object(eval_obj, depsgraph=depsgraph)
        obj.modifiers.clear()
        obj.parent = None
        obj.matrix_world = eval_obj.matrix_world.copy()
        old_data = obj.data
        obj.data = new_mesh
        if old_data.users == 0:
            bpy.data.meshes.remove(old_data)
        if 0.05 < decimate_ratio < 0.99 and len(obj.data.polygons) > 300:
            mod = obj.modifiers.new("Decimate", "DECIMATE")
            mod.ratio = decimate_ratio
            bpy.context.view_layer.objects.active = obj
            bpy.ops.object.modifier_apply(modifier=mod.name)
        baked.append(obj)
    bpy.data.objects.remove(arm, do_unlink=True)
    return baked
