# The First Day — narrative and dialogue

In a settlement outside Nahrabad, Daryastan, Leila needs someone to pick up the
Sun Café's menus from Navid in the commercial district. A player can decline
honestly, promise and deliver, miss a promise, or leave the offer unanswered.
Outcomes affect Leila's trust and professional respect, what she remembers, and
whether she brings up future work. No route through the story is required.

## Headless contract

- Create `Narrative::first_day(citizen_id, cast, tick)` per player story; load
  `Content::first_day()` once. The bundled `data/first_day.json` contains the
  fictional cast and authored lines; `Content::from_json` loads the same schema.
- Pass engine-validated fictional speaker, listener, and location IDs in
  `DialogueContext`. `choices` lists valid actions; `choose` returns false for
  an action out of sequence or at the wrong location. The engine owns movement,
  session authorization, moderation, and actual employment or inventory.
- Feed `NarrativeEvent` through `Narrative::apply` from authoritative systems.
  `AdvanceTo` takes nondecreasing hourly engine ticks. At 14:00 on the
  starting day, unaccepted offers are reassigned and unfulfilled
  promises are missed, even offline. Once resolved the deadline cannot apply
  a second consequence. Apply `SetRelationship` to seed or synchronize ties.
- `RecordFact` registers a fact but does not teach it to anyone. `LearnFact`
  gives one citizen experienced knowledge, an attributed account from an
  informed citizen, or a rumour. The engine determines witnesses from
  event visibility before granting experience. Public facts still need a grant;
  a non-public fact needs a confirmed listener or an explicit authored disclosure
  to the story's player, which records who told them. The `first_day.` namespace
  is reserved for facts created by the storyline. For example, an engine could
  record the public `market_bus_detour` and grant Farid one of the three sources;
  only the corresponding take on the detour becomes eligible.
- Store `Narrative` with Serde on save/disconnect. Restore it before applying the
  current world tick and subsequent world events in order. Save files and raw
  knowledge stay server-side. The engine owns elapsed time, event ordering,
  and delivery to offline stories. Persist the state after `dialogue`,
  `choose` or `apply`: speaking can teach a fact and advances selection.
- Dialogue filters by speaker/role, location, period, directed relationship
  thresholds, stage and bounded knowledge before selection with the engine's
  ChaCha8 RNG (save it with the world). A replacement
  `DialogueSelector` can rank eligible authored lines without bypassing the
  gates or mutating persistent state. A future generative system should only
  receive permitted information and must not commit actions or facts.

From `simulation/src/narratives`:

```sh
cargo test --locked
cargo run --locked --example first_day
```
