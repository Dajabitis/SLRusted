# Porting SLForge to the new SLRusted main (historical)

This plan was written during the initial SLForge port. The in-process migration has since replaced
the old bridge/child-host design. Keep this file as historical context; the current architecture is
documented in `docs/slforge-architecture.md` and `docs/slforge-plugin-lifecycle.md`.

Original checklist (completed/partially superseded):

1. Preserve branch and isolate work from other checkouts.
2. Port SDK/host/integration in small reviewable groups and reapply hooks against current server code.
3. Register modules/services at safe server-loop points; keep authoritative state in existing world/session.
4. Run formatting, checks, integration tests, and offline smoke tests with local data.
5. Review diff, avoid game-derived assets, leave merge/push to separately authorized workflow.
