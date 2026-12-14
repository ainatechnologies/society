# SOCIETY — The First Day

A small, single-player browser interpretation of section 25. Create a young adult in Daryastan, leave Amsara’s home on Canal Lane in Nahrabad’s Reedwall district, work and shop at Canal Café, then bring your story home. Five citizens transition between home, work and breaks on the game clock.

```sh
npm ci
npm run dev
npm test
npm run build
npm run serve # http://localhost:4173
```

Use WASD or the arrow keys to walk, drag to orbit, and press E or click the contextual prompt to interact. On touchscreens, use the joystick and the prompt. WebGL 2 is required. The build inlines code and CSS in `dist/index.html` and serves GLBs and an HDR panorama alongside it on the same origin. No CDN, runtime service or service worker is used. Fetch the Git LFS assets before building.

The [re-authored Canal Lane and Canal Café](../../../assets/blender/) supply the outdoor environment, collision proxies, and the dusk interior. Both café doors connect the street to the dusk scene. The [owner's exports](../../../assets/exports/) supply Amsara's home. The [Adeel and Nahrabad hero rigs](../../../assets/characters/) supply the interactive cast with textured skin, variant clothing and faces, authored idles, and a browser-driven gait. Sairun uses a [credited photogrammetry head](art/CREDITS.md) on the Adeel rig. The Graphics button switches between standard rendering and cinematic ambient occlusion/antialiasing (on by default for desktop pointers, off for touch-first devices).

Sky panorama: [Syferfontein 18d Clear (Pure Sky)](https://polyhaven.com/a/syferfontein_18d_clear_puresky), Poly Haven (CC0).

`src/sim.ts` is a **local stand-in**, not the Rust engine or a network authority. The client reads a player view and dispatches commands; the stand-in validates transactions against an integer-paisa ledger and tracks whole-hour ticks. `ApplyForJob` accepts instantly here, `CompleteShift` is prototype-only, and `BuyGroceries`/`EatMeal` represent counter purchases. These are adapter semantics, not wire-compatible CLI payloads. Position, identity, ledger and relationships save to local storage (in-memory fallback for the current page); the clock catches up by at most one in-world day on return. Multiplayer, moderation, a production character and engine persistence are outside this prototype.
