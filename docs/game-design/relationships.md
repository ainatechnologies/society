# Section 10: Relationships, memory and social simulation

In Nahrabad, a citizen can dislike a colleague yet respect their work, become a former
friend's business rival without forgetting their history, or remain a political ally
while opposing a particular decision.

- **Relationships:** The social graph is directed. Family, friendship, professional,
  mentorship, romantic, marriage, business partnership, rivalry and political alliance
  ties can coexist. Ending a tie keeps the historical episode. Trust, loyalty, affection,
  professional respect, resentment, ambition conflict and familiarity are independent,
  bounded dimensions. Shared experience IDs and decision-specific disagreements remain
  attached to the edge. The behaviour projection provides tone, willingness to cooperate
  and willingness to support a decision; it is not itself a command.
- **Memory:** A world event is a fact in the engine, not knowledge granted to every citizen.
  For participants, a household or a workplace, the engine supplies the event-time witness
  set. For a public event it supplies witnesses and explicit broadcast recipients. Personal
  experiences, communicated information and unverified rumours remain distinct from
  objective events. Sharing records who told whom and lowers confidence; repeating a
  rumour does not verify it. Private records cannot be shared, and a restricted audience
  is preserved across retellings and compaction.
- **Cadence:** At the daily pass, ordinary memories lose salience with time since creation
  or last recall. After eight unremembered days they retain a topic and provenance summary
  instead of detail. Recalling an ordinary live memory restores its salience; significance
  of at least 0.7 preserves full detail. Weekly drift gradually eases resentment and
  ambition conflict without erasing ties or decisions.
- **Human control:** A tie involving a human player needs explicit acceptance, even if the
  player initiates the request. Either participant may withdraw an accepted request, ending
  the matching current ties without deleting history. Blocks prevent interaction in both
  directions. Ending a tie, refusing a request or withdrawing consent remains possible
  without the other person's permission.

## Engine interface

`simulation::relationships::RelationshipSimulation` is engine-owned state. The engine
registers citizens, validates issuer ownership and delivers internal `SocialEvent` values
via `SocialSimulationContract::apply_event(tick, event)`. It calls `tick_daily` and
`tick_weekly` at the engine's hour-based cadences. It translates world visibility into
`ResolvedVisibility` rather than passing the world or the full event log to dialogue.

`World::record_event` sends event-time witnesses to the Section 10 state held by
`world::social::SocialGraph`. Public world events are shareable, not automatically
broadcast. Friendship, dating, breakup and marriage events update eligible Section 10
ties and preserve participants' shared history. Economy and autonomy still use the
existing runtime bonds and short-term mood memories. Older saves begin Section 10
tracking on resume; the engine does not reconstruct historical audiences.

Client or AI context uses citizen-scoped queries with authenticated identities.
`dialogue_knowledge_view(speaker, listener, event)` returns only what the speaker already
knows and may share with that listener. It acknowledges existing listener knowledge
only when the listener could share it in return. Its use does not transmit knowledge;
`communicate_memory` does so after validation. The complete serde state, including the
private records and ID and cadence counters, is for the engine save only; it is never a
client or dialogue view.
