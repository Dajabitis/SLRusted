# Intake of an independently sanctioned full schema

Only run this on a legitimately supplied build-27538155 interoperability package. Obtain the exact
schema SHA-256 from the independent trusted handoff, not by accepting the candidate's own assertion.
A digest by itself neither establishes provenance nor gives permission. The reference fragment
is the observed **v2 partial** (SHA-256 `1c602818de724aaf9ef012f6fdfebaef9a3b47d6cd2ebb43c28c095906d411a2`).
It preserves the 12 enum families, 33 class-level weight rules, 5 holiday rules and 77 effect
entries from the authored projection. Only the v2 fragment can serve as the reference; it is
never accepted as the candidate itself.

```
python -I -B tools/schema-extract/check_ordinary_candidate.py <sanctioned-schema> <pinned-v2-partial> --approved-sha256 <trusted-pin>
python -I -B tools/schema-extract/test_ordinary_candidate.py
```

This read-only check neither produces any data nor publishes accepted inputs. In contrast to the
packager it compares known **individual ordinary values**: signed enum aliases and declaration order,
actual item/holiday rules and effect availability in the representation the Rust reader consumes.
The required numeric game_version is read from the pinned stock observation (official Linux PB2
build 27538155, public version bytes 15, 0, 0), not guessed from a test fixture or build label.
The build identifier must still have independent provenance. The 36 per-template Weight observations
are evidence from that stock run; this schema preflight compares class-level rules, not item
template instances. The four required contract families must
have nonempty collections with basic DTO shapes; nested behaviour members must be JSON objects.
This is not full Rust deserialization. The short names of the pinned ordinary enums must resolve
uniquely: sl-world rejects ambiguous ItemType, and sl-proto's short-name lookups use the first match.
Unrelated homonyms are not prohibited. Game-specific coverage, identity values and writer implementations are **not evaluated**.
Protected fields are not used or emitted. Never interpret MATCH as proof of complete game-specific
routes, type/writer tables, world templates, sanctioned provenance or a successful launch.

The historical two-argument producer enumerates multiple modules, then inspects global Weaver
registrations. Filtering its final JSON is not a safe bounded entry point. The dedicated public
Room.Shape proof reads a named getter and its named enum; the upstream public LabAPI wrapper
catalog is not a build-specific authoritative catalog of all game messages, behaviours or writers.
An explicit authoritative build-specific game type catalog and the corresponding qualified writer
contract remain missing. No mixed-mode execution or substitution with upstream generic Mirror data.
