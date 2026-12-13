# Nahrabad · Canal Lane

An original street look-development set for the Republic of Daryastan. No. 17 and the tea house share a narrow residential lane: limewashed plaster and wrought grilles sit beside repaired kiln brick, painted timber, an everyday tea menu, utility cables, and a delivery bicycle. The visual references are architectural traditions in Punjab, not a replica of a real address or business.

## Photoreal Nahrabad Hero Street & Canal Café (Dusk)

Browser-ready PBR scenes authored in Blender 4.5.3 LTS against `assets/references/hero_chawk_street_golden_hour.jpg` and `assets/references/hero_chai_khana_dusk.jpg`:

```sh
python3 tools/blender/textures_pbr.py
blender -b --python-exit-code 1 -P tools/blender/build_canal_lane.py -- --samples 48 --width 1280 --height 720
blender -b --python-exit-code 1 -P tools/blender/build_canal_cafe.py -- --samples 48 --width 1280 --height 720
```

Outputs under `assets/blender/`:
- `nahrabad_street.glb` / `nahrabad_street_collision.glb` / `nahrabad_street.blend` — golden-hour Canal Lane hero street with photo-derived brick, peeling plaster, sandstone arcade, asphalt, and timber PBR maps, 4 branching banyan trees with alpha foliage cards, workshop/café shopfronts and street clutter, vehicles, 18 posed crowd citizens from the owner bundle, and the merged PR #26 hero character (`assets/characters/nahrabad-hero-01.blend`).
- `nahrabad_cafe_dusk.glb` / `nahrabad_cafe_dusk.blend` — blue-hour Canal Café interior with peeling plaster and exposed brick, two carved Mughal fretwork arch doorways, hanging pendant lamps, brass chai kettle, newspapers, notebook, exterior dusk auto-rickshaws, and two seated characters across the hero table (PR #26 hero + older companion).
- `nahrabad_street_golden_hour.png`, `nahrabad_cafe_dusk.png`, `comparison_canal_lane_street.png`, `comparison_canal_cafe_dusk.png` — Cycles verification renders and side-by-side reference comparisons.

## Legacy look-dev rebuild, render and export

Pass `--output` to keep legacy procedural look-dev outputs separate so they do not overwrite the photoreal `assets/blender/nahrabad_street.*` assets above. From the repository root with Blender 4.2 LTS on your PATH:

```sh
blender -b --python-exit-code 1 -P tools/blender/street.py -- --shot all --samples 80 --width 1600 --output /tmp/nahrabad-legacy
blender -b /tmp/nahrabad-legacy/nahrabad_street.blend --python-exit-code 1 -P tools/blender/export_street.py -- --output /tmp/nahrabad-legacy
```

The build writes the editable day-lit `.blend` and wide, café and night PNGs to `assets/blender/`. Use `--shot wide`, `--shot cafe`, or `--shot night` for one angle, and `--output /absolute/path` to keep a variant separate. Both day cameras are in the saved source; the night render uses the wide camera with its own lighting settings in the build script. Cycles uses CPU rendering, denoising and AgX.

## Street art direction

- **Architecture and palette:** use deep-set arched openings, modest mixed-use frontages, iron grilles, brick details and shade from canvas. Keep warm wheat, ochre and terracotta against aged peacock paint; reserve the lightest cream for house numbers and hand-lettered signs.
- **Environmental storytelling:** a cared-for but lived-in lane: chai cups, everyday chalk signage, refurbished road patches, water at the curb and utilities placed where a resident would use them. Do not repeat the same façade module in every bay.
- **Lighting and cinematography:** late sunlight turns across the façade rather than lighting it flat; cooler skylight fills the lane. Night keeps the cool/warm split with tea-house and municipal practicals. The 30 mm wide camera reads from pedestrian eye level; the café angle is closer to the scale of an everyday encounter. No on-frame UI.

## Asset contract and review scope

| Area | This set |
| --- | --- |
| Scale and axes | One Blender unit is one metre, Z-up, lane along X, street-facing fronts look towards −Y. The GLBs use glTF Y-up. Import both with matching transforms. |
| Organisation and pivots | Numbered editable collections correspond to six display modules; cameras, lights and render atmosphere are separate. Source boxes have local centre pivots and authored detail meshes/curves retain set placement. Display exports keep the joined collection placement; collision objects retain their centres. |
| Geometry and names | Bevelled architectural modules, generated leaf meshes, curve/text details, and six `nahrabad_*` mesh nodes on export. The exporter evaluates modifiers and converts text and curves so runtime doesn't require Blender fonts. |
| UVs and PBR | The render uses authored procedural materials. Export UV0 is a repeating dominant-axis world projection at one tile per metre, not a unique baked atlas. Export materials are stand-ins with base, metal, roughness and emissive factors. No image textures are shipped; a production bake should start at 2K per hero façade set and 1K or less for reusable props, subject to profiling. |
| Collision and LOD | The separate `nahrabad_street_collision.glb` contains named low-poly solid proxies (`asset_role=collision`) for road, footways, massing and entrance steps. Import them as hidden static collisions. Decorative furniture is not collidable in this first pass. Only one display LOD ships; simplify by silhouette and validate transitions at engine distances before gameplay integration. |
| Animation | Static environment only, no skeleton or animated transforms. |
| Provenance | Original Blender geometry, procedural shaders, signs and props; only Blender's built-in font, no external images, textures, models or brands. |

The stills are a Blender day/night and pedestrian-view review, not an engine sign-off. A production pass still needs baked render materials, in-engine lighting and walk/collision checks, measured draw calls and memory at target settings, and LOD review.
