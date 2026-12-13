"""Build, render, and export the photoreal Nahrabad Canal Café interior (Dusk).

Features the merged PR #26 hero character (nahrabad-hero-01) seated opposite an older
bearded companion across a weathered timber table under warm pendant lamps, with
two Mughal carved-fretwork arched doorways opening onto a blue-hour dusk street.

Usage:
    blender -b --python-exit-code 1 -P tools/blender/build_canal_cafe.py -- \
        --samples 64 --width 1344 --height 756
"""

from __future__ import annotations

import argparse
import math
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
    build_rickshaw,
    make_emissive_mat,
    make_glass_mat,
    make_pbr_mat,
    make_solid_mat,
    optimize_images_for_web_glb,
    pose_bone,
    pose_bone_armature_axis,
    set_smooth,
)

OUT_DIR = REPO_ROOT / "assets" / "blender"


def new_collection(name: str) -> bpy.types.Collection:
    col = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(col)
    return col


def build_mughal_arch_doorway(
    name: str,
    center_x: float,
    wall_y: float,
    width: float,
    door_h: float,
    arch_h: float,
    mat_wood: bpy.types.Material,
    col: bpy.types.Collection,
) -> None:
    """Build a pointed Mughal-style wooden arch doorway with open double doors & 3D fretwork transom."""
    hw = width * 0.5
    # Side jambs & transom rail
    add_box(f"{name}_JambL", (center_x - hw - 0.06, wall_y, (door_h + arch_h) * 0.5), (0.14, 0.28, door_h + arch_h), mat_wood, col, bevel=0.015, tile=1.2)
    add_box(f"{name}_JambR", (center_x + hw + 0.06, wall_y, (door_h + arch_h) * 0.5), (0.14, 0.28, door_h + arch_h), mat_wood, col, bevel=0.015, tile=1.2)
    add_box(f"{name}_TransomBar", (center_x, wall_y, door_h), (width + 0.12, 0.22, 0.09), mat_wood, col, bevel=0.01, tile=1.2)

    # Pointed ogee/Mughal arch frame curve
    segs = 20
    pts_l = []
    pts_r = []
    for i in range(segs + 1):
        t = i / segs
        ang = t * (math.pi * 0.5)
        # Pointed cusped arch profile
        dx = hw * (1.0 - math.sin(ang) ** 1.15)
        dz = arch_h * (math.sin(ang) ** 0.85) + 0.03 * math.sin(t * math.pi * 4.0)
        pts_l.append(Vector((center_x - dx, wall_y, door_h + dz)))
        pts_r.append(Vector((center_x + dx, wall_y, door_h + dz)))

    def add_curve_tube(cname: str, pts: list[Vector], rad: float):
        curve = bpy.data.curves.new(cname, type="CURVE")
        curve.dimensions = "3D"
        curve.bevel_depth = rad
        curve.bevel_resolution = 3
        sp = curve.splines.new("POLY")
        sp.points.add(len(pts) - 1)
        for idx, p in enumerate(pts):
            sp.points[idx].co = (p.x, p.y, p.z, 1.0)
        obj = bpy.data.objects.new(cname, curve)
        obj.data.materials.append(mat_wood)
        col.objects.link(obj)

    add_curve_tube(f"{name}_ArchL", pts_l, 0.055)
    add_curve_tube(f"{name}_ArchR", pts_r, 0.055)

    # Ornate carved arabesque fretwork transom (scrolls, rings, central medallion, radial ribs)
    # Central rosette ring
    cz = door_h + arch_h * 0.44
    bpy.ops.mesh.primitive_torus_add(
        major_segments=20, minor_segments=8, major_radius=0.14, minor_radius=0.022,
        location=(center_x, wall_y, cz), rotation=(math.pi / 2, 0, 0),
    )
    o_med = bpy.context.active_object
    o_med.name = f"{name}_FretCenter"
    for c in list(o_med.users_collection):
        c.objects.unlink(o_med)
    col.objects.link(o_med)
    o_med.data.materials.append(mat_wood)

    # Flanking scroll rings + floral filigree arcs so twilight shines cleanly through
    for side in (-1.0, 1.0):
        for r_idx, (rx, rz, rad) in enumerate([
            (0.28, 0.30, 0.11),
            (0.48, 0.18, 0.095),
            (0.18, 0.64, 0.085),
            (0.36, 0.48, 0.075),
        ]):
            bpy.ops.mesh.primitive_torus_add(
                major_segments=16, minor_segments=6, major_radius=rad, minor_radius=0.018,
                location=(center_x + side * rx, wall_y, door_h + rz * arch_h),
                rotation=(math.pi / 2, 0, 0),
            )
            o_r = bpy.context.active_object
            o_r.name = f"{name}_Fret_{side:.0f}_{r_idx}"
            for c in list(o_r.users_collection):
                c.objects.unlink(o_r)
            col.objects.link(o_r)
            o_r.data.materials.append(mat_wood)
        # S-scroll ribs tying medallions into the pointed arch
        s_pts = [
            Vector((center_x + side * 0.06, wall_y, door_h + 0.04)),
            Vector((center_x + side * 0.24, wall_y, door_h + arch_h * 0.28)),
            Vector((center_x + side * 0.42, wall_y, door_h + arch_h * 0.45)),
            Vector((center_x + side * 0.58, wall_y, door_h + arch_h * 0.16)),
        ]
        add_curve_tube(f"{name}_Scroll_{side:.0f}", s_pts, 0.018)

    # Open panelled dark-wood double doors swung inward
    door_w = hw - 0.02
    for side, ang in [(-1.0, math.radians(-68.0)), (1.0, math.radians(68.0))]:
        hx = center_x + side * hw
        # Door panel center offset from hinge
        dx = -side * (door_w * 0.5) * math.cos(ang)
        dy = -abs(door_w * 0.5 * math.sin(ang))
        add_box(
            f"{name}_DoorLeaf_{side:.0f}",
            (hx + dx, wall_y + dy, door_h * 0.5),
            (door_w, 0.055, door_h - 0.04),
            mat_wood,
            col,
            bevel=0.01,
            tile=1.1,
            rot=(0.0, 0.0, ang),
        )


