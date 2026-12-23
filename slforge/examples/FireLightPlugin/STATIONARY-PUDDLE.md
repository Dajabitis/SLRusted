# One stationary light from CEA's PuddleFire

StationaryPuddleLight.cs is an owner-side source example, not another engine API or
a new command. Call its methods during the owner-command phase, then dispose that
one instance from the effect's cleanup or plugin disable.

* The source PuddleFire places the point light 0.4 m above the puddle:
  RGBA (1, 0.45, 0.1, 1), intensity 3.5, illumination range 6 m, dynamic and
  shadowless. The delivery radius is separate: 70 m inclusive in 3D
  (squared Euclidean distance against the light position).
* One Ready audience snapshot is taken when starting. A spectator with a resolved
  player target can see the effect from that player's role anchor. The SDK falls
  back to the observer's own role anchor for a missing or non-player target; CEA
  can use a spawned non-player identity's transform. The SDK does not expose
  which kind of target was selected. This is not Unity camera or full observer
  parity.
* Local limits are one logical lease per effect instance and up to four explicit
  viewers for this demo. It uses one private copy per admitted viewer, not one
  shared Mirror identity. An empty audience can still occupy one logical lease;
  a fifth viewer is refused before spawning. Partial admission stays partial,
  is reported as such, and never falls back to broadcast. If either optional
  capability is missing, no spawn is attempted. This sample does not
  recreate CEA's global EffectBudget.
* Existing recipients keep their copies as positions change, until explicit
  disposal or host lifecycle retirement. No implicit viewer rebuild,
  late-join restoration, timer, pooled primitive, collider, fire gameplay or
  damage is introduced. A supplied normalized sample uses the source brightness
  multiplier 0.65 + 0.7 * sample; no Unity Perlin or timing parity is claimed.

The bounded offline gate is run-private-point-light.ps1 -StationaryPuddle with the
existing shared target and local 15.0 fixture/data and .NET 10 nethost. It tests
the actual linked example helper in CoreCLR and decodes each emitted envelope.
This does not demonstrate stock-client rendering.

## Source snapshot pins

From the owner's CustomEffectsAndItems source snapshot, by SHA-256:

| File | Lines | SHA-256 |
| --- | --- | --- |
| effects/Fire/Modules/Fires/PuddleFire.cs | 45, 70, 75–83 | F9DEC4C95FDEF049FB9E05F4BB9F0195E6CCD26F1739C9CC433EEF6C7E9D37FF |
| effects/Fire/FireLight.cs | 20–35, 38–70 | B106AFB722BD813E19AD35FE503D64B1B2CBD6860CC9EC325E80B97FE3EEBF2F |
| primitives/Prefabs.cs | 98–120 | 39479A28B67B61FE3E68863CAEC7796863EC8971DDEA615F8D970DFB4FFD1819 |
| utilities/EffectVisibility.cs | 60–81, 118–184, 202–252 | 09E223342795175320906134BA61BAFDE3718007A982A231D55F54BEC0F2E391 |
| utilities/EffectBudget.cs | 65–68, 82–88 | 14CB9B73B613FCE953938C8AD919E4A4195A82408C5A459F97CA937A353A2DD8 |
