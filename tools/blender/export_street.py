"""Export the open Nahrabad street to display and collision GLBs."""

import argparse
import sys
from collections import defaultdict
from pathlib import Path
from statistics import median

import bmesh
import bpy


OUT = Path(__file__).resolve().parents[2] / "assets" / "blender"
MODULES = {
    "01": "street",
    "02": "house_17",
    "03": "tea_house",
    "04": "lane_depth",
    "05": "furniture_planting",
    "06": "street_fixtures",
}
PROXY_SOURCES = {
    "Continuous asphalt road", "Paving foundation", "Opposite footway",
    "Building shell", "Courtyard return wall", "Distant end building",
    "Far junction apron", "Recessed stone threshold", "Cafe entrance step",
}


def uv0(obj):
    data = obj.data
    uv = data.uv_layers.get("UVMap") or data.uv_layers.new(name="UVMap")
    normal_matrix = obj.matrix_world.to_3x3().inverted().transposed()
    for face in data.polygons:
        normal = normal_matrix @ face.normal
        axis = max(range(3), key=lambda i: abs(normal[i]))
        u, v = [i for i in range(3) if i != axis]
        for index in face.loop_indices:
            co = obj.matrix_world @ data.vertices[data.loops[index].vertex_index].co
            uv.data[index].uv = (co[u], co[v])


def select(objects):
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]


def write(path, materials):
    bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB",
                             use_selection=True, export_yup=True,
                             export_materials=materials,
                             export_extras=True, export_animations=False)


def top_z(obj):
    return max((obj.matrix_world @ vertex.co).z for vertex in obj.data.vertices)


def proxy(source, index):
    obj = source.copy()
    obj.data = source.data.copy()
    obj.name = f"collision_{index:02d}_{source.name.lower().replace(' ', '_')}"
    obj.modifiers.clear()
    obj.data.materials.clear()
    obj["asset_role"] = "collision"
    bpy.context.scene.collection.objects.link(obj)
    return obj


def paving_proxies(footway):
    rows = defaultdict(list)
    for obj in footway.objects:
        if obj.name.partition(".")[0] == "Stone flag":
            rows[obj.location.y].append(obj)
    floor = top_z(footway.objects["Paving foundation"])
    proxies = []
    for index, row in enumerate(row for _, row in sorted(rows.items())):
        points = [tile.matrix_world @ v.co for tile in row for v in tile.data.vertices]
        low = (min(p.x for p in points), min(p.y for p in points), floor)
        high = (max(p.x for p in points), max(p.y for p in points), median(top_z(tile) for tile in row))
        name = f"collision_paving_row_{index:02d}"
        mesh = bpy.data.meshes.new(name)
        cube = bmesh.new()
        bmesh.ops.create_cube(cube, size=1)
        cube.to_mesh(mesh)
        cube.free()
        obj = bpy.data.objects.new(name, mesh)
        obj.location = [(a + b) / 2 for a, b in zip(low, high)]
        obj.scale = [b - a for a, b in zip(low, high)]
        obj["asset_role"] = "collision"
        bpy.context.scene.collection.objects.link(obj)
        proxies.append(obj)
    return proxies


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=OUT)
    args = parser.parse_args(sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else [])
    args.output.mkdir(parents=True, exist_ok=True)
    modules = {c.name[:2]: c for c in bpy.context.scene.collection.children if c.name[:2] in MODULES}
    if modules.keys() != MODULES.keys():
        raise ValueError("Open nahrabad_street.blend before running this script")

    sources = [o for c in modules.values() for o in c.objects
               if o.name.partition(".")[0] in PROXY_SOURCES]
    proxies = [proxy(o, i) for i, o in enumerate(sorted(sources, key=lambda o: o.name))]
    proxies.extend(paving_proxies(modules["01"]))
    select(proxies)
    write(args.output / "nahrabad_street_collision.glb", "NONE")

    for material in bpy.data.materials:
        if not material.use_nodes:
            continue
        tree = material.node_tree
        shader = tree.nodes.get("Principled BSDF")
        if shader:
            for key in ("Base Color", "Normal"):
                for link in list(shader.inputs[key].links):
                    tree.links.remove(link)

    groups = []
    for key, module in sorted(modules.items()):
        select([o for o in module.objects if o.type in {"MESH", "CURVE", "FONT"}])
        bpy.ops.object.convert(target="MESH")
        for obj in bpy.context.selected_objects:
            uv0(obj)
        bpy.ops.object.join()
        obj = bpy.context.object
        obj.name = "nahrabad_" + MODULES[key]
        obj["asset_role"] = "display"
        obj["location_name"] = "Nahrabad, Republic of Daryastan"
        groups.append(obj)
    select(groups)
    write(args.output / "nahrabad_street.glb", "EXPORT")
    print(f"Nahrabad export: {len(groups)} display modules, {len(proxies)} collision meshes")


if __name__ == "__main__":
    main()