def build_cafe_room(col: bpy.types.Collection) -> None:
    """Build the weathered plaster & exposed brick Canal Café room with two arched doorways."""
    mat_plaster = make_pbr_mat("Mat_Cafe_Plaster", "plaster_cafe_dusk", uv_scale=(1.0, 1.0), normal_strength=1.05)
    mat_brick = make_pbr_mat("Mat_Cafe_Brick", "brick_aged", uv_scale=(1.0, 1.0), normal_strength=1.2)
    mat_wood_carved = make_pbr_mat("Mat_Cafe_DoorWood", "wood_dark_carved", uv_scale=(1.0, 1.0), tint=(0.75, 0.68, 0.60), normal_strength=1.1)
    mat_floor = make_pbr_mat("Mat_Cafe_Floor", "sidewalk_stone", uv_scale=(1.0, 1.0), tint=(0.45, 0.40, 0.36))
    mat_iron = make_solid_mat("Mat_Cafe_Iron", (0.08, 0.08, 0.09), roughness=0.48, metallic=0.72)
    mat_switch = make_solid_mat("Mat_Cafe_Switchbox", (0.58, 0.54, 0.46), roughness=0.65)
    mat_lamp_shade = make_solid_mat("Mat_Cafe_LampShade", (0.06, 0.07, 0.07), roughness=0.38, metallic=0.65)
    mat_bulb = make_emissive_mat("Mat_Cafe_Bulb", (1.0, 0.78, 0.38), strength=42.0)

    # Floor & ceiling
    add_box("Cafe_Floor", (0.2, 0.5, -0.05), (7.6, 6.2, 0.10), mat_floor, col, tile=2.0)
    add_box("Cafe_Ceiling", (0.2, 0.5, 3.32), (7.6, 6.2, 0.14), mat_plaster, col, tile=2.6)
    for by in (-0.8, 0.8, 2.4):
        add_box(f"Cafe_Beam_{by:.1f}", (0.2, by, 3.18), (7.4, 0.18, 0.18), mat_wood_carved, col, tile=1.5)

    # Left wall (X = -2.42) — peeling plaster + foreground exposed kiln-brick patch!
    add_box("Cafe_WallLeft", (-2.48, 0.5, 1.65), (0.22, 6.2, 3.4), mat_plaster, col, tile=2.4)
    # Recessed / proud exposed brick patch on foreground left wall matching reference
    add_box("Cafe_WallLeft_BrickPatchA", (-2.35, 0.25, 1.18), (0.05, 1.15, 1.32), mat_brick, col, bevel=0.015, tile=1.7)
    add_box("Cafe_WallLeft_BrickPatchB", (-2.35, -0.15, 0.92), (0.05, 0.85, 0.95), mat_brick, col, bevel=0.015, tile=1.7)
    # Vintage electrical switchbox + vertical conduit pipe + wall plaque
    add_box("Cafe_Switchbox", (-2.34, 1.05, 1.82), (0.07, 0.18, 0.24), mat_switch, col, bevel=0.01)
    add_cylinder("Cafe_ConduitPipe", (-2.35, 1.05, 2.58), 0.014, 1.35, mat_iron, col, segs=8)
    add_box("Cafe_WallPlaque", (-2.35, 2.28, 1.72), (0.04, 0.24, 0.30), mat_wood_carved, col, bevel=0.008, tile=0.8)

    # Right side wall (behind right edge of frame so lighting bounces naturally)
    add_box("Cafe_WallRight", (3.20, 0.5, 1.65), (0.22, 6.2, 3.4), mat_plaster, col, tile=2.4)
    # Wall behind camera (prevents stray light leaks)
    add_box("Cafe_WallBehindCam", (0.2, -2.55, 1.65), (7.6, 0.22, 3.4), mat_plaster, col, tile=2.4)

    # Back wall (Y = 3.10) pierced by TWO tall Mughal arched doorways at X = -0.35 and X = +1.78
    # Strictly non-overlapping piers (Z = 0..2.66) + full-width header (Z = 2.66..3.42) -> ZERO Z-fighting!
    # Door 1 jambs span X = [-1.16, +0.46]; Door 2 jambs span X = [+0.97, +2.59]
    add_box("Cafe_BackPier_L", (-2.18, 3.10, 1.33), (2.04, 0.28, 2.66), mat_plaster, col, tile=2.2)
    add_box("Cafe_BackPier_Mid", (0.715, 3.10, 1.33), (0.51, 0.28, 2.66), mat_plaster, col, tile=2.2)
    add_box("Cafe_BackPier_R", (3.00, 3.10, 1.33), (0.82, 0.28, 2.66), mat_plaster, col, tile=2.2)
    # Full seamless header above both doorways (Z = 2.66..3.42)
    add_box("Cafe_BackHeader", (0.20, 3.10, 3.04), (6.8, 0.28, 0.76), mat_plaster, col, tile=2.2)
    # Second electrical box on center pier
    add_box("Cafe_BackSwitchbox", (0.72, 2.94, 1.82), (0.18, 0.06, 0.22), mat_switch, col, bevel=0.01)

    build_mughal_arch_doorway("Door_Left", -0.35, 3.10, 1.36, 2.04, 0.62, mat_wood_carved, col)
    build_mughal_arch_doorway("Door_Right", 1.78, 3.10, 1.36, 2.04, 0.62, mat_wood_carved, col)

    # Two hanging vintage industrial enamel pendant lamps matching reference framing
    for idx, (lx, ly, lz) in enumerate([(-1.02, 1.48, 2.28), (0.62, 1.62, 2.44)]):
        add_cylinder(f"Pendant_Cord_{idx}", (lx, ly, (lz + 3.25) * 0.5), 0.006, 3.25 - lz, mat_iron, col, segs=6)
        add_cylinder(f"Pendant_Shade_{idx}", (lx, ly, lz), 0.21, 0.13, mat_lamp_shade, col, segs=20, r2=0.05)
        add_cylinder(f"Pendant_Bulb_{idx}", (lx, ly, lz - 0.06), 0.058, 0.075, mat_bulb, col, segs=14)


