# Future SLForge migration

SLForge is maintained separately and is not included in this integration. Do not
modify the active SLForge checkout as part of the integration.

Once its C# runtime works and its integration scenarios have been validated:

1. Record the SLForge branch HEAD and its uncommitted state without modifying it.
2. Start a separate staging checkout from the new primary repository's `main`.
3. Review the SLForge commits and replay only the intended changes onto the new
   base, resolving conflicts and checking interactions. Do not merge the old
   SLRusted history into the new repository. If temporary local fetches are used
   for replay, do not push their old refs or commits as ancestors.
4. Run formatting, workspace Clippy and tests, release build, the SLForge runtime
   integration scenarios and an isolated smoke test. Report any unported features.
5. Review the resulting diff and outgoing snapshot for local data, proprietary
   files and secrets, then submit the new branch for review using a normal push.

Keep the original development checkout and history as an archive. Migration is
not complete until the runtime and scenarios are verified against the new base.
