"""Export or render the editable Nahrabad citizen from a headless Blender session."""

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path
from stat import S_IWGRP, S_IWOTH, S_IWUSR
from tempfile import TemporaryDirectory

import bpy

CAMERAS = ("Front", "ThreeQuarter", "Profile", "Portrait")
HERO_CAMERAS = ("GoldenHour", "DuskTeaHouse")
ASSET = "nahrabad-citizen-01"
HERO = "nahrabad-hero-01"
REPO = Path(__file__).resolve().parents[2]
SUBSURFACE_MAP = "Citizen_Skin_Subsurface.png"


def render(out, views, percent, samples, asset=ASSET):
    scene = bpy.context.scene
    scene.render.resolution_percentage = percent
    scene.cycles.samples = samples
    for camera in views:
        scene.camera = bpy.data.objects[camera]
        if asset == HERO:
            cinematic = camera in HERO_CAMERAS
            scene.render.resolution_x, scene.render.resolution_y = (1440, 900) if cinematic else (960, 1200)
            for lighting in ("Studio", *HERO_CAMERAS):
                bpy.data.collections[f"Hero lighting · {lighting}"].hide_render = lighting != (
                    camera if cinematic else "Studio"
                )
        scene.render.filepath = str(out / f"{asset}-{camera.lower()}.png")
        bpy.ops.render.render(write_still=True)


def linked_images(socket):
    for link in socket.links:
        node = link.from_node
        if node.type == "TEX_IMAGE":
            yield node.image
        else:
            for upstream in node.inputs:
                yield from linked_images(upstream)


def subsurface_png():
    image = bpy.data.images.get(SUBSURFACE_MAP)
    if image is None:
        raise ValueError(f"Missing subsurface image: {SUBSURFACE_MAP}")
    packed = image.packed_file
    if packed:
        data = packed.data
    else:
        path = Path(bpy.path.abspath(image.filepath, library=image.library))
        try:
            data = path.read_bytes()
        except OSError as exc:
            raise ValueError(f"Cannot read subsurface image: {path}") from exc
    if not data.startswith(b"\x89PNG\r\n\x1a\n") or tuple(image.size) != (2048, 2048):
        raise ValueError(f"Expected a 2048 × 2048 PNG for {SUBSURFACE_MAP}")
    return data


def publish_exports(stage, out, files):
    backups = stage / "previous"
    existing = set()
    for relative in files:
        destination = out / relative
        destination.parent.mkdir(exist_ok=True)
        if destination.is_dir():
            raise IsADirectoryError(destination)
        if destination.exists() or destination.is_symlink():
            if not destination.lstat().st_mode & (S_IWUSR | S_IWGRP | S_IWOTH):
                raise PermissionError(f"Export destination is read-only: {destination}")
            backup = backups / relative
            backup.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(destination, backup, follow_symlinks=False)
            existing.add(relative)
    installed = []
    try:
        for relative in files:
            (stage / relative).replace(out / relative)
            installed.append(relative)
    except OSError as exc:
        for relative in reversed(installed):
            try:
                if relative in existing:
                    (backups / relative).replace(out / relative)
                else:
                    (out / relative).unlink()
            except OSError as rollback_error:
                exc.add_note(f"Could not roll back {out / relative}: {rollback_error}")
        raise