def build_cafe_chair(
    name: str,
    loc: tuple[float, float, float],
    rot_z: float,
    mat_wood: bpy.types.Material,
    col: bpy.types.Collection,
) -> None:
    parent = bpy.data.objects.new(name, None)
    parent.location = Vector(loc)
    parent.rotation_euler = Euler((0.0, 0.0, rot_z))
    col.objects.link(parent)

    def _p(o):
        o.parent = parent
        return o

    _p(add_box(f"{name}_Seat", (0.0, 0.0, 0.45), (0.44, 0.44, 0.04), mat_wood, col, bevel=0.008, tile=0.8))
    for lx in (-0.19, 0.19):
        for ly in (-0.19, 0.19):
            h = 0.90 if ly > 0 else 0.45
            _p(add_box(f"{name}_Leg_{lx:.2f}_{ly:.2f}", (lx, ly, h * 0.5), (0.042, 0.042, h), mat_wood, col, bevel=0.005))
    # Slatted backrest
    for bz in (0.64, 0.78, 0.88):
        _p(add_box(f"{name}_BackSlat_{bz:.2f}", (0.0, 0.19, bz), (0.38, 0.025, 0.07), mat_wood, col, bevel=0.005))


def build_brass_kettle(
    name: str,
    loc: tuple[float, float, float],
    col: bpy.types.Collection,
) -> None:
    """Build a burnished antique brass chai teapot/kettle with curved spout & bail handle."""
    mat_brass = make_solid_mat("Mat_Antique_Brass", (0.76, 0.53, 0.20), roughness=0.28, metallic=0.92)
    parent = bpy.data.objects.new(name, None)
    parent.location = Vector(loc)
    col.objects.link(parent)

    def _p(o):
        o.parent = parent
        return o

    # Lathed bulbous kettle body
    bm = bmesh.new()
    profile = [
        (0.088, 0.00), (0.098, 0.03), (0.104, 0.07), (0.095, 0.12),
        (0.076, 0.155), (0.068, 0.17), (0.072, 0.18), (0.056, 0.185),
    ]
    segs = 24
    rings = []
    for r, z in profile:
        rings.append([bm.verts.new((r * math.cos(math.tau * s / segs), r * math.sin(math.tau * s / segs), z)) for s in range(segs)])
    for r0, r1 in zip(rings, rings[1:]):
        for s in range(segs):
            sn = (s + 1) % segs
            bm.faces.new((r0[s], r0[sn], r1[sn], r1[s]))
    bm.faces.new(list(reversed(rings[0])))
    bm.faces.new(rings[-1])
    mesh = bpy.data.meshes.new(f"{name}_Body")
    bm.to_mesh(mesh)
    bm.free()
    body = bpy.data.objects.new(f"{name}_Body", mesh)
    body.data.materials.append(mat_brass)
    col.objects.link(body)
    set_smooth(body, True)
    _p(body)

    # Lid dome & finial knob
    _p(add_cylinder(f"{name}_Lid", (0.0, 0.0, 0.195), 0.062, 0.025, mat_brass, col, segs=20, r2=0.032))
    _p(add_cylinder(f"{name}_Knob", (0.0, 0.0, 0.218), 0.015, 0.022, mat_brass, col, segs=12, r2=0.010))

    # Curved gooseneck spout pointing -X
    sp_curve = bpy.data.curves.new(f"{name}_Spout", type="CURVE")
    sp_curve.dimensions = "3D"
    sp_curve.bevel_depth = 0.014
    sp_curve.bevel_resolution = 4
    sp = sp_curve.splines.new("POLY")
    pts = [(-0.085, 0.0, 0.055), (-0.135, 0.0, 0.085), (-0.165, 0.0, 0.145), (-0.182, 0.0, 0.175)]
    sp.points.add(len(pts) - 1)
    for i, p in enumerate(pts):
        sp.points[i].co = (p[0], p[1], p[2], 1.0)
    spout = bpy.data.objects.new(f"{name}_Spout", sp_curve)
    spout.data.materials.append(mat_brass)
    col.objects.link(spout)
    _p(spout)

    # Arched brass bail handle on top
    h_curve = bpy.data.curves.new(f"{name}_Handle", type="CURVE")
    h_curve.dimensions = "3D"
    h_curve.bevel_depth = 0.0075
    h_curve.bevel_resolution = 3
    hsp = h_curve.splines.new("POLY")
    h_pts = [
        (-0.072, 0.0, 0.175), (-0.082, 0.0, 0.235), (-0.045, 0.0, 0.275),
        (0.0, 0.0, 0.285), (0.045, 0.0, 0.275), (0.082, 0.0, 0.235), (0.072, 0.0, 0.175),
    ]
    hsp.points.add(len(h_pts) - 1)
    for i, p in enumerate(h_pts):
        hsp.points[i].co = (p[0], p[1], p[2], 1.0)
    handle = bpy.data.objects.new(f"{name}_Handle", h_curve)
    handle.data.materials.append(mat_brass)
    col.objects.link(handle)
    _p(handle)


