# LabAPI plugins

Groundwork for running LabAPI plugins on SLRusted through stand-in assemblies. Nothing here loads a
plugin yet.

## Scanner

`SLForge.LabApi.Scanner` reads plugins without running them and lists, as Markdown, what they need:
members of LabAPI, Unity and the game, events, Harmony patches, commands and Unity components.

```sh
dotnet run -c Release --project slforge/labapi/SLForge.LabApi.Scanner -- <plugin.dll or folder>... \
    --game "<server>/SCPSL_Data/Managed" > report.md
```

| Option | Effect |
|---|---|
| `--game <folder>` | Also names what the installed game lacks, so the plugin is for another version |
| `--provided <folder>` | Leaves out what our stand-in assemblies already have |
| `--members` | Every member and patch of every plugin |
| `--top <number>` | Length of the type rankings |

Limits: members are compared by name, not by overload. Patches picked while running, and anything
reached by reflection or by name, are not seen. That a member exists says nothing about whether it
works. LabAPI's events were C# events and are now fields; plugins built for either are read.
