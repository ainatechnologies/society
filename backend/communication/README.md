# In-character communication

This deterministic, in-memory Rust crate implements the server-side rules for
SOCIETY section 16. It has no network, account directory, or external services.

## Server integration

Only trusted server code should own `Communication`. Resolve the authenticated
session via `backend/identity` to the engine's fictional `CitizenId(u32)` and
pass that numeric ID as a `CharacterId`. Never pass the opaque `player_id` to
this crate, or use the engine's ledger `AccountId` as a character ID. Register
the fictional name, player age band and authoritative role at that boundary.
Names have a conservative ASCII policy
and collision checks, with stricter similarity checks around press and officials.
Render the authoritative identity and role separately from untrusted text, as
plain text; a player's message is never a source of identity or verification.

Update positions from the authoritative multiplayer location service; meter
coordinates are transport inputs, not additions to the engine's abstract locations.
Call `advance_to` with a monotonic communication clock distinct from the engine's
hour-sized world ticks. Determine the content rating
server-side before calling `send`. Send each delivery's message separately to
its listed character, never exposing the full dispatch list. Direct deliveries
conceal why a recipient was unavailable; clients should not expose the delivery
count for other channels.

| Channel | Audience or publisher restriction |
| --- | --- |
| Proximity voice | Within 20 m in the same venue |
| Face-to-face text | Selected character within 3 m in the same venue |
| Telephone | Selected character, with bilateral call consent |
| Messaging app / professional email | Selected character |
| Newspaper / television / radio | Press publishes; eligible registered characters receive |
| Fictional social network | Adults only; posts go to followers |
| Official announcements | Official publishes; eligible registered characters receive |

There is no global chat room. Adults-only content is unavailable to minors on
all channels. Voice, telephone, TV and radio carry a required transcript for
subtitles or text-only consumption. Audio/video capture, transcription and playback
belong to a future media transport; this crate accepts and retains no recordings.
Use the recipient list to enforce the same routing on any future media transport;
transcript redaction does not itself sanitize a recording.

Chat and transcripts are transient. Common contact forms (email, handles, URLs
and formatted phone numbers) are redacted before delivery and reported to the
caller as a boolean, not kept in a contact log. Detection is heuristic: it may
remove non-contact text and cannot prevent deliberate evasion, verbal sharing,
or contact outside the game. The service does not scan other services or attempt
to verify real-world identities.

## Player safety

- Blocking stops dispatch in both directions, removes follows in both
  directions, and cancels consent. Unblocking does not restore these permissions.
  Muting only suppresses incoming communication from the selected character.
- At most five sends across channels are accepted per character in a rolling
  ten-tick window. Telephone and other opt-in interpersonal mechanics use
  separate consent categories. The target must accept a pending request, and
  either participant can withdraw at any time. Before progressing a separate
  relationship mechanic, its server must re-check current consent. The simulation
  remains the authority for relationship changes and applies them through its
  validated commands; dispatching a message does not mutate society state or
  expose engine events or private memories.
- Keep an out-of-character safety entry point available independently of chat,
  including for blocked, muted, rate-limited or restricted players. Emergency
  reports may be filed without a subject, appear first in the staff queue, and
  are internal safety requests, not a connection to emergency services.
- Staff accept a report for review, then dismiss it, issue a warning, or
  restrict the subject from sending. The subject may appeal warnings and
  restrictions once; a restriction remains active pending appeal review. The
  reviewer may overturn or change a decision. Restriction from one case does
  not clear other active restrictions. Only the parties may look up case status;
  staff-only APIs expose the case and queue, not player-facing endpoints.
- Cases keep only character IDs, a reason, and workflow state in memory. There
  are no retained raw messages, evidence attachments, or reporter contact
  details. Staff authorization, an actual staffed response channel and a
  retention policy for any future persistence are deployment responsibilities.

## Checks

```sh
cargo fmt --manifest-path backend/communication/Cargo.toml -- --check
cargo clippy --manifest-path backend/communication/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path backend/communication/Cargo.toml
```