def build_furniture_and_props(col: bpy.types.Collection) -> None:
    """Weathered hero café table, chairs, brass kettle, chai cup, glass tumbler, newspapers & notebook."""
    mat_table = make_pbr_mat("Mat_Cafe_TableWood", "wood_table_aged", uv_scale=(1.0, 1.0), normal_strength=1.0)
    mat_chair = make_pbr_mat("Mat_Cafe_ChairWood", "wood_table_aged", uv_scale=(1.0, 1.0), tint=(0.82, 0.78, 0.74), normal_strength=0.95)
    mat_news = make_pbr_mat("Mat_Newspaper", "paper_news", uv_scale=(1.0, 1.0), normal_strength=0.35)
    mat_notebook = make_solid_mat("Mat_Notebook_Page", (0.86, 0.81, 0.70), roughness=0.86)
    mat_cover = make_solid_mat("Mat_Notebook_Cover", (0.20, 0.16, 0.13), roughness=0.72)
    mat_cup = make_solid_mat("Mat_Ceramic_Cup", (0.76, 0.66, 0.52), roughness=0.32, coat=0.3)
    mat_tea = make_solid_mat("Mat_Chai_Liquid", (0.52, 0.30, 0.14), roughness=0.12)
    mat_glass = make_glass_mat("Mat_Chai_Tumbler", (0.90, 0.94, 0.96), roughness=0.05, transmission=0.90)
    mat_steel = make_solid_mat("Mat_Cafe_SteelJug", (0.78, 0.80, 0.82), roughness=0.22, metallic=0.92)

    # Hero foreground table centered at (0.0, 0.35, 0.0)
    tx, ty = 0.0, 0.35
    add_box("HeroTable_Top", (tx, ty, 0.72), (1.18, 0.80, 0.045), mat_table, col, bevel=0.01, tile=0.95)
    add_box("HeroTable_Apron", (tx, ty, 0.65), (1.06, 0.68, 0.09), mat_table, col, bevel=0.008, tile=1.0)
    for lx in (-0.50, 0.50):
        for ly in (-0.31, 0.31):
            add_box(f"HeroTable_Leg_{lx:.1f}_{ly:.1f}", (tx + lx, ty + ly, 0.35), (0.06, 0.06, 0.70), mat_table, col, bevel=0.006)

    # Chairs around hero table & foreground left
    build_cafe_chair("HeroChair_Left", (-0.86, 0.34, 0.0), math.radians(94.0), mat_chair, col)
    build_cafe_chair("HeroChair_Right", (0.86, 0.34, 0.0), math.radians(-92.0), mat_chair, col)
    build_cafe_chair("FGChair_Left", (-1.35, -0.05, 0.0), math.radians(150.0), mat_chair, col)

    # Hero tabletop props matching hero_chai_khana_dusk.jpg!
    build_brass_kettle("Hero_Brass_Kettle", (0.08, 0.44, 0.742), col)
    # Ceramic chai cup + handle + milky tea
    add_cylinder("Hero_ChaiCup", (-0.17, 0.32, 0.778), 0.042, 0.072, mat_cup, col, segs=18, r2=0.048)
    add_cylinder("Hero_ChaiLiquid", (-0.17, 0.32, 0.806), 0.041, 0.006, mat_tea, col, segs=16)
    # Faceted glass tumbler
    add_cylinder("Hero_GlassTumbler", (0.28, 0.38, 0.798), 0.032, 0.112, mat_glass, col, segs=12, r2=0.038)
    # Folded newspapers (NAHRABAD CHRONICLE)
    news_l = add_box("Hero_Newspaper_Left", (-0.33, 0.20, 0.752), (0.34, 0.26, 0.016), mat_news, col, bevel=0.003, tile=0.36, rot=(0, 0, 0.14))
    news_r = add_box("Hero_Newspaper_Center", (0.07, 0.12, 0.752), (0.32, 0.24, 0.016), mat_news, col, bevel=0.003, tile=0.34, rot=(0, 0, -0.18))
    # Map full newspaper front page onto top faces cleanly
    for nobj in (news_l, news_r):
        uv = nobj.data.uv_layers["UVMap"]
        for poly in nobj.data.polygons:
            if poly.normal.z > 0.5:
                for li, (u, v) in zip(poly.loop_indices, [(0, 0), (1, 0), (1, 1), (0, 1)]):
                    uv.data[li].uv = (u, v)
    # Open notebook in front of the hero on the right
    add_box("Hero_Notebook_Cover", (0.30, 0.24, 0.748), (0.28, 0.20, 0.008), mat_cover, col, rot=(0, 0, -0.10))
    add_box("Hero_Notebook_PagesL", (0.23, 0.24, 0.756), (0.13, 0.19, 0.010), mat_notebook, col, rot=(0, -0.05, -0.10))
    add_box("Hero_Notebook_PagesR", (0.37, 0.24, 0.756), (0.13, 0.19, 0.010), mat_notebook, col, rot=(0, 0.05, -0.10))

    # Background café tables, chairs, and metal tea jugs
    for idx, (bx, by) in enumerate([(-1.75, 1.55), (0.45, 1.95)]):
        add_box(f"BgTable_Top_{idx}", (bx, by, 0.72), (0.96, 0.72, 0.04), mat_table, col, bevel=0.008, tile=0.9)
        for lx in (-0.40, 0.40):
            for ly in (-0.28, 0.28):
                add_box(f"BgTable_Leg_{idx}_{lx:.1f}_{ly:.1f}", (bx + lx, by + ly, 0.35), (0.055, 0.055, 0.70), mat_table, col)
        build_cafe_chair(f"BgChair_{idx}_A", (bx - 0.65, by, 0.0), math.radians(85), mat_chair, col)
        build_cafe_chair(f"BgChair_{idx}_B", (bx + 0.65, by, 0.0), math.radians(-85), mat_chair, col)
        add_cylinder(f"BgJug_{idx}", (bx + 0.12, by + 0.05, 0.82), 0.052, 0.16, mat_steel, col, segs=14, r2=0.044)
        add_cylinder(f"BgCup_{idx}", (bx - 0.14, by - 0.06, 0.775), 0.036, 0.065, mat_cup, col, segs=12)


