# Nahrabad Citizen 01 · Adeel Mehran

Adeel is a fictional 24-year-old Daryastani from Nahrabad. His cotton kurta, undyed twill trousers, walnut leather slip-ons and pocket pen draw on everyday South Asian dress rather than ceremonial clothing, in keeping with the [art bible's contemporary river-city direction](../../docs/art-bible/README.md#people-dress-and-motion). The silhouette, colorway and styling were made for this character; no real person or brand was used as a reference.

| File | Purpose |
| --- | --- |
| `nahrabad-citizen-01.blend` | Editable source, skinned character, a 48-frame/24 fps idle, facial morphs, and four review cameras |
| `nahrabad-citizen-01.glb` | glTF 2.0 interchange; embedded iris, painted complexion, rig, morphs and idle clip |
| `nahrabad-citizen-01.fbx` | FBX interchange for Skeletal Mesh and Animation import |
| `metadata/nahrabad-citizen-01.json` | Export metadata and triangle count |
| `source/makehuman-cc0.zip` | Pinned CC0 data for rebuilding; no MakeHuman application or network access required |

## Build, export, and review

Run the commands from the repository root with Git LFS assets fetched and **Blender 4.5 LTS**. Use a disposable output directory when you want to leave the checked-in files untouched.

```sh
mkdir -p review/character
blender -b --python-exit-code 1 --python tools/blender/build_character.py -- \
  --output "$PWD/review/character/nahrabad-citizen-01.blend"
blender -b review/character/nahrabad-citizen-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- --out review/character export
blender -b --python-exit-code 1 --python tools/blender/character_pipeline.py -- \
  --out review/character verify
blender -b review/character/nahrabad-citizen-01.blend --python-exit-code 1 \
  --python tools/blender/character_pipeline.py -- --out review/character render
```

The round-trip check imports both formats into fresh Blender scenes, checking the expected skeleton, vertex colors, embedded iris, facial targets, idle, triangle count and meter scale, and rejects leaked studio/fitting objects. It also checks the FBX brown diffuse fallback and the GLB skin roughness factor of 0.57. The Blender skin shader layers subsurface scattering, regional specular variation, pore-scale bump and subtle pigment variation over the painted complexion. Interchange files use portable PBR factors, complexion vertex color and the embedded eye map; the procedural skin and textile details are not baked into their own maps.

## Customization and integration

- **Anatomy:** Meter scale, nominal height 176 cm to the scalp, ground origin between the feet, Z up and -Y forward in Blender. glTF converts to its standard Y-up basis; FBX uses a Z-up scene with encoded units. The editable fit body is hidden under **AUTHORING**. The visible body omits areas covered by this outfit; use the fit body as the starting point for a different outfit.
- **Animation:** The default rest pose is an A-pose. The deform skeleton has a single `root`, mirrored `.L` / `.R` joints, articulated fingers, eyes and jaw, and normalized skin weights with at most four influences. The idle exercises upper-body motion and a blink, not locomotion or a lip-sync set. Unreal mannequin retargeting has not been configured.
- **Appearance:** The build accepts `--height-m` (1.62–1.93), `--build` (slender, regular, broad), `--complexion` (warm, deep), `--hair` (swept, short) and `--palette` (mineral-teal, brick). In Blender, `Body` shape keys control nose projection and chin width alongside expression keys. The body brow raises drive matching strand morphs in Blender; for runtime expression sliders, set each named brow morph on both the body and corresponding brow mesh. Torso, cuffs, collar, trousers, shoes, hair and the pocket accessory can be edited separately.
- **Identity:** `fictional_name`, `starting_age_years` and `voice_key` are source metadata, not persistent engine state. The asset neither replaces the `CreateCharacter` contract nor collects real-world personal information. Player name/age controls, additional age meshes, voice, and runtime wardrobe selection are not implemented here.
- **Scope:** One LOD0 showcase citizen. Crowd LODs and material baking, gameplay capsule, and in-engine lighting/animation/performance review remain integration work. The Blender QA check is not an Unreal import or playtest.

## Provenance

The archived data is from [MakeHuman at `a8bc2d54`](https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482) and uses its [CC0 1.0 asset license](https://github.com/makehumancommunity/makehuman/blob/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/LICENSE.ASSETS.md). It contains the base human and UV layout, rig and weights, eye proxy and iris image, and selected age/shape/expression target deltas. The Blender generator authors this character's proportions, complexion, groom, clothing, shoes, accessory, idle, and presentation. The upstream category names are only input file labels; the character is a fictional individual, not an anatomical template for Daryastani people.
