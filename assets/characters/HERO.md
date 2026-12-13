# Nahrabad hero: owner asset comparison

The five candidates were rendered in Blender 4.5 using the same studio floor, four area lights, AgX transform, three-quarter and portrait cameras. The owner GLBs were shown at rig rest and aligned to the studio floor without rescaling.

| Candidate | Triangles | Appearance under the matched rig |
| --- | ---: | --- |
| Adeel Mehran | 76,856 | Most natural face, lids and ears; textured skin and strand-card hair. The fitted kurta and folded trousers have more construction and drape than the owner options. The face still reads stylized in a close-up. |
| Shalwar kameez | 24,160 | Long plain tunic and loose trousers; strongest traditional silhouette but the least suitable cut for the reference shirt. |
| Smart casual | 22,816 | Easy-to-read shirt and trouser silhouette with exposed forearms, close to the reference. Simplified shoes, sleeve joins and collar/placket. Selected as the hero base. |
| Formal jacket | 24,912 | Clear jacket, tie and layered business silhouette, but not suitable for the reference's informal linen shirt. |
| Workshop workwear | 23,484 | Best workwear read, with belt, cargo pockets and dark shoes. Flared sleeves and applied chest details are less suitable for the younger lead. |

The four owner exports share the same stylized face and A-pose proportions: smooth facial planes, simplified ears, large-looking eyes and a single molded hair cap. Each is approximately 1.745 m tall with a 0.906 m A-pose span, and triangulated into one material-partitioned skinned mesh. Each has 20 joints, the supplied Idle/Walk/Sit clips and slim/broad body morphs. They use material factors and vertex colors, no image textures. These are interchange assets, not evidence of subdivision-ready source topology; the owner bundle did not include the source `.blend` named by the manifest. None declares collision or LODs.

Adeel has 30 skinned meshes, 163 bones, seven facial morphs and a blinking idle. It uses embedded iris, skin albedo/roughness/normal and hair alpha images plus a Blender subsurface map distributed as a sidecar. See the [Adeel README](README.md) for its MakeHuman CC0 anatomy/rig inputs and project-authored work.

## Hero provenance and export

The editable hero is `nahrabad-hero-01.blend`. The retained anatomy, topology, skin weights, animations and body morphs are from the owner bundle's `exports/characters/citizen_smart_casual.glb` (SHA-256 `b056be776e786dcb511aa22d7a420c767de89dab18b2454a876b2cf3cdf9e486`), declared `CC0-Original-SOCIETY` in the supplied character manifest. No scanned head or external head was used. The fitted glasses and garment, face and palette edits were authored for SOCIETY. The scene-only K-4 street/tea-house and cafe table derive from the owner bundle under the same manifest designation. The supplied photographs were used as visual references only; their pixels are not packaged.

```sh
blender -b assets/characters/nahrabad-hero-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- \
  --out /path/to/export --asset nahrabad-hero-01 export

blender -b assets/characters/nahrabad-hero-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- \
  --out /path/to/renders --asset nahrabad-hero-01 render \
  --views Front ThreeQuarter Profile Portrait GoldenHour DuskTeaHouse
```

The export contains only the `CHARACTER` collection. The studio and cinematic sets stay in Blender, as do procedural surface bumps and subsurface shading. The interchange models carry vertex paint, material factors, the skinned wire frames, animation clips and body morphs; they do not add a facial rig, LODs or collision. The retained owner face is still stylized; this asset is not a photoreal scan. Unreal import and in-engine animation were not tested.
