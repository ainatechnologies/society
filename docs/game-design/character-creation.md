# Character creation (section 8)

The game-agnostic Rust module at [`game/character-creator/`](../../game/character-creator/) serves the web and Unreal character creators. It does not require Unreal, the engine crate, a network service, or real-world personal details.

## Creator flow

1. Build a `CharacterRequest` from the structured form. The display name is fictional. Starting age is 18–120 and height is 140–210 cm, inclusive. Appearance, face, hair, body type, voice, one to six clothing items, and personal style use renderer-neutral preset keys. Clients resolve those keys against their supported catalogs.
2. Alternatively, call `suggest_origin(description, draft, world)`. The first-pass English phrase matcher recognizes cues such as “I am 21 years old”, “I grew up in a small village”, “my father owns a small workshop”, “finished university”, and ambitions to establish a company or move to the city. It maps them to editable structured choices; it does not retain the narrative, interpret arbitrary prose, resolve a village or home when multiple match, or make claims about pre-existing world assets. Always show the suggested draft and the recognized cues for review.
3. Call `create_character(draft, world)` on the reviewed draft to preview the validated starting origin. Both routes use the same validation and budget. Errors are machine-readable; an invalid suggestion or structured draft must be revised before proceeding.

For a JSON transport example, run from the repo root:

```sh
cargo run --quiet --manifest-path game/character-creator/Cargo.toml \
  < game/character-creator/tests/fixtures/preview.json
```

The CLI reads one JSON document with `operation` (`preview` or `suggest`), `draft`, and `world` from stdin; `suggest` also requires a `description`. It returns `{"status":"plan"|"suggestion"|"rejected","data":...}`. Malformed JSON or unexpected request fields are transport errors (nonzero exit). Use this CLI behind a local prototype adapter or call the Rust API directly. The fixture's world and location names are illustrative; adapters derive the snapshot from trusted world data, not a player's request. Snapshot keys are preview references that the adapter maps to engine IDs, not new persistent IDs.

## Fairness rules

| Background | Cash (SKA) | Loan (SKA) | Allocation points |
| --- | ---: | ---: | ---: |
| Working class | 240 | 0 | 50 |
| Middle income | 360 | 0 | 40 |
| Borrowed start | 600 | 300 | 45 |

Money is represented in integer paisa (100 per SKA). Secondary education is free; vocational and university cost 10 and 25 points. Initial skill ranks are 1–3 at 5 points each. A bicycle, tools, and a laptop cost 10, 15 and 20 points respectively; choose at most two distinct starter items. Points do not convert to cash. A borrowed start carries a repayment obligation; home options likewise add rent or a shared-household obligation. For the workshop origin, a new parent NPC has workshop experience and the character has family duties that can conflict with entrepreneurial or city ambitions.

The module only references known birthplaces and available starter housing and employment slots in the supplied world revision. Starting employment must meet its skill requirement; other eligible openings are opportunities, not guaranteed appointments. Family and social relationships describe new NPCs, not claims on existing citizens. No request field grants arbitrary money, property title, existing asset ownership, or office. Startup and public-service ambitions yield story hooks, not a business or government position. Standalone scenarios and succession are outside this editor.

## Engine boundary

The origin preview is not persistent state or an extension of [engine contracts v1](../contracts/engine-contracts.md). To create a live character, the integration submits the engine's own `CreateCharacter` command, using the authenticated `player_id`, the fictional given/family names, the validated age as `age_years`, and the engine's supported `sex` and `ambition` choices from the UI. V1 determines its own household and starting savings; it does not accept this module's richer allocation, family, education, appearance, housing, or employment preview. Existing job applications use `ApplyForJob`, not client-provided employment. Persisting richer origins would need an engine contract extension that revalidates the allocation and consumes housing/job availability and records ledger changes atomically. Do not write a preview into engine state or submit it as a command.

Run the isolated module suite with `cargo test --manifest-path game/character-creator/Cargo.toml`.
