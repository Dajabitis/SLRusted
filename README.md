# SLRusted

This is a fork of [klo344343/SLRusted](https://github.com/klo344343/SLRusted). I add the things I want here.

This is an unofficial project, not affiliated with Northwood Studios. It contains no game files.

What I add is fully vibe-coded: the code is written by AI. It gets checked, but there can still be bugs.

The server fixes come over from the [`beta`](https://github.com/klo344343/SLRusted/tree/beta) branch of the original, not from its `main`. The last ones were taken on 30 December 2026, up to [`94bf91b6`](https://github.com/klo344343/SLRusted/commit/94bf91b6ba5b3a0e1028049dd938e76a0d41f595).

## What is different from the original

- **LabAPI plugins:** simple ones run, with Harmony patches too. Bigger ones may still miss something. [What works](slforge/labapi/README.md)
- **SLForge:** more events and functions for plugins, plugins from ZIP files, permissions shared with LabAPI. [Guide](slforge/README.md)
- **Map editor:** built into the server and compatible with ProjectMER, with a Tool Gun and OBJ import. [Guide](docs/MAP-EDITOR.md)
- **Ranks and permissions:** the `perm` command, like [LuckPerms](https://luckperms.net/). It replaces the ranks from `config_remoteadmin.txt`. [Commands](docs/PERMISSIONS.md)
- **Building and hosting:** `./slrusted` (`slrusted.bat` on Windows) builds and starts the server, `./slrusted help` shows the rest. There is an egg for Pterodactyl and Calagopus. [Egg](docs/EGG.md)
- **Round restart:** the new round is made without the 3 second wait.
- **Fixes:** bugs found while playing and testing. [Changes](CHANGELOG.md)
