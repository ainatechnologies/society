"""Build, render, and export the photoreal Nahrabad Canal Lane hero street (Golden Hour).

Usage:
    blender -b --python-exit-code 1 -P tools/blender/build_canal_lane.py -- \
        --samples 64 --width 1344 --height 756
"""

from __future__ import annotations

import argparse
import math
import os
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pbr_materials import (  # noqa: E402
    REPO_ROOT,
    add_box,
    add_cylinder,
    append_hero_character,
    bake_posed_meshes,
    box_uv,
    build_banyan_tree,
    build_rickshaw,
    make_emissive_mat,
    make_foliage_mat,
    make_glass_mat,
    make_pbr_mat,
    make_solid_mat,
    optimize_images_for_web_glb,
    pose_bone,
    pose_bone_armature_axis,
    set_smooth,
)

OUT_DIR = REPO_ROOT / "assets" / "blender"
DEFAULT_OWNER_CHARS_DIR = Path(
    os.environ.get("SOCIETY_OWNER_CHARS_DIR", str(REPO_ROOT / "assets" / "exports" / "characters"))
)


def new_collection(name: str) -> bpy.types.Collection:
    col = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(col)
    return col


def add_torus_tire(
    name: str,
    loc: tuple[float, float, float],
    rot: tuple[float, float, float],
    mat: bpy.types.Material,
    col: bpy.types.Collection,
    major_r: float = 0.30,
    minor_r: float = 0.11,
) -> bpy.types.Object:
    bpy.ops.mesh.primitive_torus_add(
        major_segments=24,
        minor_segments=12,
        major_radius=major_r,
        minor_radius=minor_r,
        location=loc,
        rotation=rot,
    )
    obj = bpy.context.active_object
    obj.name = name
    for c in list(obj.users_collection):
        c.objects.unlink(obj)
    col.objects.link(obj)
    obj.data.materials.append(mat)
    set_smooth(obj, True)
    return obj


