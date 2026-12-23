# Glow palette: private embedded fixture

Source reference: the owner's CustomEffectsAndItems `primitives/Prefabs.cs`,
`ToGlowColor` lines 192–200 (file SHA-256
`39479A28B67B61FE3E68863CAEC7796863EC8971DDEA615F8D970DFB4FFD1819`).
The probe runs the same C# branch on a four-`float` value type in place of
Unity's Color. It proves bit parity for the six recorded finite inputs, not
compilation of the original project, light rendering or custom item migration.
The fixture rejects nonfinite inputs; parity outside finite RGBA is not claimed.

Build in a fresh private kit, not in the repository or frozen release:

1. Put the matching Release SDK in `sdk/SLForge.SDK.dll` and stage the
   `consumer/` project and `contract.json`. Use the verified
   `slforge-export --contract-v1-sdk-dll CONTRACT_JSON KIT_DIR SDK_SHA256`
   to generate `wrapper/`. Restore and build the consumer explicitly with
   an empty local NuGet feed/config. Do not copy a second SDK into the plugin.
2. Stage `GlowPaletteProbe.dll`, the generated
   `SLForge.Fixture.GlowPaletteWire.dll` and `consumer/plugin.json` in
   `plugins/GlowPaletteProbe/` within a fresh fixture root. Use the actual
   matching Release host, runtimeconfig, adjacent SDK and .NET 10 x64 nethost.
3. Set `SLFORGE_GLOW_PALETTE_FIXTURE` to that fixture root,
   `SLFORGE_GLOW_PALETTE_HOST` to the host DLL and `SLFORGE_NETHOST`
   to the absolute native nethost path. With the shared Cargo target:

```text
cargo test --locked --offline --jobs 2 -p slrusted --bin slrusted slforge::tests::glow_palette::embedded_glow_palette_reaches_rust_from_negotiated_csharp -- --exact --ignored --nocapture
```

The test demands the initial schema mismatch refusal, followed by six actual
negotiated calls and their C# reference/Rust result bit rows in
`data/GlowPaletteProbe/glow-palette.tsv`. An existing receipt is refused.
Only an embedded CoreCLR host and in-memory event bus are used. No sockets,
native game assets, production module registration or stock client are used.