def export(out, formats, asset=ASSET):
    if not bpy.data.filepath:
        raise ValueError("Open a saved .blend before exporting.")
    source = Path(bpy.data.filepath).resolve()
    if source.is_relative_to(REPO):
        source = source.relative_to(REPO)
    scatter_png = subsurface_png() if asset == ASSET else None
    scene = bpy.context.scene
    scene.frame_set(1)
    objects = list(bpy.data.collections["CHARACTER"].all_objects)
    meshes = [obj for obj in objects if obj.type == "MESH"]
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    rig, = [obj for obj in objects if obj.type == "ARMATURE"]
    bpy.context.view_layer.objects.active = rig
    if asset == HERO:
        for track in rig.animation_data.nla_tracks:
            track.mute = False
    triangles = 0
    for obj in meshes:
        obj.data.calc_loop_triangles()
        triangles += len(obj.data.loop_triangles)
        for vertex in obj.data.vertices:
            total = sum(group.weight for group in vertex.groups)
            if abs(total - 1.0) > 1e-5 or len(vertex.groups) > 4:
                raise ValueError(f"{obj.name}/{vertex.index} has invalid skin weights: {total}")
    data = {
        "id": asset,
        "source": source.as_posix(),
        "author": "SOCIETY character workstream; anatomy, iris, weights and target deltas derived from MakeHuman",
        "license": {
            "third_party": "CC0-1.0 (MakeHuman data, see assets/characters/source/makehuman-cc0.zip)",
            "original_work": "SOCIETY project asset; no separate license asserted",
        },
        "export_formats": formats,
        "skin_subsurface_weight_map": f"textures/{SUBSURFACE_MAP}",
        "polycount": {"triangles": triangles, "vertices_before_uv_splits": sum(len(m.data.vertices) for m in meshes)},
        "lods": [{"level": 0, "triangles": triangles}],
        "scale_cm": round(float(rig["height_m"]) * 100, 1),
        "pivot": "Ground plane between shoes, +Z up and -Y forward in Blender",
        "collision": "None supplied; gameplay capsule belongs to the engine character",
    }
    if asset == HERO:
        data["author"] = "SOCIETY character workstream; adapted from the owner citizen bundle"
        data["license"]["third_party"] = rig["source_license"]
        data["source_bundle_asset"] = rig["source_bundle_asset"]
        data["source_bundle_sha256"] = rig["source_bundle_sha256"]
        del data["skin_subsurface_weight_map"]
    with TemporaryDirectory(dir=out) as directory:
        stage = Path(directory)
        metadata = Path("metadata") / f"{asset}.json"
        (stage / metadata.parent).mkdir()
        (stage / metadata).write_text(json.dumps(data, indent=2) + "\n")
        outputs = [metadata]
        if scatter_png is not None:
            sidecar = Path(data["skin_subsurface_weight_map"])
            (stage / sidecar.parent).mkdir()
            (stage / sidecar).write_bytes(scatter_png)
            outputs.insert(0, sidecar)
        for fmt in dict.fromkeys(formats):
            filename = f"{asset}.{fmt}"
            path = str(stage / filename)
            if fmt == "glb":
                result = bpy.ops.export_scene.gltf(
                    filepath=path, export_format="GLB", use_selection=True,
                    export_animation_mode="NLA_TRACKS", export_apply=False, export_extras=True,
                    export_vertex_color="MATERIAL",
                )
            else:
                result = bpy.ops.export_scene.fbx(
                    filepath=path, use_selection=True, object_types={"ARMATURE", "MESH"},
                    axis_forward="-Y", axis_up="Z", apply_unit_scale=True, apply_scale_options="FBX_SCALE_UNITS",
                    use_mesh_modifiers=False, add_leaf_bones=False, bake_anim_use_nla_strips=True,
                    bake_anim_use_all_actions=False, path_mode="COPY", embed_textures=True,
                )
            if "FINISHED" not in result or not (stage / filename).is_file():
                raise RuntimeError(f"{fmt.upper()} export did not finish")
            outputs.append(Path(filename))
        # The verifier resets its scene on import, so run it in a separate Blender process.
        subprocess.run([
            bpy.app.binary_path, "-b", "--factory-startup", "--python-exit-code", "1",
            "--python", str(Path(__file__).resolve()), "--", "--out", str(stage), "--asset", asset,
            "verify", "--formats", *formats,
        ], check=True)
        publish_exports(stage, out, outputs)
    print(f"Exported {asset}: {len(meshes)} skinned meshes, {triangles} triangles")


def verify_hero(fmt, rig, meshes):
    assert len(rig.data.bones) == 20, "Owner deform rig did not survive export"
    body, = [obj for obj in meshes if obj.name.startswith("Hero_Body") and obj.data.shape_keys]
    keys = body.data.shape_keys.key_blocks
    assert {"slim", "broad"} <= set(keys.keys())
    assert all(any((a.co - b.co).length > .001 for a, b in zip(keys[name].data, keys[0].data))
               for name in ("slim", "broad")), "Body shape variants were lost"
    for clip in ("Idle", "Walk", "Sit"):
        assert any(clip in action.name for action in bpy.data.actions), f"{fmt}: {clip} missing"
    glasses, = [obj for obj in meshes if obj.name.startswith("Hero_Glasses")]
    for vertex in glasses.data.vertices:
        assert len(vertex.groups) == 1 and glasses.vertex_groups[vertex.groups[0].group].name == "Head"
    assert body.data.color_attributes.active_color, "Hero vertex paint missing"


