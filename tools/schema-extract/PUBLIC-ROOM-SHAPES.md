# Public Room.Shape projection (PB2)

The supported [Northwood LabAPI Room wrapper](https://github.com/northwood-studios/LabAPI/blob/master/LabApi/Features/Wrappers/Facility/Rooms/Room.cs) exposes Shape as a public getter, and Room.Get accepts a RoomShape. Neither repository master nor the output of an older server is used as the value source: the local tool verifies that exact declaration in the pinned PB2 LabApi.dll, follows only its public return enum in Northwood.SCPSL.dll and reads its literal fields via Mono.Cecil 0.11.6. No game code or getter is executed. All file bytes, including independent mapgen and build evidence, are pinned.

Run with PowerShell 7.2+ in a fresh process, using an existing private output directory outside the reference:

```powershell
pwsh -NoProfile -File tools/schema-extract/export-public-room-shapes.ps1 -Reference <PB2-root> -Mapgen <qualified-mapgen.json> -PrivateDirectory <existing-private-directory>
```

The optional Cecil path is for an existing verified upstream netstandard2.0 Mono.Cecil library, not a game assembly. No restore is performed. Output names each authored room source and pair index with the exact numeric shape and the corresponding public name. It is not a trace of a generated map; it is not a network or template catalog and is never published as schema.json. Missing/ambiguous shapes, wrong input digests and existing output are refused. No original data or generated output belongs in Git.
