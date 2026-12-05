# SLRusted v0.1.0-alpha.2 candidate

SLRusted is an independent Rust dedicated server targeting SCP: Secret Laboratory
14.2.9. Its authoritative owner thread runs the round and gameplay state over
LiteNetLib and Mirror-compatible replication. Rapier-backed item physics and a
separate hitbox world support combat and interaction. The release includes the
facility and round lifecycle, roles and SCP abilities, inventory, weapons,
damage, voice and Remote Admin. Multi-rate scheduling, the network-thread
implementation and the worker pool remain part of the project.

The Alpha targets Windows x86_64 and Linux x86_64. The release report records
the exact builds and operating systems that passed acceptance. Generate private
game data from a legally installed 14.2.9 dedicated server before the first
start. Connect an offline 14.2.9 client using Direct Connect.

## Configuration and extensions

A first start creates the per-port administration files and the SLForge
layout under the selected application data directory. Explicit TOML keys
retain priority for legacy deployments. The managed host can discover global
and per-port plugins, and plugin settings persist across starts.

- [Dedicated server configuration](vanilla-configuration.md)
- [SLForge installation](slforge-installation.md)

## Known issues

Late SCP-018 bounces and some contact normals diverge. The Chaos vehicle's moving
lethal trigger is not yet animated. SCP-939 sound behavior and other SCP, item,
Remote Admin dummy and seasonal edge cases remain incomplete. Animation hitbox
timing and native Rust SLForge modules remain open. Original-client acceptance,
including SCP-1344, PitDeath and SCP-1507, has not been completed. The server
does not claim full vanilla parity. See [Alpha known issues](alpha-known-issues.md).

## Experimental features

Elevated tick rates and SLForge Stage 1 remain experimental. The packaged
server leaves the CLR host disabled and ships without managed plugins.

## Unsupported features

Official Central Server registration, Northwood verification, EXILED, LabAPI
and Harmony compatibility are outside the supported Alpha scope.