def verify(out, formats, asset=ASSET):
    metadata = json.loads((out / "metadata" / f"{asset}.json").read_text())
    if asset == ASSET:
        scatter = bpy.data.images.load(str(out / metadata["skin_subsurface_weight_map"]))
        assert tuple(scatter.size) == (2048, 2048), "Subsurface weight map missing or invalid"
    for fmt in formats:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        args = {"filepath": str(out / f"{asset}.{fmt}")}
        if fmt == "glb":
            bpy.ops.import_scene.gltf(**args)
        else:
            bpy.ops.import_scene.fbx(**args)
        rig, = [obj for obj in bpy.data.objects if obj.type == "ARMATURE"]
        meshes = [obj for obj in bpy.context.scene.objects if obj.type == "MESH" and
                  not any(c.name == "glTF_not_exported" for c in obj.users_collection)]
        assert not any(obj.type in ("LIGHT", "CAMERA") or obj.name.startswith("Body_Fitting")
                       for obj in bpy.data.objects), "Authoring/studio objects leaked into export"
        assert all(any(m.type == "ARMATURE" and m.object == rig for m in obj.modifiers) for obj in meshes)
        for obj in meshes:
            obj.data.calc_loop_triangles()
        triangles = sum(len(obj.data.loop_triangles) for obj in meshes)
        assert triangles == metadata["polycount"]["triangles"]
        extremes = [(obj.matrix_world @ v.co).z for obj in meshes for v in obj.data.vertices]
        foot = min(extremes)
        assert abs(foot) < .003, foot
        if asset == HERO:
            assert abs(max(extremes) * 100 - metadata["scale_cm"]) < 1.0, max(extremes)
            verify_hero(fmt, rig, meshes)
            print(f"Verified {fmt.upper()} hero: {len(meshes)} skinned meshes, {len(rig.data.bones)} bones, "
                  f"{triangles} triangles, slim/broad morphs, Idle/Walk/Sit and head-bound glasses")
            continue
        assert len(rig.data.bones) >= 70
        body, = [obj for obj in meshes if obj.name.startswith("Body") and obj.data.shape_keys]
        height = max((body.matrix_world @ v.co).z for v in body.data.vertices)
        assert abs(height * 100 - metadata["scale_cm"]) < 1.0, height
        skin_mat = body.data.materials[0]
        skin = skin_mat.node_tree.nodes.get("Principled BSDF")
        if fmt == "fbx":
            r, g, b = skin.inputs["Base Color"].default_value[:3]
            assert 0 < b < g < r < .5, f"FBX skin diffuse is not brown: {(r, g, b)}"
            print(f"FBX skin base colour (linear RGB): ({r:.4f}, {g:.4f}, {b:.4f})")
        else:
            with Path(args["filepath"]).open("rb") as glb:
                glb.seek(12)
                json_size = int.from_bytes(glb.read(4), "little")
                assert glb.read(4) == b"JSON", "GLB is missing its JSON chunk"
                materials = json.loads(glb.read(json_size))["materials"]
            material, = [mat for mat in materials if mat["name"] == skin_mat.name]
            assert "metallicRoughnessTexture" in material["pbrMetallicRoughness"], "GLB skin roughness map missing"
        for channel in ("Base Color", "Roughness", "Normal"):
            assert any(image.packed_file and tuple(image.size) == (2048, 2048)
                       for image in linked_images(skin.inputs[channel])), (
                f"{fmt}: skin {channel} texture was not re-imported"
            )
        for name in ("Hair_SweptCrop_Cards", "Hair_SweptCrop_Base"):
            groom, = [obj for obj in meshes if obj.name.startswith(name)]
            nodes = groom.data.materials[0].node_tree.nodes
            alpha = nodes.get("Principled BSDF").inputs["Alpha"]
            assert any(image.packed_file and image.channels == 4 for image in linked_images(alpha)), (
                f"{fmt}: {name} RGBA texture was not re-imported into alpha"
            )
        keys = body.data.shape_keys.key_blocks
        assert {"Blink_L", "Blink_R", "Smile", "Nose_Projection", "Chin_Width"} <= set(keys.keys())
        assert all(any((a.co - b.co).length > .001 for a, b in zip(key.data, keys[0].data))
                   for key in list(keys)[1:]), "A facial morph did not survive export"
        for side in ("L", "R"):
            brow, = [obj for obj in meshes if obj.name.startswith(f"Brows_{side}") and obj.data.shape_keys]
            brow_keys = brow.data.shape_keys.key_blocks
            raise_key = brow_keys[f"Brow_Inner_Up_{side}"]
            assert any((a.co - b.co).length > .001 for a, b in zip(raise_key.data, brow_keys[0].data)), (
                f"{side} brow raise did not survive export"
            )
        if fmt == "fbx":
            color = body.data.color_attributes.active_color
            assert color and any(.05 < c.color[1] < c.color[0] for c in color.data), "Complexion attribute missing"
        assert any(image.size[0] == 1024 and image.packed_file for image in bpy.data.images), "Iris not embedded"
        assert any("Idle_Loop" in action.name for action in bpy.data.actions), "Idle animation missing"
        print(f"Verified {fmt.upper()}: {len(meshes)} skinned meshes, {len(rig.data.bones)} bones, "
              f"{triangles} triangles, {len(keys) - 1} facial morphs, linked brow geometry, idle, embedded iris, "
              "skin albedo/roughness/normal and hair alpha; subsurface weight sidecar")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--asset", choices=(ASSET, HERO), default=ASSET)
    sub = parser.add_subparsers(dest="action", required=True)
    images = sub.add_parser("render")
    images.add_argument("--views", nargs="+", choices=(*CAMERAS, *HERO_CAMERAS), default=CAMERAS)
    images.add_argument("--percent", type=int, default=100)
    images.add_argument("--samples", type=int, default=32)
    runtime = sub.add_parser("export")
    check = sub.add_parser("verify")
    for action in (runtime, check):
        action.add_argument("--formats", nargs="+", choices=("glb", "fbx"), default=("glb", "fbx"))
    options = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    if options.action == "render" and options.asset != HERO and any(v in HERO_CAMERAS for v in options.views):
        parser.error("GoldenHour and DuskTeaHouse are available only for nahrabad-hero-01")
    out = options.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if options.action == "render":
        render(out, options.views, options.percent, options.samples, options.asset)
    elif options.action == "export":
        export(out, options.formats, options.asset)
    else:
        verify(out, options.formats, options.asset)


if __name__ == "__main__":
    main()