def add_catenary_wire(
    name: str,
    p0: tuple[float, float, float],
    p1: tuple[float, float, float],
    sag: float,
    radius: float,
    mat: bpy.types.Material,
    col: bpy.types.Collection,
    segs: int = 16,
) -> bpy.types.Object:
    v0, v1 = Vector(p0), Vector(p1)
    curve = bpy.data.curves.new(name, type="CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = radius
    curve.bevel_resolution = 2
    spline = curve.splines.new("POLY")
    spline.points.add(segs)
    for i in range(segs + 1):
        t = i / segs
        p = v0.lerp(v1, t)
        p.z -= sag * 4.0 * t * (1.0 - t)
        spline.points[i].co = (p.x, p.y, p.z, 1.0)
    obj = bpy.data.objects.new(name, curve)
    obj.data.materials.append(mat)
    col.objects.link(obj)
    return obj


def build_arch_spandrel(
    name: str,
    center_x: float,
    y_start: float,
    bay_width: float,
    arch_z_spring: float,
    arch_z_top: float,
    thickness: float,
    mat: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Create a 3D semicircular stone arch spandrel along the Y axis (facing -X)."""
    r = bay_width * 0.42
    ym = y_start + bay_width * 0.5
    segs = 18
    bm = bmesh.new()
    # Front and back half-rings + top bar
    outer_pts = []
    inner_pts = []
    for i in range(segs + 1):
        ang = math.pi * (i / segs)
        py = ym - math.cos(ang) * r
        pz = arch_z_spring + math.sin(ang) * r
        inner_pts.append((py, pz))
        # Outer boundary projected up to arch_z_top or bay edges
        oy = y_start + bay_width * (i / segs)
        outer_pts.append((oy, arch_z_top))

    # Build quad strip on -X face and extrude along +X by thickness
    verts_inner = [bm.verts.new((center_x - thickness * 0.5, py, pz)) for py, pz in inner_pts]
    verts_outer = [bm.verts.new((center_x - thickness * 0.5, oy, oz)) for oy, oz in outer_pts]
    # Add lower corner triangles/quads to meet pier spring line cleanly
    faces = []
    for i in range(segs):
        try:
            f = bm.faces.new((verts_inner[i], verts_inner[i + 1], verts_outer[i + 1], verts_outer[i]))
            faces.append(f)
        except ValueError:
            pass
    # Side fillers from y_start to ym - r and ym + r to y_start + bay_width
    v_bl = bm.verts.new((center_x - thickness * 0.5, y_start, arch_z_spring))
    v_br = bm.verts.new((center_x - thickness * 0.5, y_start + bay_width, arch_z_spring))
    try:
        faces.append(bm.faces.new((v_bl, verts_inner[0], verts_outer[0])))
        faces.append(bm.faces.new((verts_inner[-1], v_br, verts_outer[-1])))
    except ValueError:
        pass

    res = bmesh.ops.extrude_face_region(bm, geom=faces)
    ext_verts = [g for g in res["geom"] if isinstance(g, bmesh.types.BMVert)]
    bmesh.ops.translate(bm, vec=Vector((thickness, 0.0, 0.0)), verts=ext_verts)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    obj.data.materials.append(mat)
    col.objects.link(obj)
    bpy.context.view_layer.update()
    box_uv(obj, tile_size=2.4)
    return obj


def build_compact_car(
    name: str,
    loc: tuple[float, float, float],
    rot_z: float,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Build a smoothly bevelled South Asian compact white hatchback (Mehran/Alto style)."""
    parent = bpy.data.objects.new(name, None)
    parent.location = Vector(loc)
    parent.rotation_euler = Euler((0.0, 0.0, rot_z))
    col.objects.link(parent)

    mat_white = make_solid_mat("Mat_Car_White", (0.86, 0.85, 0.82), roughness=0.22, coat=0.75)
    mat_bumper = make_solid_mat("Mat_Car_Bumper", (0.14, 0.14, 0.15), roughness=0.58)
    mat_glass = make_glass_mat("Mat_Car_Glass", (0.20, 0.25, 0.28), roughness=0.05, transmission=0.55)
    mat_rubber = make_solid_mat("Mat_Tire_Rubber", (0.035, 0.035, 0.038), roughness=0.88)
    mat_rim = make_solid_mat("Mat_Car_Rim", (0.72, 0.74, 0.76), roughness=0.25, metallic=0.85)
    mat_lamp = make_solid_mat("Mat_Car_Headlight", (0.92, 0.90, 0.84), roughness=0.12, coat=0.7)

    def _p(o):
        o.parent = parent
        return o

    # Lower body (faces -Y)
    _p(add_box(f"{name}_LowerBody", (0.0, 0.0, 0.56), (1.46, 3.30, 0.54), mat_white, col, bevel=0.09))
    # Hood slope
    _p(add_box(f"{name}_Hood", (0.0, -1.06, 0.81), (1.40, 1.05, 0.16), mat_white, col, bevel=0.06, rot=(0.08, 0, 0)))
    # Cabin greenhouse
    _p(add_box(f"{name}_Cabin", (0.0, 0.34, 1.08), (1.30, 1.72, 0.52), mat_white, col, bevel=0.08))
    # Windshield & rear/side windows
    _p(add_box(f"{name}_Windshield", (0.0, -0.46, 1.06), (1.18, 0.08, 0.44), mat_glass, col, bevel=0.02, rot=(-0.48, 0, 0)))
    _p(add_box(f"{name}_SideGlass", (0.0, 0.36, 1.08), (1.33, 1.44, 0.36), mat_glass, col, bevel=0.02))
    # Front & rear bumpers + grille
    _p(add_box(f"{name}_FrontBumper", (0.0, -1.66, 0.36), (1.48, 0.16, 0.20), mat_bumper, col, bevel=0.04))
    _p(add_box(f"{name}_RearBumper", (0.0, 1.66, 0.36), (1.48, 0.16, 0.20), mat_bumper, col, bevel=0.04))
    _p(add_box(f"{name}_Grille", (0.0, -1.65, 0.60), (0.76, 0.06, 0.16), mat_bumper, col, bevel=0.01))
    # Headlights
    for sx in (-0.54, 0.54):
        _p(add_box(f"{name}_Headlight_{sx:.1f}", (sx, -1.65, 0.62), (0.26, 0.06, 0.16), mat_lamp, col, bevel=0.02))
        _p(add_box(f"{name}_Mirror_{sx:.1f}", (sx * 1.40, -0.42, 0.90), (0.12, 0.08, 0.08), mat_bumper, col, bevel=0.02))
    # 4 Wheels
    for wx in (-0.72, 0.72):
        for wy in (-1.04, 1.02):
            _p(add_cylinder(f"{name}_Wheel_{wx:.1f}_{wy:.1f}", (wx, wy, 0.28), 0.28, 0.17, mat_rubber, col, segs=20, rot=(0, math.pi / 2, 0)))
            _p(add_cylinder(f"{name}_Rim_{wx:.1f}_{wy:.1f}", (wx, wy, 0.28), 0.16, 0.18, mat_rim, col, segs=16, rot=(0, math.pi / 2, 0)))
    return parent


def build_motorcycle(
    name: str,
    loc: tuple[float, float, float],
    rot_z: float,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    parent = bpy.data.objects.new(name, None)
    parent.location = Vector(loc)
    parent.rotation_euler = Euler((0.0, 0.0, rot_z))
    col.objects.link(parent)
    mat_dark = make_solid_mat("Mat_Moto_Dark", (0.06, 0.06, 0.07), roughness=0.45, metallic=0.35)
    mat_tank = make_solid_mat("Mat_Moto_Red", (0.48, 0.06, 0.05), roughness=0.28, coat=0.6)
    mat_chrome = make_solid_mat("Mat_Rickshaw_Chrome", (0.76, 0.78, 0.80), roughness=0.18, metallic=0.92)
    mat_rubber = make_solid_mat("Mat_Tire_Rubber", (0.035, 0.035, 0.038), roughness=0.88)

    def _p(o):
        o.parent = parent
        return o

    for wy in (-0.64, 0.62):
        _p(add_cylinder(f"{name}_W_{wy:.1f}", (0.0, wy, 0.30), 0.30, 0.10, mat_rubber, col, segs=18, rot=(0, math.pi / 2, 0)))
        _p(add_cylinder(f"{name}_R_{wy:.1f}", (0.0, wy, 0.30), 0.18, 0.11, mat_chrome, col, segs=14, rot=(0, math.pi / 2, 0)))
    _p(add_box(f"{name}_Frame", (0.0, 0.0, 0.54), (0.24, 1.10, 0.34), mat_dark, col, bevel=0.04))
    _p(add_box(f"{name}_Tank", (0.0, -0.18, 0.78), (0.30, 0.46, 0.22), mat_tank, col, bevel=0.06))
    _p(add_box(f"{name}_Seat", (0.0, 0.34, 0.74), (0.26, 0.62, 0.12), mat_dark, col, bevel=0.04))
    _p(add_cylinder(f"{name}_Fork", (0.0, -0.52, 0.68), 0.03, 0.72, mat_chrome, col, segs=10, rot=(-0.28, 0, 0)))
    _p(add_cylinder(f"{name}_Bar", (0.0, -0.44, 0.96), 0.018, 0.66, mat_chrome, col, segs=8, rot=(0, math.pi / 2, 0)))
    return parent


def build_street_road_and_curbs(col: bpy.types.Collection, col_proxy: bpy.types.Collection) -> None:
    mat_asphalt = make_pbr_mat("Mat_Road_Asphalt", "asphalt_worn", uv_scale=(1.0, 1.0), normal_strength=0.95)
    mat_patch = make_pbr_mat("Mat_Road_Patch", "asphalt_worn", uv_scale=(1.2, 1.2), tint=(0.68, 0.66, 0.64), normal_strength=0.7)
    mat_sidewalk = make_pbr_mat("Mat_Sidewalk_Stone", "sidewalk_stone", uv_scale=(1.0, 1.0), normal_strength=1.0)
    mat_paint_w = make_solid_mat("Mat_Road_Paint_White", (0.78, 0.76, 0.70), roughness=0.88)
    mat_paint_y = make_solid_mat("Mat_Road_Paint_Yellow", (0.76, 0.56, 0.16), roughness=0.85)
    mat_curb_y = make_solid_mat("Mat_Curb_Yellow", (0.74, 0.54, 0.14), roughness=0.82)
    mat_curb_b = make_solid_mat("Mat_Curb_Black", (0.11, 0.11, 0.11), roughness=0.86)

    # Continuous asphalt road from Y=-18 to Y=110, width 8.4m (X=-4.2..+4.2)
    add_box("Road_Asphalt_Main", (0.0, 46.0, -0.05), (8.6, 128.0, 0.10), mat_asphalt, col, tile=3.6)
    add_box("collision_road_main", (0.0, 46.0, -0.05), (8.6, 128.0, 0.10), mat_asphalt, col_proxy)

    # Subtle repaired dark tar patches on road
    for idx, (px, py, sx, sy) in enumerate([
        (-1.4, 3.5, 2.2, 3.8),
        (1.6, 8.2, 1.9, 2.6),
        (-0.4, 17.0, 2.6, 4.2),
        (1.2, 29.0, 2.1, 3.4),
    ]):
        add_box(f"Road_Patch_{idx}", (px, py, 0.004), (sx, sy, 0.008), mat_patch, col, tile=2.5)

    # Dashed center white lane markings
    for i in range(22):
        add_box(f"Road_Dash_{i:02d}", (0.15, -8.0 + i * 5.2, 0.006), (0.13, 2.3, 0.008), mat_paint_w, col)

    # Faded yellow roadside edge lines
    for side, sx in [("L", -3.75), ("R", 3.75)]:
        add_box(f"Road_EdgeLine_{side}", (sx, 46.0, 0.006), (0.12, 120.0, 0.008), mat_paint_y, col)

    # Left & right stone-paved sidewalks (raised 0.16m)
    add_box("Sidewalk_Left", (-6.2, 46.0, 0.08), (4.0, 128.0, 0.16), mat_sidewalk, col, tile=2.2)
    add_box("Sidewalk_Right", (6.2, 46.0, 0.08), (4.0, 128.0, 0.16), mat_sidewalk, col, tile=2.2)
    add_box("collision_sidewalk_left", (-6.2, 46.0, 0.08), (4.0, 128.0, 0.16), mat_sidewalk, col_proxy)
    add_box("collision_sidewalk_right", (6.2, 46.0, 0.08), (4.0, 128.0, 0.16), mat_sidewalk, col_proxy)

    # Alternating black-and-yellow concrete curb blocks (signature South Asian street detail)
    for side, cx in [("L", -4.22), ("R", 4.22)]:
        for i in range(68):
            cy = -12.0 + i * 1.15
            m = mat_curb_y if i % 2 == 0 else mat_curb_b
            add_box(f"Curb_{side}_{i:02d}", (cx, cy, 0.09), (0.22, 1.12, 0.18), m, col, bevel=0.02)


def build_left_hero_block(col: bpy.types.Collection, col_proxy: bpy.types.Collection) -> None:
    """Left foreground: Auto/Tyre Workshop + 2-story Kiln-Brick/Plaster Building + Jharokha + Open Chai Khana."""
    mat_brick = make_pbr_mat("Mat_Brick_Aged", "brick_aged", uv_scale=(1.0, 1.0), normal_strength=1.15)
    mat_plaster = make_pbr_mat("Mat_Plaster_Peeling", "plaster_peeling", uv_scale=(1.0, 1.0), normal_strength=0.95)
    mat_cafe_wall = make_pbr_mat("Mat_Cafe_Interior_Wall", "plaster_cafe_dusk", uv_scale=(1.0, 1.0), tint=(0.82, 0.78, 0.72))
    mat_wood_carved = make_pbr_mat("Mat_Wood_Dark_Carved", "wood_dark_carved", uv_scale=(1.0, 1.0), normal_strength=1.15)
    mat_wood_table = make_pbr_mat("Mat_Wood_Table_Aged", "wood_table_aged", uv_scale=(1.0, 1.0), normal_strength=0.9)
    mat_shutter = make_pbr_mat("Mat_Metal_Shutter", "metal_shutter", uv_scale=(1.0, 1.0), metallic=0.35, normal_strength=1.0)
    mat_concrete = make_pbr_mat("Mat_Concrete_Worn", "sidewalk_stone", uv_scale=(1.0, 1.0), tint=(0.62, 0.60, 0.58))
    mat_dark_int = make_solid_mat("Mat_Interior_Dark", (0.05, 0.05, 0.055), roughness=0.9)
    mat_steel = make_solid_mat("Mat_Samovar_Steel", (0.80, 0.82, 0.84), roughness=0.18, metallic=0.94)
    mat_red_tool = make_solid_mat("Mat_ToolChest_Red", (0.55, 0.08, 0.06), roughness=0.40, metallic=0.25)
    mat_rubber = make_solid_mat("Mat_Tire_Rubber", (0.035, 0.035, 0.038), roughness=0.88)
    mat_iron = make_solid_mat("Mat_Wrought_Iron", (0.07, 0.07, 0.08), roughness=0.52, metallic=0.75)
    mat_lamp_glow = make_emissive_mat("Mat_Pendant_Warm", (1.0, 0.72, 0.30), strength=24.0)
    mat_fluor = make_emissive_mat("Mat_Workshop_Fluor", (0.85, 0.96, 0.94), strength=14.0)
    mat_cup = make_solid_mat("Mat_Chai_Cup", (0.76, 0.66, 0.52), roughness=0.38)
    mat_ivy = make_foliage_mat("Mat_Ivy_Vine", tint=(0.75, 0.84, 0.68))

    # --- 1. AUTO & TYRE REPAIR WORKSHOP (Y = -7.5 to +2.0, X = -8.0 to -12.8) ---
    # Deep recessed garage bay shell + matching collision proxies (back/side walls + walkable floor)
    add_box("Workshop_BackWall", (-12.5, -2.75, 1.9), (0.35, 9.5, 3.8), mat_dark_int, col)
    add_box("Workshop_SideWall_S", (-10.2, -7.4, 1.9), (4.8, 0.35, 3.8), mat_concrete, col)
    add_box("Workshop_SideWall_N", (-10.2, 2.0, 1.9), (4.8, 0.40, 3.8), mat_brick, col, tile=2.4)
    add_box("Workshop_Floor", (-10.2, -2.75, 0.14), (4.8, 9.5, 0.12), mat_concrete, col, tile=2.5)
    add_box("collision_workshop_backwall", (-12.5, -2.75, 1.9), (0.35, 9.5, 3.8), mat_dark_int, col_proxy)
    add_box("collision_workshop_sidewall_s", (-10.2, -7.4, 1.9), (4.8, 0.35, 3.8), mat_concrete, col_proxy)
    add_box("collision_workshop_sidewall_n", (-10.2, 2.0, 1.9), (4.8, 0.40, 3.8), mat_brick, col_proxy)
    add_box("collision_workshop_floor", (-10.2, -2.75, 0.14), (4.8, 9.5, 0.12), mat_concrete, col_proxy)
    add_box("Workshop_Overhang", (-8.0, -2.75, 3.65), (2.2, 9.8, 0.28), mat_concrete, col, bevel=0.03, tile=2.0)
    # Rolled corrugated shutter at top of opening
    add_box("Workshop_Shutter_Top", (-8.15, -2.75, 3.22), (0.28, 8.8, 0.58), mat_shutter, col, tile=1.6)
    # Steel divider post
    add_box("Workshop_Post", (-8.05, -2.6, 1.80), (0.18, 0.18, 3.4), mat_iron, col)
    # Overhead fluorescent tube inside workshop
    add_box("Workshop_FluorTube", (-9.4, -1.6, 2.95), (0.08, 1.45, 0.06), mat_fluor, col)
    # Red tool chest + wall shelves
    add_box("Workshop_ToolChest", (-9.2, 0.8, 0.66), (0.65, 1.15, 0.98), mat_red_tool, col, bevel=0.02)
    add_box("Workshop_Shelf", (-10.8, -0.5, 1.65), (0.45, 3.2, 0.08), mat_wood_table, col)
    # Car front on hydraulic lift inside bay
    add_box("Workshop_CarBody", (-9.8, -4.4, 1.72), (2.2, 1.55, 0.72), make_solid_mat("Mat_Garage_Car", (0.52, 0.54, 0.55), roughness=0.35, coat=0.5), col, bevel=0.08)
    add_box("Workshop_LiftPost", (-9.8, -4.4, 0.85), (0.24, 0.24, 1.55), mat_iron, col)
    # Iconic tyre stacks on the foreground sidewalk (shifted into foreground left view!)
    for tz in (0.27, 0.49, 0.71, 0.93):
        add_torus_tire(f"Tyre_StackA_{tz:.2f}", (-6.65, -4.6, tz), (0.0, 0.0, 0.0), mat_rubber, col, 0.30, 0.11)
    for tz in (0.27, 0.49, 0.71):
        add_torus_tire(f"Tyre_StackB_{tz:.2f}", (-6.20, -2.9, tz), (0.0, 0.0, 0.0), mat_rubber, col, 0.29, 0.105)
    add_torus_tire("Tyre_Leaning", (-6.05, -4.25, 0.52), (1.35, 0.25, 0.45), mat_rubber, col, 0.32, 0.115)
    add_torus_tire("Tyre_Flat", (-6.85, -3.4, 0.26), (0.0, 0.0, 0.0), mat_rubber, col, 0.28, 0.10)

    # --- 2. UPPER STORY KILN-BRICK & PEELING PLASTER FACADE (Y = -7.5 to +13.0, Z = 3.65 to 8.4) ---
    # Left brick bay above workshop (Y = -7.5 to +3.4)
    add_box("LeftHero_UpperBrick", (-8.35, -2.0, 5.95), (0.70, 10.9, 4.6), mat_brick, col, bevel=0.02, tile=2.6)
    add_box("LeftHero_BrickParapet", (-8.15, -2.0, 8.55), (0.45, 11.1, 0.75), mat_brick, col, bevel=0.02, tile=2.2)
    add_box("LeftHero_BrickCornice", (-7.92, -2.0, 8.15), (0.55, 11.2, 0.22), mat_brick, col, bevel=0.02, tile=2.0)

    # Right ochre plaster bay above Canal Cafe (Y = +3.4 to +13.2)
    add_box("LeftHero_UpperPlaster", (-8.35, 8.3, 5.95), (0.70, 9.8, 4.6), mat_plaster, col, bevel=0.02, tile=3.0)
    add_box("LeftHero_PlasterParapet", (-8.15, 8.3, 8.55), (0.45, 9.9, 0.75), mat_brick, col, bevel=0.02, tile=2.0)
    add_box("LeftHero_PlasterCornice", (-7.92, 8.3, 8.15), (0.55, 10.0, 0.22), mat_plaster, col, bevel=0.02, tile=2.2)
    # Backing mass & upper-story collision (ground-floor workshop & café have individual wall/floor proxies)
    add_box("LeftHero_Massing", (-11.2, 2.8, 6.05), (5.2, 20.6, 4.7), mat_brick, col, tile=3.0)
    add_box("collision_left_hero_upper", (-10.6, 2.8, 6.05), (5.2, 20.6, 4.7), mat_brick, col_proxy)

    # Recessed upper shuttered windows (3 windows along brick & plaster facade)
    for idx, wy in enumerate([-4.6, -1.0, 4.4]):
        add_box(f"UpperWin_Recess_{idx}", (-8.02, wy, 5.75), (0.28, 1.28, 1.75), mat_dark_int, col)
        add_box(f"UpperWin_FrameL_{idx}", (-7.94, wy - 0.64, 5.75), (0.18, 0.10, 1.85), mat_wood_carved, col, tile=1.2)
        add_box(f"UpperWin_FrameR_{idx}", (-7.94, wy + 0.64, 5.75), (0.18, 0.10, 1.85), mat_wood_carved, col, tile=1.2)
        add_box(f"UpperWin_Lintel_{idx}", (-7.90, wy, 6.68), (0.26, 1.48, 0.18), mat_brick, col, bevel=0.02)
        add_box(f"UpperWin_Sill_{idx}", (-7.88, wy, 4.84), (0.30, 1.44, 0.12), mat_concrete, col, bevel=0.02)
        # Wooden shutters
        add_box(f"UpperWin_ShutterL_{idx}", (-7.98, wy - 0.30, 5.75), (0.06, 0.56, 1.66), mat_wood_table, col, tile=1.4)
        add_box(f"UpperWin_ShutterR_{idx}", (-7.98, wy + 0.30, 5.75), (0.06, 0.56, 1.66), mat_wood_table, col, tile=1.4)

    # --- HERO CARVED DARK-WOOD JHAROKHA (PROJECTING BAY BALCONY) at Y = 6.2..11.2, Z = 4.0..7.3 ---
    jy, jw = 8.7, 4.4
    # Carved corbel brackets underneath
    for by in (jy - 1.8, jy - 0.6, jy + 0.6, jy + 1.8):
        add_box(f"Jharokha_Bracket_{by:.1f}", (-7.45, by, 4.05), (1.05, 0.18, 0.38), mat_wood_carved, col, bevel=0.02, tile=1.2)
    # Balcony floor & carved lattice parapet
    add_box("Jharokha_Floor", (-7.35, jy, 4.30), (1.30, jw, 0.18), mat_wood_carved, col, bevel=0.02, tile=1.4)
    add_box("Jharokha_RailingFront", (-6.74, jy, 4.82), (0.10, jw, 0.88), mat_wood_carved, col, bevel=0.015, tile=1.1)
    add_box("Jharokha_RailingS", (-7.35, jy - jw * 0.5 + 0.05, 4.82), (1.26, 0.10, 0.88), mat_wood_carved, col, tile=1.1)
    add_box("Jharokha_RailingN", (-7.35, jy + jw * 0.5 - 0.05, 4.82), (1.26, 0.10, 0.88), mat_wood_carved, col, tile=1.1)
    # Dark interior recess behind jharokha arches
    add_box("Jharokha_Recess", (-7.85, jy, 5.75), (0.30, jw - 0.3, 2.3), mat_dark_int, col)
    # 4 turned vertical wooden columns framing 3 arched bays
    for cy in (jy - 2.1, jy - 0.7, jy + 0.7, jy + 2.1):
        add_cylinder(f"Jharokha_Col_{cy:.1f}", (-6.76, cy, 5.90), 0.075, 2.05, mat_wood_carved, col, segs=10)
    # Carved upper fretwork frieze & sloped overhanging eaves
    add_box("Jharokha_Frieze", (-6.76, jy, 6.72), (0.14, jw + 0.1, 0.44), mat_wood_carved, col, bevel=0.02, tile=1.0)
    add_box("Jharokha_Eaves", (-7.18, jy, 7.12), (1.72, jw + 0.45, 0.16), mat_wood_carved, col, bevel=0.03, rot=(0.0, 0.24, 0.0), tile=1.4)

    # Trailing green ivy vine down the brick-to-plaster seam (Y = 3.2, Z = 3.8..8.2)
    rng = random.Random(77)
    bm_ivy = bmesh.new()
    uv_ivy = bm_ivy.loops.layers.uv.new("UVMap")
    for i in range(28):
        vz = 3.7 + (i / 28.0) * 4.5
        vy = 3.15 + math.sin(vz * 1.6) * 0.35 + rng.uniform(-0.18, 0.18)
        vx = -7.88 + rng.uniform(-0.08, 0.12)
        s = rng.uniform(0.32, 0.58)
        rot_m = Euler((rng.uniform(-0.4, 0.4), rng.uniform(-0.4, 0.4), rng.uniform(-0.5, 0.5))).to_matrix()
        pts = [Vector((0, -s, -s)), Vector((0, s, -s)), Vector((0, s, s)), Vector((0, -s, s))]
        vs = [bm_ivy.verts.new(Vector((vx, vy, vz)) + rot_m @ p) for p in pts]
        f = bm_ivy.faces.new(vs)
        for lp, uvc in zip(f.loops, [(0, 0), (1, 0), (1, 1), (0, 1)]):
            lp[uv_ivy].uv = uvc
    m_ivy = bpy.data.meshes.new("LeftHero_IvyVine")
    bm_ivy.to_mesh(m_ivy)
    bm_ivy.free()
    o_ivy = bpy.data.objects.new("LeftHero_IvyVine", m_ivy)
    o_ivy.data.materials.append(mat_ivy)
    col.objects.link(o_ivy)

    # --- 3. OPEN-FRONT CANAL CAFE / CHAI KHANA (Y = 2.4 to 13.0, Z = 0.16 to 3.65) ---
    add_box("CafeFront_BackWall", (-11.0, 7.7, 1.95), (0.35, 11.0, 3.8), mat_cafe_wall, col, tile=2.4)
    add_box("CafeFront_NorthWall", (-9.4, 13.05, 1.95), (3.6, 0.35, 3.8), mat_brick, col, tile=2.2)
    add_box("CafeFront_Floor", (-9.4, 7.7, 0.16), (3.4, 10.6, 0.12), mat_concrete, col, tile=2.0)
    add_box("collision_cafe_backwall", (-11.0, 7.7, 1.95), (0.35, 11.0, 3.8), mat_cafe_wall, col_proxy)
    add_box("collision_cafe_northwall", (-9.4, 13.05, 1.95), (3.6, 0.35, 3.8), mat_brick, col_proxy)
    add_box("collision_cafe_floor", (-9.4, 7.7, 0.16), (3.4, 10.6, 0.12), mat_concrete, col_proxy)
    add_box("CafeFront_Header", (-8.05, 7.7, 3.45), (0.45, 10.8, 0.42), mat_wood_carved, col, tile=1.5)
    # Sloped corrugated/canvas awning extending over sidewalk
    add_box("CafeFront_Awning", (-6.95, 7.7, 3.22), (2.45, 10.6, 0.08), mat_shutter, col, rot=(0.0, 0.22, 0.0), tile=1.8)
    for ay in (2.8, 6.0, 9.2, 12.4):
        add_cylinder(f"CafeFront_AwningPost_{ay:.1f}", (-6.0, ay, 1.68), 0.04, 3.05, mat_iron, col, segs=8)

    # Three warm glowing hanging pendant lamps under the café opening
    for idx, ly in enumerate([4.4, 7.2, 10.0]):
        add_cylinder(f"Cafe_PendantCord_{idx}", (-7.55, ly, 3.10), 0.008, 0.55, mat_iron, col, segs=6)
        add_cylinder(f"Cafe_PendantShade_{idx}", (-7.55, ly, 2.78), 0.22, 0.14, mat_iron, col, segs=16, r2=0.06)
        add_cylinder(f"Cafe_PendantBulb_{idx}", (-7.55, ly, 2.72), 0.075, 0.08, mat_lamp_glow, col, segs=12)

    # Tiled tea counter + two gleaming stainless-steel samovar/chai kettles
    add_box("Cafe_Counter", (-8.2, 5.2, 0.62), (0.90, 2.6, 0.92), mat_concrete, col, bevel=0.02, tile=1.5)
    for idx, ky in enumerate([4.6, 5.55]):
        add_cylinder(f"Cafe_Samovar_{idx}", (-8.05, ky, 1.32), 0.24, 0.46, mat_steel, col, segs=20)
        add_cylinder(f"Cafe_SamovarLid_{idx}", (-8.05, ky, 1.58), 0.25, 0.06, mat_steel, col, segs=20, r2=0.14)
    # Interior shelving with jars
    for sz in (1.45, 2.05):
        add_box(f"Cafe_Shelf_{sz:.1f}", (-10.55, 7.6, sz), (0.36, 7.5, 0.06), mat_wood_table, col)

    # Sidewalk wooden café tables + benches + chai cups (4 sets spilling onto sidewalk!)
    table_positions = [(-5.85, 3.6), (-5.85, 6.2), (-5.85, 8.8), (-5.85, 11.2)]
    for idx, (tx, ty) in enumerate(table_positions):
        # Table top & legs
        add_box(f"Sidewalk_TableTop_{idx}", (tx, ty, 0.86), (0.85, 1.28, 0.06), mat_wood_table, col, bevel=0.015, tile=1.2)
        for lx in (-0.34, 0.34):
            for ly in (-0.54, 0.54):
                add_box(f"Sidewalk_TableLeg_{idx}_{lx:.1f}_{ly:.1f}", (tx + lx, ty + ly, 0.50), (0.06, 0.06, 0.70), mat_wood_table, col)
        # Benches on both sides of table
        for bside, by_off in [("S", -0.82), ("N", 0.82)]:
            add_box(f"Sidewalk_Bench_{idx}_{bside}", (tx, ty + by_off, 0.56), (0.34, 1.24, 0.05), mat_wood_table, col, bevel=0.01, tile=1.2)
            for blx in (-0.48, 0.48):
                add_box(f"Sidewalk_BenchLeg_{idx}_{bside}_{blx:.1f}", (tx, ty + by_off + blx * 0.0, 0.35), (0.30, 0.05, 0.40), mat_wood_table, col)
        # Chai cups on table
        for cx_off, cy_off in [(-0.18, -0.25), (0.16, 0.18), (-0.10, 0.30)]:
            add_cylinder(f"Sidewalk_Cup_{idx}_{cx_off:.1f}", (tx + cx_off, ty + cy_off, 0.93), 0.038, 0.075, mat_cup, col, segs=10)


def build_right_arcade_and_buildings(col: bpy.types.Collection, col_proxy: bpy.types.Collection) -> None:
    """Right foreground: Grand Sandstone Colonial-Mughal Arched Arcade + Midground Commercial Buildings."""
    mat_stone = make_pbr_mat("Mat_Sandstone_Arcade", "sandstone_arcade", uv_scale=(1.0, 1.0), normal_strength=1.15)
    mat_stone_light = make_pbr_mat("Mat_Sandstone_Light", "sandstone_arcade", uv_scale=(1.0, 1.0), tint=(1.08, 1.04, 0.96), normal_strength=0.95)
    mat_plaster = make_pbr_mat("Mat_Plaster_Right", "plaster_peeling", uv_scale=(1.0, 1.0), tint=(1.06, 1.02, 0.94), normal_strength=0.8)
    mat_brick = make_pbr_mat("Mat_Brick_Mid", "brick_aged", uv_scale=(1.0, 1.0), tint=(0.95, 0.92, 0.88))
    mat_dark = make_solid_mat("Mat_Arcade_Shadow", (0.08, 0.07, 0.06), roughness=0.9)
    mat_wood = make_pbr_mat("Mat_Wood_Right", "wood_dark_carved", uv_scale=(1.0, 1.0))
    mat_glass = make_glass_mat("Mat_Shop_Glass", (0.18, 0.22, 0.26), roughness=0.08, transmission=0.45)
    mat_ac = make_solid_mat("Mat_AC_Unit", (0.84, 0.83, 0.80), roughness=0.45)
    mat_iron = make_solid_mat("Mat_Wrought_Iron", (0.07, 0.07, 0.08), roughness=0.52, metallic=0.75)
    mat_awning = make_solid_mat("Mat_Awning_Ochre", (0.58, 0.36, 0.20), roughness=0.82)

    # --- 1. GRAND SANDSTONE ARCHED ARCADE (Y = -5.5 to +9.5, X = +7.4 to +12.5) ---
    n_bays = 4
    bay_w = 3.6
    y0 = -5.5
    pier_x = 7.6
    # Stepped plinth
    add_box("Arcade_Plinth", (8.8, y0 + n_bays * bay_w * 0.5, 0.30), (3.4, n_bays * bay_w + 1.2, 0.32), mat_stone, col, bevel=0.02, tile=2.4)
    # 5 Rusticated sandstone piers with base & capital
    for i in range(n_bays + 1):
        py = y0 + i * bay_w
        add_box(f"Arcade_PierBase_{i}", (pier_x, py, 0.62), (0.98, 0.96, 0.36), mat_stone, col, bevel=0.02, tile=1.8)
        add_box(f"Arcade_PierShaft_{i}", (pier_x, py, 2.05), (0.82, 0.80, 2.50), mat_stone, col, bevel=0.02, tile=2.0)
        add_box(f"Arcade_PierCap_{i}", (pier_x, py, 3.38), (0.98, 0.96, 0.22), mat_stone, col, bevel=0.02, tile=1.8)

    # 4 Semicircular stone arches + circular medallions in spandrels
    for i in range(n_bays):
        by = y0 + i * bay_w
        build_arch_spandrel(
            f"Arcade_Arch_{i}",
            center_x=pier_x,
            y_start=by,
            bay_width=bay_w,
            arch_z_spring=3.35,
            arch_z_top=5.35,
            thickness=0.78,
            mat=mat_stone,
            col=col,
        )
        # Carved sandstone medallion boss between arches
        if i < n_bays:
            add_cylinder(
                f"Arcade_Medallion_{i}",
                (pier_x - 0.42, by + bay_w, 4.72),
                0.24,
                0.10,
                mat_stone,
                col,
                segs=16,
                rot=(0.0, math.pi / 2, 0.0),
            )

    # Cornice + balustraded stone parapet on top of arcade
    total_y = n_bays * bay_w + 0.9
    mid_y = y0 + n_bays * bay_w * 0.5
    add_box("Arcade_Cornice", (pier_x - 0.14, mid_y, 5.52), (1.18, total_y + 0.3, 0.28), mat_stone, col, bevel=0.02, tile=2.2)
    add_box("Arcade_ParapetRail", (pier_x - 0.05, mid_y, 6.42), (0.48, total_y + 0.1, 0.18), mat_stone, col, bevel=0.02, tile=2.0)
    for bi in range(28):
        add_box(f"Arcade_Baluster_{bi:02d}", (pier_x - 0.05, y0 - 0.2 + bi * 0.54, 6.02), (0.20, 0.16, 0.68), mat_stone, col, bevel=0.015)

    # Recessed shaded gallery back wall + arched shop doors
    add_box("Arcade_BackWall", (10.5, mid_y, 3.2), (0.5, total_y + 0.4, 6.4), mat_stone, col, tile=2.6)
    add_box("Arcade_RoofSlab", (9.2, mid_y, 5.45), (3.4, total_y + 0.4, 0.32), mat_stone, col, tile=2.4)
    for i in range(n_bays):
        add_box(f"Arcade_Door_{i}", (10.22, y0 + (i + 0.5) * bay_w, 1.75), (0.14, 1.45, 2.75), mat_wood, col, tile=1.5)
    # Place arcade collision on walkable plinth floor, rear wall, and piers, keeping the gallery open
    add_box("collision_right_arcade_plinth", (8.8, mid_y, 0.30), (3.4, n_bays * bay_w + 1.2, 0.32), mat_stone, col_proxy)
    add_box("collision_right_arcade_backwall", (10.55, mid_y, 3.2), (0.6, total_y + 0.4, 6.4), mat_stone, col_proxy)
    for i in range(n_bays + 1):
        py = y0 + i * bay_w
        add_box(f"collision_right_arcade_pier_{i}", (pier_x, py, 2.7), (0.72, 0.72, 5.4), mat_stone, col_proxy)

    # Foreground black wrought-iron fence at far right (Y = -8.5 to -5.5)
    add_box("Fence_TopRail", (7.4, -7.0, 1.45), (0.06, 3.0, 0.06), mat_iron, col)
    add_box("Fence_BotRail", (7.4, -7.0, 0.35), (0.06, 3.0, 0.06), mat_iron, col)
    for fi in range(16):
        add_box(f"Fence_Bar_{fi}", (7.4, -8.4 + fi * 0.19, 0.90), (0.03, 0.03, 1.25), mat_iron, col)

    # --- 2. RIGHT MIDGROUND MULTI-STORY COMMERCIAL BUILDINGS (Y = 10.5 to 78.0) ---
    right_specs = [
        # (y_center, length, height, depth, mat, has_ac, has_awning)
        (15.5, 11.0, 12.2, 6.5, mat_stone_light, True, True),
        (25.5, 9.2, 10.6, 6.0, mat_plaster, True, True),
        (35.0, 9.8, 9.4, 6.0, mat_brick, True, False),
        (45.5, 11.2, 11.5, 6.5, mat_stone_light, False, True),
        (58.0, 13.5, 10.0, 6.5, mat_plaster, False, False),
        (72.0, 14.0, 9.0, 6.5, mat_stone, False, False),
    ]
    for idx, (yc, ln, ht, dp, mat, has_ac, has_awn) in enumerate(right_specs):
        bx = 7.9 + dp * 0.5
        add_box(f"RightBldg_{idx}", (bx, yc, ht * 0.5), (dp, ln - 0.15, ht), mat, col, bevel=0.03, tile=3.2)
        add_box(f"RightBldg_Cornice_{idx}", (7.82, yc, ht - 0.15), (0.45, ln, 0.28), mat, col, bevel=0.02, tile=2.0)
        add_box(f"collision_right_bldg_{idx}", (bx, yc, ht * 0.5), (dp, ln, ht), mat, col_proxy)
        # Upper windows across floors
        floors = max(2, int(ht // 3.4))
        for fl in range(1, floors):
            wz = 1.6 + fl * 3.1
            for wy_off in (-ln * 0.28, 0.0, ln * 0.28):
                wy = yc + wy_off
                add_box(f"RightWin_{idx}_{fl}_{wy_off:.1f}", (7.86, wy, wz), (0.18, 1.55, 1.45), mat_glass, col)
                add_box(f"RightWinFrame_{idx}_{fl}_{wy_off:.1f}", (7.82, wy, wz - 0.74), (0.28, 1.68, 0.10), mat_stone, col)
        # External white AC condenser units (iconic South Asian street authenticity)
        if has_ac:
            for ac_i, (wy_off, wz) in enumerate([(-ln * 0.25, 4.0), (ln * 0.20, 7.1)]):
                add_box(f"RightAC_{idx}_{ac_i}", (7.62, yc + wy_off, wz), (0.42, 0.82, 0.56), mat_ac, col, bevel=0.02)
                add_cylinder(f"RightACFan_{idx}_{ac_i}", (7.40, yc + wy_off - 0.10, wz), 0.20, 0.04, mat_dark, col, segs=12, rot=(0, math.pi / 2, 0))
        if has_awn:
            add_box(f"RightAwning_{idx}", (6.95, yc, 3.25), (2.0, ln * 0.72, 0.08), mat_awning, col, rot=(0.0, -0.22, 0.0))


def build_left_midground_and_foothills(col: bpy.types.Collection, col_proxy: bpy.types.Collection) -> None:
    """Left receding buildings, garden wall, utility poles + overhead cables, and distant misty hills."""
    mat_brick = make_pbr_mat("Mat_Brick_Aged", "brick_aged", uv_scale=(1.0, 1.0))
    mat_plaster = make_pbr_mat("Mat_Plaster_Peeling", "plaster_peeling", uv_scale=(1.0, 1.0))
    mat_stone = make_pbr_mat("Mat_Sandstone_Arcade", "sandstone_arcade", uv_scale=(1.0, 1.0))
    mat_iron = make_solid_mat("Mat_Wrought_Iron", (0.07, 0.07, 0.08), roughness=0.52, metallic=0.75)
    mat_wire = make_solid_mat("Mat_Cable_Black", (0.025, 0.025, 0.028), roughness=0.75)
    mat_hill_near = make_solid_mat("Mat_Foothill_Near", (0.20, 0.27, 0.18), roughness=0.98)
    mat_hill_far = make_solid_mat("Mat_Foothill_Far", (0.30, 0.37, 0.30), roughness=0.99)

    # Brick compound wall by the giant banyan tree (Y = 13.2 to 23.0)
    add_box("Left_CompoundWall", (-8.1, 18.0, 1.45), (0.45, 9.8, 2.7), mat_brick, col, bevel=0.02, tile=2.4)
    add_box("collision_left_wall", (-8.1, 18.0, 1.45), (0.6, 9.8, 2.7), mat_brick, col_proxy)

    # Receding left-side buildings down the lane (Y = 25 to 78)
    left_specs = [
        (30.0, 12.0, 9.5, mat_plaster),
        (43.5, 13.0, 10.8, mat_brick),
        (58.0, 14.0, 9.2, mat_stone),
        (73.0, 14.0, 8.8, mat_plaster),
    ]
    for idx, (yc, ln, ht, mat) in enumerate(left_specs):
        add_box(f"LeftMidBldg_{idx}", (-11.2, yc, ht * 0.5), (6.0, ln - 0.2, ht), mat, col, bevel=0.03, tile=3.4)
        add_box(f"collision_left_mid_{idx}", (-11.2, yc, ht * 0.5), (6.0, ln, ht), mat, col_proxy)

    # Utility poles along the left curb + crisscrossing overhead electrical cables
    pole_ys = [13.5, 29.0, 48.0]
    for idx, py in enumerate(pole_ys):
        add_cylinder(f"UtilityPole_{idx}", (-4.55, py, 5.2), 0.13, 10.4, mat_iron, col, segs=8, r2=0.08)
        for cz in (8.6, 9.4, 10.0):
            add_box(f"PoleCrossarm_{idx}_{cz:.1f}", (-4.55, py, cz), (1.35, 0.08, 0.08), mat_iron, col)
        # Streetlight bracket arm
        add_cylinder(f"StreetLightArm_{idx}", (-3.95, py, 7.6), 0.03, 1.3, mat_iron, col, segs=6, rot=(0.0, 1.25, 0.0))

    # Diagonal & span overhead power cables matching the reference composition
    cable_spans = [
        ((-4.55, 13.5, 9.8), (7.6, 3.0, 10.6), 0.55),
        ((-4.55, 13.5, 9.3), (7.6, 6.5, 9.9), 0.62),
        ((-4.55, 13.5, 8.7), (7.6, 11.0, 9.1), 0.70),
        ((-4.55, 13.5, 8.2), (7.6, 15.5, 8.4), 0.65),
        ((-4.55, 13.5, 9.5), (-4.55, 29.0, 9.5), 0.50),
        ((-4.55, 13.5, 8.8), (-4.55, 29.0, 8.8), 0.58),
        ((-4.55, 29.0, 9.2), (7.6, 24.0, 9.6), 0.68),
        ((-4.55, 29.0, 8.6), (7.6, 31.0, 8.9), 0.60),
        ((-4.55, 29.0, 9.4), (-4.55, 48.0, 9.4), 0.62),
        ((-4.55, 48.0, 9.0), (7.6, 44.0, 9.2), 0.72),
    ]
    for ci, (p0, p1, sag) in enumerate(cable_spans):
        add_catenary_wire(f"OverheadCable_{ci:02d}", p0, p1, sag, 0.016, mat_wire, col)

    # Distant sculpted misty green foothills (Margalla-style ridge at Y=120..195)
    for h_idx, (hy, hx, width, height, depth, mat, seed) in enumerate([
        (135.0, 12.0, 110.0, 32.0, 35.0, mat_hill_near, 11),
        (178.0, -8.0, 150.0, 44.0, 45.0, mat_hill_far, 23),
    ]):
        rng = random.Random(seed)
        bm = bmesh.new()
        nx, ny = 24, 8
        grid = []
        for j in range(ny):
            row = []
            for i in range(nx):
                u = i / (nx - 1) - 0.5
                v = j / (ny - 1) - 0.5
                ridge = math.exp(-((v * 2.2) ** 2)) * (0.55 + 0.45 * math.sin(u * 5.2 + seed) * 0.5 + 0.35 * math.cos(u * 9.0))
                edge_fade = max(0.0, 1.0 - (u * 1.9) ** 2)
                z = max(-1.0, ridge * edge_fade * height + rng.uniform(-0.8, 0.8))
                row.append(bm.verts.new((hx + u * width, hy + v * depth, z)))
            grid.append(row)
        for j in range(ny - 1):
            for i in range(nx - 1):
                bm.faces.new((grid[j][i], grid[j][i + 1], grid[j + 1][i + 1], grid[j + 1][i]))
        mesh = bpy.data.meshes.new(f"Foothill_Ridge_{h_idx}")
        bm.to_mesh(mesh)
        bm.free()
        obj = bpy.data.objects.new(f"Foothill_Ridge_{h_idx}", mesh)
        obj.data.materials.append(mat)
        col.objects.link(obj)
        set_smooth(obj, True)


def build_trees(col: bpy.types.Collection) -> None:
    """Real 3D branching banyan & street trees with alpha-clipped photographic foliage."""
    # 1. Hero ancient Banyan tree behind the Canal Cafe arching across the street
    build_banyan_tree(
        "Hero_Banyan_Main",
        loc=(-6.6, 15.8, 0.15),
        col=col,
        scale=1.32,
        seed=42,
        overhang_dir=(0.85, -0.35),
        leaf_cards=320,
        aerial_roots=True,
    )
    # 2. Midground lush street trees receding along the left side
    build_banyan_tree(
        "Street_Tree_MidL1",
        loc=(-6.2, 27.5, 0.15),
        col=col,
        scale=0.92,
        seed=108,
        overhang_dir=(0.70, -0.15),
        leaf_cards=150,
        aerial_roots=False,
    )
    build_banyan_tree(
        "Street_Tree_MidL2",
        loc=(-6.2, 41.0, 0.15),
        col=col,
        scale=0.85,
        seed=214,
        overhang_dir=(0.60, 0.0),
        leaf_cards=110,
        aerial_roots=False,
    )
    # 3. Foreground top-right overhanging tree branches framing the right sky corner
    build_banyan_tree(
        "Frame_Tree_TopRight",
        loc=(10.2, -3.5, 0.15),
        col=col,
        scale=1.05,
        seed=319,
        overhang_dir=(-0.92, 0.25),
        leaf_cards=140,
        aerial_roots=False,
    )


def _pose_owner_citizen(arm: bpy.types.Object, style: str, phase: float) -> None:
    """Pose a 20-joint owner citizen GLB naturally (walk, stand, sit, crouch)."""
    if arm is None or arm.type != "ARMATURE":
        return
    # Owner citizen bone names vary slightly; inspect case-insensitively
    by_lower = {b.name.lower(): b for b in arm.pose.bones}

    def rot(keys: list[str], deg: tuple[float, float, float]):
        for k in keys:
            for bn, pb in by_lower.items():
                if k in bn:
                    pb.rotation_mode = "XYZ"
                    pb.rotation_euler = Euler(tuple(math.radians(a) for a in deg), "XYZ")
                    return

    if style == "sit":
        rot(["thigh_l", "upperleg_l", "upleg_l", "hip_l", "leg_l"], (-82, 0, 6))
        rot(["thigh_r", "upperleg_r", "upleg_r", "hip_r", "leg_r"], (-82, 0, -6))
        rot(["shin_l", "lowerleg_l", "calf_l", "knee_l"], (84, 0, 0))
        rot(["shin_r", "lowerleg_r", "calf_r", "knee_r"], (84, 0, 0))
        rot(["spine", "torso"], (10, 0, 0))
        rot(["upperarm_l", "arm_l", "shoulder_l"], (32, 0, -28))
        rot(["upperarm_r", "arm_r", "shoulder_r"], (32, 0, 28))
        rot(["forearm_l", "lowerarm_l"], (-55, 0, 18))
        rot(["forearm_r", "lowerarm_r"], (-55, 0, -18))
    elif style == "walk":
        s = math.sin(phase) * 20.0
        rot(["thigh_l", "upperleg_l", "upleg_l"], (s, 0, 0))
        rot(["thigh_r", "upperleg_r", "upleg_r"], (-s, 0, 0))
        rot(["shin_l", "lowerleg_l", "calf_l"], (max(0.0, -s * 0.8), 0, 0))
        rot(["shin_r", "lowerleg_r", "calf_r"], (max(0.0, s * 0.8), 0, 0))
        rot(["upperarm_l", "arm_l"], (-s * 0.7, 0, -12))
        rot(["upperarm_r", "arm_r"], (s * 0.7, 0, 12))
    elif style == "crouch":
        rot(["thigh_l", "upperleg_l", "upleg_l"], (-105, 0, 12))
        rot(["thigh_r", "upperleg_r", "upleg_r"], (-105, 0, -12))
        rot(["shin_l", "lowerleg_l", "calf_l"], (112, 0, 0))
        rot(["shin_r", "lowerleg_r", "calf_r"], (112, 0, 0))
        rot(["spine", "torso"], (26, 0, 0))
        rot(["upperarm_l", "arm_l"], (55, 0, -15))
        rot(["upperarm_r", "arm_r"], (55, 0, 15))


def _tint_citizen_materials(meshes: list[bpy.types.Object], outfit_rgb: tuple[float, float, float], tag: str) -> None:
    """Give each crowd citizen realistic matte South Asian fabric tones."""
    for obj in meshes:
        for slot_i, mat in enumerate(obj.data.materials):
            if mat is None:
                continue
            lname = mat.name.lower()
            # Keep skin/hair/eyes natural; vary cloth/garment slots
            if any(k in lname for k in ("skin", "face", "head", "hair", "eye", "beard")):
                continue
            new_mat = mat.copy()
            new_mat.name = f"{mat.name}_{tag}_{slot_i}"
            if new_mat.use_nodes:
                bsdf = new_mat.node_tree.nodes.get("Principled BSDF")
                if bsdf:
                    for lnk in list(bsdf.inputs["Base Color"].links):
                        new_mat.node_tree.links.remove(lnk)
                    bsdf.inputs["Base Color"].default_value = (*outfit_rgb, 1.0)
                    bsdf.inputs["Roughness"].default_value = 0.84
            obj.data.materials[slot_i] = new_mat


def build_crowd_and_hero(col: bpy.types.Collection, owner_chars_dir: Path = DEFAULT_OWNER_CHARS_DIR) -> None:
    """Populate 19 citizens: merged PR #26 hero + 18 posed citizens (café, workshop, sidewalk, lane)."""
    # 1. Merged hero character from PR #26 walking toward camera (-Y; Adeel faces local -Y at rest)
    hero_arm, hero_meshes = append_hero_character(
        col=col,
        name_prefix="StreetHero",
        loc=(4.65, 6.2, 0.16),
        rot_z=math.radians(-6.0),
    )
    # Natural walking stride pose on Adeel's 163-bone rig (armature-space axes so bone roll never twists limbs)
    if hero_arm.animation_data:
        hero_arm.animation_data_clear()
    pose_bone_armature_axis(hero_arm, "upperleg01.L", (1, 0, 0), 14, reset=True)
    pose_bone_armature_axis(hero_arm, "lowerleg01.L", (1, 0, 0), -14, reset=True)
    pose_bone_armature_axis(hero_arm, "upperleg01.R", (1, 0, 0), -12, reset=True)
    pose_bone_armature_axis(hero_arm, "lowerleg01.R", (1, 0, 0), -6, reset=True)
    # Lower arms naturally from A-pose to relaxed walking swing at sides
    pose_bone_armature_axis(hero_arm, "upperarm01.L", (0, 1, 0), 46, reset=True)
    pose_bone_armature_axis(hero_arm, "upperarm01.L", (1, 0, 0), -10)
    pose_bone_armature_axis(hero_arm, "lowerarm01.L", (1, 0, 0), 14, reset=True)
    pose_bone_armature_axis(hero_arm, "upperarm01.R", (0, 1, 0), -46, reset=True)
    pose_bone_armature_axis(hero_arm, "upperarm01.R", (1, 0, 0), 10)
    pose_bone_armature_axis(hero_arm, "lowerarm01.R", (1, 0, 0), 16, reset=True)
    pose_bone_armature_axis(hero_arm, "head", (0, 0, 1), -6, reset=True)
    # Bake & decimate lightly for street GLB browser weight while keeping silhouette & glasses crisp
    bake_posed_meshes(hero_arm, hero_meshes, decimate_ratio=0.35)

    # 2. 18 crowd citizens from owner bundle GLBs
    archetypes = [
        owner_chars_dir / "citizen_shalwar_kameez.glb",
        owner_chars_dir / "citizen_smart_casual.glb",
        owner_chars_dir / "citizen_workshop_workwear.glb",
        owner_chars_dir / "citizen_formal_jacket.glb",
    ]
    available = [p for p in archetypes if p.exists()]
    if not available:
        print(
            f"WARNING: Owner citizen GLBs not found under {owner_chars_dir}; "
            "pass --owner-chars-dir /path/to/exports/characters to include the 18-citizen crowd.",
            file=sys.stderr,
        )
        return

    # 18 placements: (archetype_idx, loc, rot_z_deg, pose_style, outfit_rgb, decimate)
    placements = [
        # 2 mechanics at foreground left workshop
        (2, (-7.65, -2.1, 0.16), 95, "stand", (0.48, 0.44, 0.36), 0.30),
        (2, (-7.15, -1.3, -0.22), 140, "crouch", (0.28, 0.25, 0.22), 0.30),
        # 8 seated tea-drinkers at the 4 Canal Café sidewalk tables (using native Sit clip, grounded on benches)
        (0, (-5.85, 2.82, 0.16), 0, "sit", (0.58, 0.50, 0.38), 0.28),
        (1, (-5.85, 4.38, 0.16), 180, "sit", (0.24, 0.27, 0.32), 0.28),
        (0, (-5.55, 5.42, 0.16), 15, "sit", (0.76, 0.72, 0.64), 0.28),
        (0, (-6.15, 5.42, 0.16), -15, "sit", (0.34, 0.26, 0.20), 0.28),
        (1, (-5.85, 6.98, 0.16), 180, "sit", (0.44, 0.50, 0.56), 0.28),
        (0, (-5.85, 8.02, 0.16), 10, "sit", (0.68, 0.62, 0.52), 0.25),
        (0, (-5.85, 9.58, 0.16), 170, "sit", (0.28, 0.30, 0.26), 0.25),
        (1, (-5.85, 10.42, 0.16), 5, "sit", (0.52, 0.42, 0.34), 0.25),
        # 6 pedestrians walking along the right sidewalk / road edge
        (0, (5.55, 8.8, 0.16), 175, "walk", (0.38, 0.30, 0.22), 0.28),
        (0, (6.25, 9.4, 0.16), 182, "walk", (0.20, 0.22, 0.26), 0.28),
        (0, (3.45, 13.8, 0.02), 178, "walk", (0.46, 0.34, 0.24), 0.24),
        (0, (4.35, 14.4, 0.16), 184, "walk", (0.54, 0.36, 0.28), 0.24),
        (1, (2.65, 16.2, 0.02), 176, "walk", (0.18, 0.22, 0.30), 0.22),
        (3, (5.10, 19.5, 0.16), 180, "walk", (0.26, 0.25, 0.24), 0.20),
        # 2 distant pedestrians strolling down the midground lane
        (0, (0.85, 25.5, 0.02), 175, "walk", (0.64, 0.58, 0.48), 0.18),
        (0, (-0.35, 31.0, 0.02), 182, "walk", (0.32, 0.34, 0.30), 0.18),
    ]

    for idx, (arch_i, loc, rot_deg, style, rgb, dec) in enumerate(placements):
        glb_path = available[arch_i % len(available)]
        before = set(bpy.data.objects)
        before_actions = set(bpy.data.actions)
        bpy.ops.import_scene.gltf(filepath=str(glb_path))
        new_objs = [o for o in bpy.data.objects if o not in before]
        new_actions = [a for a in bpy.data.actions if a not in before_actions]
        # Delete bone-custom-shape Icosphere helper meshes shipped in the owner GLBs!
        kept_objs = []
        for o in new_objs:
            if o.type == "MESH" and ("icosphere" in o.name.lower() or len(o.data.vertices) < 100):
                bpy.data.objects.remove(o, do_unlink=True)
            else:
                kept_objs.append(o)
        arm = next((o for o in kept_objs if o.type == "ARMATURE"), None)
        meshes = [o for o in kept_objs if o.type == "MESH"]
        roots = [o for o in kept_objs if o.parent is None]
        for r in roots:
            r.location = Vector(loc)
            r.rotation_euler = Euler((0.0, 0.0, math.radians(rot_deg)))
        for o in kept_objs:
            for c in list(o.users_collection):
                c.objects.unlink(o)
            col.objects.link(o)
            o.name = f"Citizen_{idx:02d}_{o.name}"
        empty_root_names = [r.name for r in roots if r.type == "EMPTY"]
        _tint_citizen_materials(meshes, rgb, f"c{idx:02d}")
        if arm:
            # Apply built-in Sit / Walk / Idle clip from the owner GLB for authentic posing
            want_clip = {"sit": "sit", "walk": "walk", "stand": "idle", "crouch": "sit"}.get(style, "idle")
            matched_act = next((a for a in new_actions if want_clip in a.name.lower()), None)
            if matched_act is not None:
                if arm.animation_data is None:
                    arm.animation_data_create()
                arm.animation_data.action = matched_act
                bpy.context.scene.frame_set(1 + (idx * 5) % 24)
            else:
                _pose_owner_citizen(arm, style, idx * 1.1)
            bake_posed_meshes(arm, meshes, decimate_ratio=dec)
        # Clean up temporary actions & empty roots
        for act in new_actions:
            if act.users == 0:
                bpy.data.actions.remove(act)
        for rname in empty_root_names:
            robj = bpy.data.objects.get(rname)
            if robj is not None:
                bpy.data.objects.remove(robj, do_unlink=True)


def setup_golden_hour_world_and_camera(scene: bpy.types.Scene, width: int, height: int, samples: int) -> None:
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 8
    scene.cycles.diffuse_bounces = 3
    scene.cycles.glossy_bounces = 3
    scene.cycles.transparent_max_bounces = 12
    scene.render.resolution_x = width
    scene.render.resolution_y = height
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"

    scene.view_settings.view_transform = "AgX"
    try:
        scene.view_settings.look = "AgX - Medium High Contrast"
    except TypeError:
        pass
    scene.view_settings.exposure = -0.35

    # Physical Nishita Sky at golden hour (warm low sun from right-behind angling across the road!)
    world = bpy.data.worlds.new("Nahrabad_GoldenHour")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputWorld")
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Strength"].default_value = 0.62
    sky = nt.nodes.new("ShaderNodeTexSky")
    sky.sky_type = "NISHITA"
    sky.sun_disc = True
    sky.sun_size = math.radians(1.6)
    sky.sun_intensity = 1.15
    sky.sun_elevation = math.radians(11.5)
    # Sun coming from right-behind (+X, -Y) casting diagonal golden rays across asphalt onto left brick facade
    sky.sun_rotation = math.radians(118.0)
    sky.altitude = 520.0
    sky.air_density = 1.6
    sky.dust_density = 3.2
    sky.ozone_density = 1.2
    nt.links.new(sky.outputs["Color"], bg.inputs["Color"])
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])

    # Warm practical point lights under the Canal Café awning & workshop fluorescent
    col_lights = new_collection("Lights_And_Cameras")
    for idx, ly in enumerate([4.4, 7.2, 10.0]):
        ld = bpy.data.lights.new(f"Cafe_PendantLight_{idx}", type="POINT")
        ld.energy = 120.0
        ld.color = (1.0, 0.66, 0.28)
        ld.shadow_soft_size = 0.22
        lo = bpy.data.objects.new(f"Cafe_PendantLight_{idx}", ld)
        lo.location = (-7.55, ly, 2.55)
        col_lights.objects.link(lo)

    fd = bpy.data.lights.new("Workshop_FluorLight", type="AREA")
    fd.energy = 90.0
    fd.color = (0.82, 0.96, 0.95)
    fd.size = 1.2
    fo = bpy.data.objects.new("Workshop_FluorLight", fd)
    fo.location = (-9.4, -1.6, 2.85)
    col_lights.objects.link(fo)

    # Hero street-level camera matching hero_chawk_street_golden_hour.jpg
    cam_data = bpy.data.cameras.new("Cam_Hero_Street")
    cam_data.lens = 24.5
    cam_data.sensor_width = 36.0
    cam_data.clip_end = 400.0
    cam = bpy.data.objects.new("Cam_Hero_Street", cam_data)
    cam.location = Vector((-0.30, -10.8, 1.85))
    direction = Vector((0.10, 22.0, 2.85)) - cam.location
    cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    col_lights.objects.link(cam)
    scene.camera = cam


def export_glbs(display_cols: list[bpy.types.Collection], proxy_col: bpy.types.Collection, out_dir: Path) -> None:
    """Export browser-ready display GLB (with embedded PBR textures) and collision GLB."""
    # 1. Collision GLB (temporarily unhide proxy collection so selection works, then re-hide)
    proxy_col.hide_viewport = False
    bpy.ops.object.select_all(action="DESELECT")
    proxies = [o for o in proxy_col.objects if o.type == "MESH"]
    for o in proxies:
        o.hide_viewport = False
        o.data.materials.clear()
        o["asset_role"] = "collision"
        o.select_set(True)
    if proxies:
        bpy.context.view_layer.objects.active = proxies[0]
        bpy.ops.export_scene.gltf(
            filepath=str(out_dir / "nahrabad_street_collision.glb"),
            export_format="GLB",
            use_selection=True,
            export_yup=True,
            export_materials="NONE",
            export_extras=True,
            export_animations=False,
        )
    # Re-hide collision proxies before display export & render
    proxy_col.hide_render = True
    proxy_col.hide_viewport = True
    for o in proxies:
        o.hide_render = True
        o.hide_viewport = True

    # 2. Display GLB — optimize embedded image weight for browser loading
    optimize_images_for_web_glb(max_dim=768)
    bpy.ops.object.select_all(action="DESELECT")
    display_objs = []
    for col in display_cols:
        for o in col.objects:
            if o.type in {"MESH", "CURVE"}:
                o.select_set(True)
                display_objs.append(o)
    if display_objs:
        bpy.context.view_layer.objects.active = display_objs[0]
        bpy.ops.export_scene.gltf(
            filepath=str(out_dir / "nahrabad_street.glb"),
            export_format="GLB",
            use_selection=True,
            export_yup=True,
            export_apply=True,
            export_materials="EXPORT",
            export_image_format="AUTO",
            export_jpeg_quality=80,
            export_extras=True,
            export_animations=False,
        )
    size_mb = (out_dir / "nahrabad_street.glb").stat().st_size / (1024 * 1024)
    csize_kb = (out_dir / "nahrabad_street_collision.glb").stat().st_size / 1024
    print(f"Exported nahrabad_street.glb ({size_mb:.2f} MB) and collision ({csize_kb:.1f} KB)")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", type=int, default=64)
    parser.add_argument("--width", type=int, default=1344)
    parser.add_argument("--height", type=int, default=756)
    parser.add_argument("--output", type=Path, default=OUT_DIR)
    parser.add_argument("--owner-chars-dir", type=Path, default=DEFAULT_OWNER_CHARS_DIR)
    parser.add_argument("--no-render", action="store_true")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
    args.output.mkdir(parents=True, exist_ok=True)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene

    col_road = new_collection("01_Road_And_Sidewalks")
    col_left = new_collection("02_Left_Workshop_And_Cafe")
    col_right = new_collection("03_Right_Arcade_And_Buildings")
    col_mid = new_collection("04_Midground_Wires_And_Hills")
    col_trees = new_collection("05_Banyan_And_Street_Trees")
    col_vehicles = new_collection("06_Vehicles")
    col_crowd = new_collection("07_Citizens_And_Hero")
    col_proxy = new_collection("99_Collision_Proxies")

    build_street_road_and_curbs(col_road, col_proxy)
    build_left_hero_block(col_left, col_proxy)
    build_right_arcade_and_buildings(col_right, col_proxy)
    build_left_midground_and_foothills(col_mid, col_proxy)
    build_trees(col_trees)

    # Vehicles on road
    build_rickshaw("Hero_AutoRickshaw", (-2.05, 11.2, 0.0), math.radians(4.0), col_vehicles, headlights_on=False)
    build_compact_car("Mid_White_Hatchback", (-0.65, 22.0, 0.0), math.radians(-2.0), col_vehicles)
    build_motorcycle("Moto_01", (1.35, 25.0, 0.0), math.radians(2.0), col_vehicles)
    build_motorcycle("Moto_02", (2.45, 31.5, 0.0), math.radians(178.0), col_vehicles)
    build_motorcycle("Moto_03", (0.20, 39.0, 0.0), math.radians(3.0), col_vehicles)

    build_crowd_and_hero(col_crowd, args.owner_chars_dir)
    setup_golden_hour_world_and_camera(scene, args.width, args.height, args.samples)

    # Hide collision proxies before saving .blend so reopened scenes never render opaque collision boxes
    col_proxy.hide_render = True
    col_proxy.hide_viewport = True
    for obj in col_proxy.objects:
        obj.hide_render = True
        obj.hide_viewport = True

    # Pack textures & save editable .blend
    bpy.ops.file.pack_all()
    bpy.ops.wm.save_as_mainfile(filepath=str(args.output / "nahrabad_street.blend"))

    # Export GLBs
    export_glbs(
        [col_road, col_left, col_right, col_mid, col_trees, col_vehicles, col_crowd],
        col_proxy,
        args.output,
    )

    if not args.no_render:
        scene.render.filepath = str(args.output / "nahrabad_street_golden_hour.png")
        bpy.ops.render.render(write_still=True)
        print(f"Rendered {scene.render.filepath}")


if __name__ == "__main__":
    main()