def _pose_seated_across_table(arm: bpy.types.Object, lean_fwd: float = 12.0, hand_inward: float = 24.0) -> None:
    """Pose Adeel's 163-bone rig seated at the café table using armature-space axes (bone-roll safe)."""
    if arm.animation_data:
        arm.animation_data_clear()
    # Drop character onto the 0.45m chair seat
    arm.location.z -= 0.42
    # Seated thighs & shins (character faces -Y, rest legs point -Z; right-handed -X swings -Z forward toward -Y)
    pose_bone_armature_axis(arm, "upperleg01.L", (1, 0, 0), -86, reset=True)
    pose_bone_armature_axis(arm, "upperleg01.R", (1, 0, 0), -86, reset=True)
    pose_bone_armature_axis(arm, "lowerleg01.L", (1, 0, 0), 84, reset=True)
    pose_bone_armature_axis(arm, "lowerleg01.R", (1, 0, 0), 84, reset=True)
    # Gentle forward conversational torso lean toward the table (-Y; right-handed +X tilts +Z toward -Y)
    pose_bone_armature_axis(arm, "spine05", (1, 0, 0), lean_fwd * 0.45, reset=True)
    pose_bone_armature_axis(arm, "spine04", (1, 0, 0), lean_fwd * 0.35, reset=True)
    pose_bone_armature_axis(arm, "spine03", (1, 0, 0), lean_fwd * 0.25, reset=True)
    pose_bone_armature_axis(arm, "neck01", (1, 0, 0), -lean_fwd * 0.55, reset=True)
    pose_bone_armature_axis(arm, "head", (1, 0, 0), -4, reset=True)
    # Lower upper arms from A-pose toward sides, then rest elbows/forearms naturally on the tabletop
    pose_bone_armature_axis(arm, "upperarm01.L", (0, 1, 0), 50, reset=True)
    pose_bone_armature_axis(arm, "upperarm01.L", (1, 0, 0), -16)
    pose_bone_armature_axis(arm, "upperarm01.R", (0, 1, 0), -50, reset=True)
    pose_bone_armature_axis(arm, "upperarm01.R", (1, 0, 0), -16)
    # Rest forearms gently forward and inward onto the table surface
    pose_bone_armature_axis(arm, "lowerarm01.L", (1, 0, 0), -18, reset=True)
    pose_bone_armature_axis(arm, "lowerarm01.L", (0, 0, 1), -hand_inward)
    pose_bone_armature_axis(arm, "lowerarm01.R", (1, 0, 0), -18, reset=True)
    pose_bone_armature_axis(arm, "lowerarm01.R", (0, 0, 1), hand_inward)


