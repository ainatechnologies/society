# ADR 0003: Version citizen daily-life saves

Status: accepted

Citizen routines add persistent training, civic activity, opinions, and routine phase under `CitizenStats.life`.
A v1-only runner accepts unknown fields in a v1 save and drops them on rewrite. New saves use envelope
version 2 so older runners reject them rather than losing citizen state.

Version 2 readers continue to accept version 1. They verify the stored world hash before deserializing
and defaulting absent daily-life fields. The next write upgrades the envelope. Commands, views, events,
and their JSON Schemas are unchanged.
