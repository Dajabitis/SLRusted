# CLIENT_QA_REQUIRED — SCP-127 voice events

Server-side event selection and delivery are covered by automated tests. The official client must
confirm the audible and visual result: SLRusted sends only the original 14.2.9 Autosync RPCs and
translation ids from `data/world/items.json`; it does not generate voice or replace it with chat
messages.

## Setup

1. Use a freshly extracted `data/world/items.json` and `data/world/cassie.json`. No extractor
   regeneration is required for this change.
2. Join at least three clients: an SCP-127 owner (Class-D is used by the automated tests), a
   second observer in the same round, and one player who joins after the owner already holds the
   weapon.
3. Give SCP-127 through `/give`, a map pickup, a locker, an SCP-914 result and a role loadout.
   Each path must produce one `OwnerRegistered` for the new holder, received by the owner and by
   observers.
4. Confirm the wire payload is `[sync id 15, RpcType 0, ReferenceHub player id]`. On late join the
   new client receives only that registration for each existing SCP-127; older clients are not
   re-sent it.

## Owner and observer audio

- [ ] The owner hears every selected line with the native SCP-127 voice and sees the matching
      subtitle/translation.
- [ ] A second observer hears the same line from the weapon/owner position, with native range
      falloff and without duplication.
- [ ] A late joiner hears subsequent lines after receiving `OwnerRegistered`, with no stale owner.
- [ ] Dropping the weapon sends the dropped greeting with the previous owner in the extra data;
      the new holder gets a fresh owner registration.
- [ ] Owner death, disconnection, destruction and round restart leave no voiced line addressed to
      a former owner; a new round is silent until the gun is picked up again.

## Triggers and timing

Each item below must fire at most once per queued event, with the extracted translation and
priority; repeated lines must not repeat until the collection's pool is exhausted.

- [ ] Draw and chamber animation events (`Play(voice_collection)`), including the pickup draw.
- [ ] First-equip greeting, locker greeting when taken from a locker, re-equip greeting, holster
      greeting on the third frame after holstering, and dropped greeting.
- [ ] Bad aim only after the configured fraction of the magazine has been fired without a
      chambered round; taking damage resets the counter.
- [ ] Idle chatter after the extracted two-to-three-minute interval, reset by any other voice line.
- [ ] Owner's death, a kill (victim role selects the line), and a tier/rank-up.
- [ ] Spawn-wave line only after the matching CASSIE announcement finishes, including NTF and
      Chaos mini waves; the faction must match the announced wave.
- [ ] SCP termination commentary only after the matching CASSIE announcement finishes.
- [ ] Firing, magazine regeneration, tier progression and Hume Shield behaviour are unchanged by
      the voice events.

## Reporting

Record the client build, round seed, who held SCP-127, the exact trigger attempted, whether the
owner and each observer heard it, and any subtitle or positional-audio mismatch. If a line is
missing, include the server timestamp and the client-side Autosync payload `[sync id, RpcType,
trigger, translation, priority, extra]`; the server tests already prove the sequence up to that
envelope.