def _add_salt_and_pepper_beard(arm: bpy.types.Object, col: bpy.types.Collection) -> list[bpy.types.Object]:
    """Attach a sculpted salt-and-pepper beard & moustache to the older companion's head bone."""
    mat_beard = make_solid_mat("Mat_Older_SaltPepperBeard", (0.14, 0.135, 0.13), roughness=0.88)
    mat_silver = make_solid_mat("Mat_Older_SilverStreak", (0.48, 0.47, 0.45), roughness=0.82)
    head_bone = arm.pose.bones.get("head")
    if head_bone is None:
        return []
    head_world = arm.matrix_world @ head_bone.matrix
    created = []
    rng = random.Random(99)

    # Full sculpted jaw/chin beard + cheek stubble + moustache in head-local coordinates
    # In MakeHuman/Adeel head bone space: +Y is up, -Z is forward (face), +X is left
    beard_blobs = [
        # Chin & full lower jaw beard
        ((0.0, -0.048, -0.078), (0.048, 0.042, 0.046), mat_beard),
        ((-0.036, -0.036, -0.062), (0.032, 0.036, 0.038), mat_beard),
        ((0.036, -0.036, -0.062), (0.032, 0.036, 0.038), mat_beard),
        ((-0.054, -0.012, -0.034), (0.024, 0.038, 0.034), mat_beard),
        ((0.054, -0.012, -0.034), (0.024, 0.038, 0.034), mat_beard),
        # Moustache
        ((-0.018, -0.012, -0.098), (0.022, 0.011, 0.014), mat_silver),
        ((0.018, -0.012, -0.098), (0.022, 0.011, 0.014), mat_silver),
        # Silver-grey beard highlights along chin & jaw
        ((0.0, -0.058, -0.086), (0.028, 0.022, 0.024), mat_silver),
        ((-0.028, -0.046, -0.072), (0.020, 0.020, 0.022), mat_silver),
        ((0.028, -0.046, -0.072), (0.020, 0.020, 0.022), mat_silver),
    ]
    # Place salt-and-pepper beard in world-oriented head space (older companion faces +X)
    head_pb = arm.pose.bones.get("head")
    if head_pb is None:
        return []
    head_w = arm.matrix_world @ head_pb.head
    fwd = (arm.matrix_world.to_3x3() @ Vector((0.0, -1.0, 0.0))).normalized()
    right = (arm.matrix_world.to_3x3() @ Vector((1.0, 0.0, 0.0))).normalized()
    up = Vector((0.0, 0.0, 1.0))
    world_blobs = [
        (fwd * 0.082 - up * 0.020, (0.044, 0.048, 0.052), mat_beard),
        (fwd * 0.090 - up * 0.028, (0.032, 0.038, 0.038), mat_silver),
        (fwd * 0.056 + right * 0.046 - up * 0.008, (0.036, 0.034, 0.044), mat_beard),
        (fwd * 0.056 - right * 0.046 - up * 0.008, (0.036, 0.034, 0.044), mat_beard),
        (fwd * 0.092 + up * 0.010, (0.016, 0.038, 0.013), mat_silver),
    ]
    for idx, (w_off, scale_v, mat) in enumerate(world_blobs):
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=2, radius=1.0)
        for v in bm.verts:
            jitter = 1.0 + rng.uniform(-0.14, 0.14)
            v.co = Vector((v.co.x * scale_v[0] * jitter, v.co.y * scale_v[1] * jitter, v.co.z * scale_v[2] * jitter))
        mesh = bpy.data.meshes.new(f"OlderMan_Beard_{idx}")
        bm.to_mesh(mesh)
        bm.free()
        obj = bpy.data.objects.new(f"OlderMan_Beard_{idx}", mesh)
        obj.location = head_w + w_off
        obj.data.materials.append(mat)
        col.objects.link(obj)
        set_smooth(obj, True)
        created.append(obj)
    return created


