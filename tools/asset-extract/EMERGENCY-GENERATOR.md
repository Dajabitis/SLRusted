# Ordinary Surface Emergency Generator settings

The `emergency-generator` selector exports only six authored gameplay settings and verified authored collider ownership of the exact EmergencyGenerator component. It does not generate a stock schema or a complete identity catalog.

Use a new private output directory and the exact local game reference:

```powershell
python -B tools/asset-extract/extract.py <SCPSL_Data> <fresh-private-output> emergency-generator
```

The result `emergency_generator_settings.json` contains the explicit ordinary rows and provenance labels. To apply only missing settings to an existing local data copy:

```powershell
python -B tools/asset-extract/emergency_generator.py --apply <existing-identities.json> <emergency_generator_settings.json> <new-identities.json>
```

The overlay fails on unknown owners, contradictory settings, ambiguous rows and existing output. It does not modify the input, schema, synchronization data, collider geometry or any unrelated fields. It can add a missing collider-owner fact only when the exact path, collider ID, point, target owner and authored root relation match. Output is a new local derivative, not an independently admitted production data pair. Keep it private and test it separately.

Tests: `python -B tools/asset-extract/test_emergency_generator.py -v`.
