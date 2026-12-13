# Character creation (section 8)

The Rust module at [`game/character-creator/`](../../game/character-creator/) provides editable origin previews and a renderer-independent adapter to the headless engine for the web and Unreal character creators. It does not require a renderer, a network service, or real-world personal details.

## Creator flow

1. Build a `CharacterRequest` from the structured form. The display name is fictional. The standalone preview supports ages 18–120 and heights 140–210 cm, inclusive. Appearance, face, hair, body type, voice, one to six clothing items, and personal style use renderer-neutral preset keys. Clients resolve those keys against their supported catalogs.
2. Alternatively, call `suggest_origin(description, draft, world)`. The first-pass English phrase matcher recognizes cues such as “I am 21 years old”, “I grew up in a small village”, “my father owns a small workshop”, “finished university”, and ambitions to establish a company or move to the city. It maps them to editable structured choices; it does not retain the narrative, interpret arbitrary prose, resolve a village or home when multiple match, or make claims about pre-existing world assets. Always show the suggested draft and the recognized cues for review.
3. Call `create_character(draft, world)` on the reviewed draft to preview the validated starting origin. Both routes use the same validation and budget. Errors are machine-readable; an invalid suggestion or structured draft must be revised before proceeding.

For a JSON transport example, run from the repo root:

```sh
cargo run --quiet --manifest-path game/character-creator/Cargo.toml \
  < game/character-creator/tests/fixtures/preview.json
```

With no arguments, the CLI reads a JSON document with `operation` (`preview` or `suggest`), `draft`, and `world` from stdin; `suggest` also requires a `description`. It returns `{"status":"plan"|"suggestion"|"rejected","data":...}`. Malformed JSON or unexpected request fields are transport errors (nonzero exit). The scenario snapshot and its keys are illustrative, never used to assign live housing, employment, or money.

## Preview fairness rules

| Background | Cash (SKA) | Loan (SKA) | Allocation points |
| --- | ---: | ---: | ---: |
| Working class | 240 | 0 | 50 |
| Middle income | 360 | 0 | 40 |
| Borrowed start | 600 | 300 | 45 |

Money is represented in integer paisa (100 per SKA). Secondary education is free; vocational and university cost 10 and 25 points. Initial skill ranks are 1–3 at 5 points each. A bicycle, tools, and a laptop cost 10, 15 and 20 points respectively; choose at most two distinct starter items. Points do not convert to cash. A borrowed start carries a repayment obligation; home options likewise add rent or a shared-household obligation. For the workshop origin, a new parent NPC has workshop experience and the character has family duties that can conflict with entrepreneurial or city ambitions.

The module only references known birthplaces and available starter housing and employment slots in the supplied world revision. Starting employment must meet its skill requirement; other eligible openings are opportunities, not guaranteed appointments. Family and social relationships describe new NPCs, not claims on existing citizens. No request field grants arbitrary money, property title, existing asset ownership, or office. Startup and public-service ambitions yield story hooks, not a business or government position. Standalone scenarios and succession are outside this editor.

## Live creation

The server-side Rust adapter `create_live_character(world, authenticated_player_id, request)` applies [engine contracts v1](../contracts/engine-contracts.md) through `CreateCharacter`. Build the JSON-compatible `LiveCharacterRequest` from the reviewed fictional given/family names, age, and engine `sex` and `ambition` choices. The engine validates live ages (18–70) and names (1–40 characters), chooses a currently vacant municipal residence, and allocates savings through its ledger. Successful responses are the engine's `CitizenView` (without private memories) and `HouseholdView`. Failures are the original `CommandError`.

The host supplies the authenticated player ID outside the JSON request. For multiplayer, run creation on a staging copy of the authoritative world and commit the resulting checkpoint and player binding together using the [identity and persistence flow](../../backend/persistence/README.md) before publishing the new world. The current engine command does not enforce unique player bindings. Do not expose the local file-based CLI as a multiplayer endpoint.

For a local prototype on an exclusive save, run from the repo root:

```sh
cargo run -p society-sim-cli -- new --seed 42 --citizens 200 --out out/demo.world.json
cargo run -p society-character-creation -- create out/demo.world.json out/created.world.json demo-player \
  < game/character-creator/tests/fixtures/live.json
```

The local `create` operation only saves the updated world on success and returns `{"status":"created","data":{"citizen":...,"household":...}}`. An engine rejection returns `{"status":"engine_rejected","data":...}` without writing an output save.

V1 does not accept the richer allocation, family, education, appearance, housing, or employment from the preview, and has no view of available residences or place choices. Existing job applications use `ApplyForJob`, not client-provided employment. Persisting richer origins requires an engine contract extension that validates the proposed allocation and changes resources atomically. Do not write a preview into engine state or submit it as a command.

Run the isolated module suite with `cargo test --manifest-path game/character-creator/Cargo.toml`.
