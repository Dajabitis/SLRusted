# {{PLUGIN_NAME}} (Custom Items template)

This READY template registers one custom item type and shows its normal lifecycle:

- `OnServerReady` calls `CustomItems.Register<ExampleCustomItem>()` after the plugin id and game API are available.
- The admin command `give-example-item <player>` (permission `AdminPermission.GivingItems`) queues an owner action and grants the item with `player.Inventory.Add<ExampleCustomItem>("charges:1")`.
- `ExampleCustomItem.OnUsed` runs on the owner queue after completed use and heals the using player by 25.

## Important behavior

- The custom item is rendered using the vanilla `ItemTypeId.Medkit` appearance. Clients never see a custom enum value.
- The item `Id` is `{{PLUGIN_ID}}:example-item`, so it is unique server-wide as long as the plugin id is unique.
- Per-instance data belongs in `State`, read through `ItemUsedEvent.State`. The definition object is shared by all instances.
- `IPluginCustomItems` documents registration as "register once from `OnServerReady`". Use that phase, and queue owner work that depends on the registration.
- On unload or reload, the host removes the registration and destroys its live instances.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
