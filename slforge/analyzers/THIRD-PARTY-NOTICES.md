# Third-party notices for `slforge/analyzers`

The analyzer and test projects declare the following third-party NuGet packages. They are
**not vendored or downloaded** in this DX source window; restore is queued under
`Q-DX-03` in `docs/dx/status/BUILD-QUEUE.md`. When restored, each package remains subject
to its own license. This file records names, pinned versions, license identifiers and
upstream locations for review; it is not legal advice and does not replace the license
texts shipped with the packages.

| Package | Version | License | Declared in | Upstream / license reference |
|---------|---------|---------|-------------|-------------------------------|
| `Microsoft.CodeAnalysis.CSharp` | 4.8.0 | MIT | Analyzer, Tests | <https://github.com/dotnet/roslyn> · <https://www.nuget.org/packages/Microsoft.CodeAnalysis.CSharp/4.8.0> |
| `Microsoft.CodeAnalysis.Analyzers` | 3.3.4 | MIT | Analyzer | <https://github.com/dotnet/roslyn-analyzers> · <https://www.nuget.org/packages/Microsoft.CodeAnalysis.Analyzers/3.3.4> |
| `Microsoft.NET.Test.Sdk` | 17.11.1 | MIT | Tests | <https://github.com/microsoft/vstest> · <https://www.nuget.org/packages/Microsoft.NET.Test.Sdk/17.11.1> |
| `xunit` | 2.9.2 | Apache-2.0 | Tests | <https://github.com/xunit/xunit> · <https://www.nuget.org/packages/xunit/2.9.2> |
| `xunit.runner.visualstudio` | 2.8.2 | Apache-2.0 | Tests | <https://github.com/xunit/visualstudio.xunit> · <https://www.nuget.org/packages/xunit.runner.visualstudio/2.8.2> |

In-repository project references (not third-party):

- `SLForge.Analyzers` project itself, referenced by the test project.
- `SLForge.SDK` project (`2.0.0`), referenced **only** by the test project so fixture
  sources compile against the real SDK surface. The analyzer project does not reference
  the SDK.

Notes:

- `Microsoft.CodeAnalysis.CSharp` and `Microsoft.CodeAnalysis.Analyzers` are referenced
  with `PrivateAssets="all"` in the analyzer project, so they do not flow to a consumer as
  transitive package references.
- `xunit.runner.visualstudio` is referenced with `PrivateAssets="all"` in the test project.
- The repository had no top-level `LICENSE` file at the time of this change. These notices
  do not modify the repository's licensing.
- No package source, checksum or lock file is committed; versions are pinned exactly in the
  project files so the approved restore can resolve the same versions.
