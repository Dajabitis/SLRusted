# Intake of an independently sanctioned full schema

Only run this on a legitimately supplied build-27538155 interoperability package. Obtain the exact
schema SHA-256 from the independent trusted handoff, not by accepting the candidate's own assertion.
A digest by itself neither establishes provenance nor gives permission. The reference fragment
is the exact 12-enum/33-weight/5-holiday/77-effect DTO projection produced by ordinary_fragment.py.

```
python -I -B tools/schema-extract/check_ordinary_candidate.py <sanctioned-schema> <qualified-ordinary-fragment> --approved-sha256 <trusted-pin>
python -I -B tools/schema-extract/test_ordinary_candidate.py
```

This read-only check neither produces any data nor publishes accepted inputs. In contrast to the
packager it compares known **individual ordinary values**: signed enum aliases and declaration order,
actual item/holiday rules and effect availability in the representation the Rust reader consumes.
The numeric game_version requirement follows crates/sl-proto/tests/release_fixture_preflight.rs;
the build identifier belongs in independent provenance. The four required contract families must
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
