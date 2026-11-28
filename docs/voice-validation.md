# Voice acceptance for SCP:SL 14.2.9

Automated tests cover the routing matrix (`crates/sl-game/src/voice.rs`), the visibility flags
and ranges (`scp268_invisibility_and_the_scp1344_visor_flags`,
`proximity_visibility_ranges_match_the_visibility_controller`) and the relay path between two
players (`crates/sl-game/tests/voice.rs`). This checklist is for a manual run with two (three
for the spectator and overwatch rows) official clients on the owner's private server.
The coding agent must not launch the game client. Rows stay **Pending** until the owner records
a result.

Before testing, regenerate `data/world/identities.json` with `extract.py ... identities`, build
the release binary and use the same 14.2.9 client/server data. Keep all data and authentication
keys local. See [README](../README.md#running-the-server) for startup and configuration.

Effects are applied from Remote Admin or the server console with the vanilla command
`effect <EffectName> <Intensity> <Duration> <player>`; a duration of 0 keeps the effect until
`cleareffects <player>` disables it. Names are matched by prefix, ignoring case.

| Scenario | Expected result | Manual result |
|---|---|---|
| Two Class-D 30 m apart indoors | Both hear proximity; the voice is spatial | Pending |
| The same pair 40 m apart indoors | No proximity either way (1300 square units, 36 m) | Pending |
| The same pair 60 m apart on the surface | Heard (4900 square units, 70 m) | Pending |
| Listener indoors, speaker on the surface 50 m away | Not heard: the listener's zone picks the range | Pending |
| Two humans 40 m apart, both carrying radios | Proximity is silent, the radio is heard | Pending |
| Transmitting on the radio without a radio item | Nothing arrives | Pending |
| A muted player (`mute`) speaking | Nobody hears the muted player, who still hears others | Pending |
| The same mute while transmitting on the radio | The radio is silent as well | Pending |
| Pre-game lobby voice, then the round starts | Lobby chat in the lobby, proximity after roles are assigned | Pending |
| Round summary | Voice folds into the summary channel until the lobby | Pending |
| Client group mutes (spectators, alive, lobby, summary) | The matching group is silenced for that client | Pending |
| Two spectators | They hear each other on the spectator channel only | Pending |
| A spectator next to an active SCP-1576 headset | Headset users hear the spectator as SCP-1576 | Pending |
| Overwatch window with spatial audio off | Proximity, radio and mimicry arrive as the summary channel | Pending |
| Overwatch per-channel mute | The muted channel is dropped entirely | Pending |
| Intercom: stand next to it and use it | Speech reaches everyone through the intercom, regardless of distance | Pending |
| Intercom override (`icom`) and its mutes | The override speaks without the state machine; a mute silences it | Pending |
| SCP-1576 headset used by the sender | Receivers within 110 units hear it; nobody else does | Pending |
| SCP listener near a human | Proximity at 30 m, silence at 45 m (the SCP's own visibility controller) | Pending |
| SCP chat and SCP-939 mimicry | SCPs hear SCP chat; 939's mimicry reaches humans | Pending |
| SCP-079 | The drone hears no proximity (its camera is not simulated) | Pending |
| SCP-268: `effect Invisible 1 30 2` on the speaker | The invisible player's proximity voice is not relayed; they still hear others | Pending |
| SCP-1344: `effect Scp1344 1 0 1` on the listener | The visor wearer hears the SCP-268 player and a speaker beyond the normal range | Pending |
| `cleareffects 1` after the previous row | The bypass ends with the effect | Pending |

## Not modelled

- SpeakerToy and AudioPlayer server-side playback: outside the agreed compatibility scope.
- The custom visibility controllers of SCP-939, SCP-096 and SCP-1507 (their own flags and ranges).
- SCP-3114's disguise, and SCP-079's camera-based proximity.
- SCP-268 and SCP-1344 item mechanics (use, wearable state, 15 s / 120 s cooldowns and the
  x-ray overlay); only the `Invisible` and `Scp1344` effects exist, which is enough to check the
  voice visibility rules above.