def build_cafe_characters(col: bpy.types.Collection) -> None:
    """Place the merged PR #26 hero on the right and an older bearded companion on the left."""
    # 1. Merged PR #26 Hero Character (right side, facing -X across the table)
    hero_arm, hero_meshes = append_hero_character(
        col=col,
        name_prefix="CafeHero",
        loc=(0.76, 0.34, 0.0),
        rot_z=math.radians(-92.0),
    )
    _pose_seated_across_table(hero_arm, lean_fwd=15.0, hand_inward=28.0)
    bake_posed_meshes(hero_arm, hero_meshes, decimate_ratio=0.55)

    # 2. Older bearded companion (left side, facing +X across the table)
    old_arm, old_meshes = append_hero_character(
        col=col,
        name_prefix="OlderCompanion",
        loc=(-0.76, 0.34, 0.0),
        rot_z=math.radians(92.0),
    )
    # Remove glasses from older companion and restyle shirt to deep weathered slate-blue cotton
    mat_slate_shirt = make_solid_mat("Mat_Older_SlateShirt", (0.09, 0.13, 0.18), roughness=0.88)
    mat_silver_hair = make_solid_mat("Mat_Older_Hair", (0.14, 0.14, 0.15), roughness=0.72)
    kept_meshes = []
    for obj in old_meshes:
        if "Glasses" in obj.name:
            bpy.data.objects.remove(obj, do_unlink=True)
            continue
        if "LinenShirt" in obj.name:
            obj.data.materials.clear()
            obj.data.materials.append(mat_slate_shirt)
        elif "Hair_" in obj.name:
            for si, m in enumerate(obj.data.materials):
                if m and m.use_nodes:
                    mc = m.copy()
                    bsdf = mc.node_tree.nodes.get("Principled BSDF")
                    if bsdf and not bsdf.inputs["Base Color"].is_linked:
                        bsdf.inputs["Base Color"].default_value = (0.16, 0.16, 0.17, 1.0)
                    obj.data.materials[si] = mc
            if not obj.data.materials:
                obj.data.materials.append(mat_silver_hair)
        kept_meshes.append(obj)

    _pose_seated_across_table(old_arm, lean_fwd=12.0, hand_inward=20.0)
    bpy.context.view_layer.update()
    # Keep older companion's natural photoreal Adeel face + stubble mesh (no blocky clay beard blobs)
    bake_posed_meshes(old_arm, kept_meshes, decimate_ratio=0.50)


def build_dusk_exterior_street(col: bpy.types.Collection) -> None:
    """Blue-hour dusk street visible through the two arched doorways with glowing auto-rickshaws."""
    mat_asphalt = make_pbr_mat("Mat_Dusk_Asphalt", "asphalt_worn", uv_scale=(1.0, 1.0), tint=(0.55, 0.62, 0.78))
    mat_bldg = make_pbr_mat("Mat_Dusk_Bldg", "plaster_peeling", uv_scale=(1.0, 1.0), tint=(0.45, 0.50, 0.62))
    mat_brick = make_pbr_mat("Mat_Dusk_Brick", "brick_aged", uv_scale=(1.0, 1.0), tint=(0.48, 0.46, 0.54))
    mat_shop_glow = make_emissive_mat("Mat_Dusk_ShopGlow", (1.0, 0.66, 0.28), strength=2.2)
    mat_lamp = make_emissive_mat("Mat_Dusk_Streetlamp", (1.0, 0.68, 0.28), strength=18.0)

    # Exterior road & sidewalk outside Y = 3.3..26.0
    add_box("Dusk_Street_Ground", (0.8, 14.5, -0.06), (22.0, 24.0, 0.12), mat_asphalt, col, tile=3.5)

    # Silhouetted dusk Nahrabad buildings across the lane (subtle warm shop lanterns, no flat white boxes!)
    for idx, (bx, by, sx, sy, sz, mat) in enumerate([
        (-2.2, 13.5, 4.5, 6.0, 8.5, mat_bldg),
        (0.4, 18.5, 5.2, 6.0, 9.2, mat_brick),
        (4.2, 12.0, 4.8, 6.5, 8.8, mat_bldg),
        (3.8, 19.5, 5.0, 6.0, 9.8, mat_brick),
    ]):
        add_box(f"Dusk_Bldg_{idx}", (bx, by, sz * 0.5), (sx, sy, sz), mat, col, tile=3.2)
        # Small warm hanging lantern + dark awning on distant dusk shopfront
        add_cylinder(f"Dusk_ShopLantern_{idx}", (bx, by - sy * 0.5 - 0.15, 2.25), 0.14, 0.22, mat_shop_glow, col, segs=12)
        add_box(f"Dusk_ShopAwning_{idx}", (bx, by - sy * 0.5 - 0.35, 2.60), (sx * 0.72, 0.70, 0.08), mat_bldg, col)

    # Glowing streetlamp orbs in twilight distance
    for idx, (lx, ly, lz) in enumerate([(0.35, 13.8, 4.2), (2.45, 11.5, 4.0)]):
        add_cylinder(f"Dusk_LampGlow_{idx}", (lx, ly, lz), 0.14, 0.14, mat_lamp, col, segs=12)

    # Three auto-rickshaws outside in the blue-hour dusk with glowing headlights!
    build_rickshaw("Dusk_Rickshaw_Left", (-0.65, 8.8, 0.0), math.radians(10.0), col, headlights_on=True)
    build_rickshaw("Dusk_Rickshaw_Center", (0.38, 10.6, 0.0), math.radians(-8.0), col, headlights_on=True)
    build_rickshaw("Dusk_Rickshaw_Right", (2.35, 7.8, 0.0), math.radians(-38.0), col, headlights_on=True)


