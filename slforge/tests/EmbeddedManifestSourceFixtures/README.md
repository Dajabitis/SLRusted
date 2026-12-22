# EmbeddedManifestReader source fixtures

Explicit metadata variants, no game/Host or dependencies. FixtureCase valid, absent, wrong-case, duplicate-field, bad-json, wrong-assembly. Positive valid with entry leaf ReaderFixture.dll is a schema-only metadata witness; the fixture CLR class is deliberately not a functional SLForge plugin. Absence and wrong-case return null; malformed or case-insensitive duplicate JSON fields and wrong entry leaf reject. No fixture has been built/run.

Future test-only PE metadata emitter should generate reserved rows directly rather than patching production packages or depending on C# duplicate-name compiler behavior: two exact ManifestResource rows; exact row linked to AssemblyFile or AssemblyReference; offset outside resources directory, directory beyond file-backed section, negative/oversized/truncated payload length; metadata/resource/file size and row caps. Positive emitter must generate conforming local row plus little-endian length and resource body. Keep invalid fixtures in a separate in-memory/temporary test scope and verify no AssemblyLoadContext or constructor/module initializer is invoked.

No discovery changes, directory/shadow policy, embedded fallback, or ABI effects are implied by this reader. Future caller must use bounded path admission and revalidate the exact copied shadow bytes before activation.
