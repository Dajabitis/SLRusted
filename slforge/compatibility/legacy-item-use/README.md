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
