# Nahrabad hero: owner asset comparison

The five candidates were rendered in Blender 4.5 using the same studio floor, four area lights, AgX transform, three-quarter and portrait cameras. The owner GLBs were shown at rig rest and aligned to the studio floor without rescaling.

| Candidate | Triangles | Appearance under the matched rig |
| --- | ---: | --- |
| Adeel Mehran | 76,856 | Most natural face, lids and ears; textured skin and strand-card hair. The fitted kurta and folded trousers have more construction and drape than the owner options. The face still reads stylized in a close-up. |
| Shalwar kameez | 24,160 | Long plain tunic and loose trousers; strongest traditional silhouette but the least suitable cut for the reference shirt. |
| Smart casual | 22,816 | Closest owner outfit silhouette, with exposed forearms. Simplified shoes, sleeve joins and collar/placket. |
| Formal jacket | 24,912 | Clear jacket, tie and layered business silhouette, but not suitable for the reference's informal linen shirt. |
| Workshop workwear | 23,484 | Best workwear read, with belt, cargo pockets and dark shoes. Flared sleeves and applied chest details are less suitable for the younger lead. |
| Adeel hero | 78,188 | Keeps Adeel's face and rig; the pointed collar, button placket, rolled sleeves, flax color and wire glasses are closer to the tea-house reference. |

The four owner exports share the same stylized face and A-pose proportions: smooth facial planes, simplified ears, large-looking eyes and a single molded hair cap. Each is approximately 1.745 m tall with a 0.906 m A-pose span, and triangulated into one material-partitioned skinned mesh. Each has 20 joints, the supplied Idle/Walk/Sit clips and slim/broad body morphs. They use material factors and vertex colors, no image textures. These are interchange assets, not evidence of subdivision-ready source topology; the owner bundle did not include the source `.blend` named by the manifest. None declares collision or LODs.

Adeel has 30 skinned meshes, 163 bones, seven facial morphs and a blinking idle. It uses embedded iris, skin albedo/roughness/normal and hair alpha images plus a Blender subsurface map distributed as a sidecar. The hero uses Adeel's anatomy and rig rather than Smart Casual's more limited crowd rig. The new wardrobe adds a collared, buttoned flax-linen shirt with rolled sleeves, charcoal trousers and wire glasses. See the [Adeel README](README.md) for its MakeHuman CC0 anatomy/rig inputs and project-authored work.

## Hero provenance and export

The editable hero is `nahrabad-hero-01.blend`. It is Adeel Mehran at 27, with the existing MakeHuman-derived head and a subtle jaw and stubble adjustment. No external scanned head is used. The wardrobe and eyewear are SOCIETY-authored. The scene-only K-4 street/tea-house and cafe table derive from the owner bundle's `exports/environments/nahrabad_k4_master.glb` and `exports/props/prop_cafe_table.glb`, both declared `CC0-Original-SOCIETY` in the supplied environment manifest. The supplied photographs were used as visual references only; their pixels are not packaged.

```sh
blender -b --python-exit-code 1 --python tools/blender/build_character.py -- \
  --hero --stage-from assets/characters/nahrabad-hero-01.blend --output /path/to/rebuilt-hero.blend

blender -b assets/characters/nahrabad-hero-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- \
  --out /path/to/export --asset nahrabad-hero-01 export

blender -b assets/characters/nahrabad-hero-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- \
  --out /path/to/renders --asset nahrabad-hero-01 render \
  --views Front ThreeQuarter Profile Portrait GoldenHour DuskTeaHouse
```

Omit `--stage-from` to rebuild the same character with just the four studio cameras. The export contains only the `CHARACTER` collection and preserves Adeel's facial morphs, skinned brow geometry, idle, baked skin/iris textures and alpha hair cards. The subsurface weight is distributed as a separate hero PNG so it cannot overwrite Adeel's map. The model is not a scan and has no additional LODs or collision. Unreal import and in-engine animation were not tested.
