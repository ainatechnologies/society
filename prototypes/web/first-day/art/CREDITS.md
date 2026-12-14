# Sairun head scan

`sairun-head.glb` adapts **Infinite, 3D Head Scan** by **Lee Perry-Smith**,
based on work at [Triplegangers](https://www.triplegangers.com/), licensed under
[Creative Commons Attribution 3.0 Unported](https://creativecommons.org/licenses/by/3.0/).
See the [upstream license and attribution](https://github.com/keijiro/InfiniteScan/blob/master/Assets/InfiniteScan/License.txt)
and [Morgan McGuire and Guedis Cardenas's distribution notes](https://casual-effects.com/data/).

The geometry, color map and tangent normal map come from the
[Three.js distribution of Infinite](https://github.com/mrdoob/three.js/tree/dev/examples/models/gltf/LeePerrySmith).
This adaptation trims the bust, fits it to the Adeel rig in metre scale, and
embeds the 1024×1024 color and normal maps in one GLB. The adaptation is
distributed under CC BY 3.0.

To rebuild, download `LeePerrySmith.glb`, `Map-COL.jpg` and
`Infinite-Level_02_Tangent_SmoothUV.jpg` from the Three.js distribution into a
source directory, prefixing each filename with `infinite-src-`. Then run
`python3 bake-sairun.py SOURCE_DIR sairun-head.glb`.
