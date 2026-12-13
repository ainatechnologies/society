# ADR 0004: Version population history in world saves

Status: accepted

Population dynamics append citizens and retain deceased and emigrated citizens at their stable IDs.
Older readers cannot interpret those departures, parent links, pending births, or protected human ages.

Write version 3 for all new saves. Continue reading versions 1 and 2: verify the stored world hash
before deserializing, then default missing population history and leave demographics disabled.
The headless runner opts in for new worlds and soaks; the engine default stays off.