def setup_dusk_lighting_and_camera(scene: bpy.types.Scene, width: int, height: int, samples: int) -> None:
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 8
    scene.cycles.diffuse_bounces = 4
    scene.cycles.glossy_bounces = 3
    scene.cycles.transmission_bounces = 6
    scene.render.resolution_x = width
    scene.render.resolution_y = height
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"

    scene.view_settings.view_transform = "AgX"
    try:
        scene.view_settings.look = "AgX - Medium High Contrast"
    except TypeError:
        pass
    scene.view_settings.exposure = -0.45

    # Deep blue-hour dusk sky outside the arched doorways
    world = bpy.data.worlds.new("Nahrabad_Dusk")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputWorld")
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Color"].default_value = (0.032, 0.082, 0.20, 1.0)
    bg.inputs["Strength"].default_value = 3.2
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])

    col_lights = new_collection("Lights_And_Cameras")

    # Warm amber pendant lights inside the café (moody golden pools vs cool blue dusk exterior!)
    for idx, (lx, ly, lz, energy) in enumerate([
        (-1.02, 1.48, 2.08, 125.0),
        (0.62, 1.62, 2.24, 135.0),
    ]):
        ld = bpy.data.lights.new(f"Cafe_WarmPendant_{idx}", type="POINT")
        ld.energy = energy
        ld.color = (1.0, 0.58, 0.20)
        ld.shadow_soft_size = 0.24
        lo = bpy.data.objects.new(f"Cafe_WarmPendant_{idx}", ld)
        lo.location = (lx, ly, lz)
        col_lights.objects.link(lo)

    # Subtle warm overhead table key for faces & brass kettle without flattening shadows
    key_d = bpy.data.lights.new("Cafe_TableKey", type="AREA")
    key_d.energy = 38.0
    key_d.color = (1.0, 0.68, 0.32)
    key_d.size = 0.9
    key_o = bpy.data.objects.new("Cafe_TableKey", key_d)
    key_o.location = (0.0, -0.35, 2.25)
    key_o.rotation_euler = Euler((math.radians(22), 0.0, 0.0))
    col_lights.objects.link(key_o)

    # Cool blue-hour rim/portal light entering from the dusk doorways
    rim_d = bpy.data.lights.new("Dusk_PortalRim", type="AREA")
    rim_d.energy = 85.0
    rim_d.color = (0.24, 0.48, 0.96)
    rim_d.size = 3.2
    rim_o = bpy.data.objects.new("Dusk_PortalRim", rim_d)
    rim_o.location = (0.65, 3.65, 1.75)
    rim_o.rotation_euler = Euler((math.radians(-78), 0.0, 0.0))
    col_lights.objects.link(rim_o)

    # Cinematic 33mm camera framing both pendant lamps, both full carved Mughal arch doorways, and both seated men
    cam_d = bpy.data.cameras.new("Cam_Cafe_Dusk")
    cam_d.lens = 33.0
    cam_d.sensor_width = 36.0
    cam_d.dof.use_dof = True
    cam_d.dof.focus_distance = 2.65
    cam_d.dof.aperture_fstop = 2.6
    cam = bpy.data.objects.new("Cam_Cafe_Dusk", cam_d)
    cam.location = Vector((0.04, -2.32, 1.24))
    direction = Vector((0.12, 0.85, 1.32)) - cam.location
    cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    col_lights.objects.link(cam)
    scene.camera = cam


def export_cafe_glb(display_cols: list[bpy.types.Collection], out_dir: Path) -> None:
    optimize_images_for_web_glb(max_dim=768)
    bpy.ops.object.select_all(action="DESELECT")
    objs = [o for c in display_cols for o in c.objects if o.type in {"MESH", "CURVE"}]
    for o in objs:
        o.select_set(True)
    if objs:
        bpy.context.view_layer.objects.active = objs[0]
        bpy.ops.export_scene.gltf(
            filepath=str(out_dir / "nahrabad_cafe_dusk.glb"),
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
    size_mb = (out_dir / "nahrabad_cafe_dusk.glb").stat().st_size / (1024 * 1024)
    print(f"Exported nahrabad_cafe_dusk.glb ({size_mb:.2f} MB)")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", type=int, default=64)
    parser.add_argument("--width", type=int, default=1344)
    parser.add_argument("--height", type=int, default=756)
    parser.add_argument("--output", type=Path, default=OUT_DIR)
    parser.add_argument("--no-render", action="store_true")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
    args.output.mkdir(parents=True, exist_ok=True)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene

    col_room = new_collection("01_Cafe_Architecture")
    col_props = new_collection("02_Furniture_And_Props")
    col_chars = new_collection("03_Hero_And_Companion")
    col_ext = new_collection("04_Dusk_Exterior_Street")

    build_cafe_room(col_room)
    build_furniture_and_props(col_props)
    build_cafe_characters(col_chars)
    build_dusk_exterior_street(col_ext)
    setup_dusk_lighting_and_camera(scene, args.width, args.height, args.samples)

    bpy.ops.file.pack_all()
    bpy.ops.wm.save_as_mainfile(filepath=str(args.output / "nahrabad_cafe_dusk.blend"))

    export_cafe_glb([col_room, col_props, col_chars, col_ext], args.output)

    if not args.no_render:
        scene.render.filepath = str(args.output / "nahrabad_cafe_dusk.png")
        bpy.ops.render.render(write_still=True)
        print(f"Rendered {scene.render.filepath}")


if __name__ == "__main__":
    main()
