# SLRusted

This is a fork of [klo344343/SLRusted](https://github.com/klo344343/SLRusted). I add the things I want here.

The server fixes come over from the newest branch of the original, not from its `main`. The last ones are from `integration/sem-alpha6-midday-candidate-20261226`.

What I add is fully vibe-coded: the code is written by AI. It gets checked, but there can still be bugs.

This is an unofficial project, not affiliated with Northwood Studios. It contains no game files.

## What is different from the original

- **LabAPI plugins:** simple ones run, with Harmony patches too. Bigger ones may still miss something. [What works](slforge/labapi/README.md)
- **Map editor:** built into the server and compatible with ProjectMER, with a Tool Gun and OBJ import. [Guide](docs/MAP-EDITOR.md)
- **Ranks and permissions:** the `perm` command, like [LuckPerms](https://luckperms.net/). It replaces the ranks from `config_remoteadmin.txt`. [Commands](docs/PERMISSIONS.md)
- **SLForge:** more events and functions for plugins, plugins from ZIP files, permissions shared with LabAPI. [Guide](slforge/README.md)
- **Round restart:** the new round is made without the 3 second wait.
- **Building and hosting:** `./slrusted.rs` builds, starts and packages the server. There is an egg for Pterodactyl and Calagopus. [Egg](docs/EGG.md)
- **Fixes:** bugs found while playing and testing. [Changes](CHANGELOG.md)
