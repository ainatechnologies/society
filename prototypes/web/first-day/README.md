# SOCIETY — The First Day

A small, single-player browser interpretation of section 25. Create a young adult in Daryastan, leave Amsara’s home on Copper Lane in Nahrabad’s Reedwall district, work and shop at Canal Café, then bring your story home. Five citizens transition between home, work and breaks on the game clock.

```sh
npm ci
npm run dev
npm test
npm run build
npm run serve # http://localhost:4173
```

Use WASD or the arrow keys to walk, drag to orbit, and press E or click the contextual prompt to interact. On touchscreens, use the joystick and the prompt. WebGL 2 is required. The game code, CSS and 3D assets are bundled into `dist/index.html`; the manifest and PNG alongside it are only for browser/app metadata. No external assets, runtime services or service worker are used.

`src/sim.ts` is a **local stand-in**, not the Rust engine or a network authority. The client reads a player view and dispatches commands; the stand-in validates transactions against an integer-paisa ledger and tracks whole-hour ticks. `ApplyForJob` accepts instantly here, `CompleteShift` is prototype-only, and `BuyGroceries`/`EatMeal` represent counter purchases. These are adapter semantics, not wire-compatible CLI payloads. Position, identity, ledger and relationships save to local storage (in-memory fallback for the current page); the clock catches up by at most one in-world day on return. Multiplayer, moderation, a production character and engine persistence are outside this prototype.
