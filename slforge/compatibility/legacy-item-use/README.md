# Optional item-use source migration

This experimental source file is not included in the default SDK. Only the
dedicated managed migration fixture includes it as a linked source file. To
adapt rebuilt plugin source, explicitly include the file and import
SLForge.Compatibility.LegacyItemUse, or use Events.ItemUse directly.

The four extension methods forward to the same generation-owned channels and
return their original disposal tokens. There is no separate lifetime or
adapter event bus. These helpers cannot restore interface members to an old
binary or keep a previously compiled legacy plugin compatible.

MedkitPulse, MedkitRefill, and CustomItemsFixture use the direct grouped API
in this experimental worktree; they do not depend on these migration helpers.
No project or fixture was built or executed for this source comparison.
This worktree is not a drop-in Alpha candidate.

## Stable event identity vs managed member path

EventKind numbers identify semantic events, not reflection method names.
The experimental grouped SDK preserves the existing IDs and enum names:

| ID | EventKind | Explicit member on IPluginEvents |
| --- | --- | --- |
| 17 | ItemUseStarted | ItemUse.Started |
| 18 | ItemUseActivated | ItemUse.Activated |
| 19 | ItemUseCompleted | ItemUse.Completed |
| 20 | ItemUseCancelled | ItemUse.Cancelled |
| 23 | ReloadStarted | Reload.Started |
| 24 | ReloadCompleted | Reload.Completed |
| 25 | ReloadCancelled | Reload.Cancelled |

Tooling should map these IDs to the explicit paths, not look up the enum name
directly as a method. Each phase still takes its own Action<TEvent>, accepts
priority 0 by default, and returns a generation-owned IDisposable token. This
source migration helper keeps only the four old ItemUse call spellings; it
does not add the old Reload spellings or restore removed interface members.
