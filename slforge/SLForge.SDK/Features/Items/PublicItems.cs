using System.Text;
using ContentPlugin = SLForge.SDK.Plugin.Plugin;

namespace SLForge.SDK.Events
{
    /// <summary>
    /// Completed use, delivered in an owner-command phase. State belongs to the item
    /// that was used, even if it has already been consumed or its serial recycled.
    /// </summary>
    public sealed class ItemUsedEvent
    {
        internal ItemUsedEvent(Player player, ItemUseCompletedEvent source)
        {
            Player = player;
            TypeId = source.CustomTypeId!;
            State = source.CustomState!;
        }

        public Player Player { get; }
        public string TypeId { get; }
        public string State { get; }
    }
}

namespace SLForge.SDK.Features.Items
{
    /// <summary>
    /// One definition per plugin registration. Keep per-item data in the item's State,
    /// not in definition fields. Id and Appearance must be constant across instances.
    /// </summary>
    public abstract class CustomItem
    {
        public abstract string Id { get; }
        public virtual string Name => Id;
        public abstract ItemTypeId Appearance { get; }
        protected ContentPlugin Plugin { get; private set; } = null!;
        internal void Bind(ContentPlugin plugin) => Plugin = plugin;
        public virtual void OnUsed(ItemUsedEvent ev) { }
    }

    // Only immutable descriptors are cached. No plugin, player or registration
    // references escape their lifetime through a global type registry.
    internal static class ItemKind<T> where T : CustomItem, new()
    {
        internal static readonly string Id;
        internal static readonly ItemTypeId Appearance;

        static ItemKind()
        {
            var definition = new T();
            Id = definition.Id;
            Appearance = definition.Appearance;
        }
    }

    public readonly partial struct Inventory
    {
        /// <summary>
        /// Give a registered item, optionally with initial UTF-8 state. The same
        /// state follows its native serial and generation on drop and pickup.
        /// </summary>
        public CustomItemInstance Add<T>(string state = "") where T : CustomItem, new()
        {
            ArgumentNullException.ThrowIfNull(state);
            if (state.Length != 0)
            {
                if (state.Contains('\0'))
                    throw new ArgumentException("Item state must not contain NUL.", nameof(state));
                if (state.Length > 16384 || new UTF8Encoding(false, true).GetByteCount(state) > 16384)
                    throw new ArgumentOutOfRangeException(nameof(state));
            }

            var item = CustomItems.SpawnToPlayer(Owner, ItemKind<T>.Id);
            if (state.Length == 0) return item;
            try
            {
                item.SetState(state);
                return item;
            }
            catch
            {
                item.TryDestroy();
                throw;
            }
        }
    }
}
