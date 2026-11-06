// Reference encodings from the game's Mirror.dll for crates/mirror-proto.

static class MirrorVectors
{
    // Extension methods are invoked by exact signature: overload resolution would need the game's
    // span types.
    static readonly Type Ext = typeof(Mirror.NetworkWriterExtensions);

    static void Call(Mirror.NetworkWriter w, string name, Type t, object? value) =>
        Ext.GetMethod(name, new[] { typeof(Mirror.NetworkWriter), t })!.Invoke(null, new[] { w, value });

    static string Hex(Mirror.NetworkWriter w) => Convert.ToHexString(w.ToArray());

    public static int Write(string path)
    {
        // Registers Writer<T> for the built-in types and messages, like the RuntimeInitializeOnLoad hook.
        typeof(Mirror.NetworkWriter).Assembly.GetType("Mirror.GeneratedNetworkCode")!.GetMethod("InitReadWriters")!.Invoke(null, null);

        var varuints = new ulong[] { 0, 240, 241, 2287, 2288, 67823, 67824, 16777215, 16777216, 0xFFFFFFFF, 0x100000000,
            0xFFFFFFFFFF, 0x10000000000, 0xFFFFFFFFFFFF, 0x1000000000000, 0xFFFFFFFFFFFFFF, ulong.MaxValue };
        var varuintHex = varuints.Select(v =>
        {
            var w = new Mirror.NetworkWriter();
            Mirror.Compression.CompressVarUInt(w, v);
            return Hex(w);
        }).ToList();
        var varints = new long[] { 0, -1, 1, -64, 64, long.MinValue, long.MaxValue };
        var varintHex = varints.Select(v =>
        {
            var w = new Mirror.NetworkWriter();
            Mirror.Compression.CompressVarInt(w, v);
            return Hex(w);
        }).ToList();

        var mixed = new Mirror.NetworkWriter();
        Call(mixed, "WriteString", typeof(string), null);
        Call(mixed, "WriteString", typeof(string), "");
        Call(mixed, "WriteString", typeof(string), "zażółć 🙂");
        Call(mixed, "WriteBytesAndSize", typeof(byte[]), null);
        Call(mixed, "WriteBytesAndSize", typeof(byte[]), new byte[0]);
        Call(mixed, "WriteBytesAndSize", typeof(byte[]), new byte[] { 1, 2, 3 });
        Ext.GetMethod("WriteArray")!.MakeGenericMethod(typeof(int)).Invoke(null, new object?[] { mixed, new[] { 7, -8 } });
        Ext.GetMethod("WriteArray")!.MakeGenericMethod(typeof(int)).Invoke(null, new object?[] { mixed, null });
        Call(mixed, "WriteIntNullable", typeof(int?), null);
        Call(mixed, "WriteIntNullable", typeof(int?), 42);
        Call(mixed, "WriteVector3", typeof(UnityEngine.Vector3), new UnityEngine.Vector3(1.5f, -2f, 3.25f));
        Call(mixed, "WriteQuaternion", typeof(UnityEngine.Quaternion), new UnityEngine.Quaternion(0.1f, 0.2f, 0.3f, 0.9f));
        Call(mixed, "WriteColor32", typeof(UnityEngine.Color32), new UnityEngine.Color32(1, 2, 3, 4));
        Call(mixed, "WriteDouble", typeof(double), 1234.5678);
        Call(mixed, "WriteBool", typeof(bool), true);
        Call(mixed, "WriteULong", typeof(ulong), 0x0102030405060708UL);

        var batcher = new Mirror.Batcher(30);
        for (byte i = 0; i < 5; i++)
        {
            var message = Enumerable.Repeat(i, 10).ToArray();
            batcher.AddMessage(new ArraySegment<byte>(message), 1.5);
        }
        var batches = new List<string>();
        while (true)
        {
            var w = new Mirror.NetworkWriter();
            if (!batcher.GetBatch(w)) break;
            batches.Add(Hex(w));
        }

        var ping = new Mirror.NetworkWriter();
        typeof(Mirror.NetworkMessages).GetMethod("Pack")!.MakeGenericMethod(typeof(Mirror.NetworkPingMessage))
            .Invoke(null, new object[] { new Mirror.NetworkPingMessage(98.25), ping });

        File.WriteAllText(path, System.Text.Json.JsonSerializer.Serialize(new
        {
            generator = "litenet-harness mirror-vectors (game's Mirror.dll)",
            varuints = varuints.Select(v => v.ToString()).ToList(),
            varuint_hex = varuintHex,
            varints = varints.Select(v => v.ToString()).ToList(),
            varint_hex = varintHex,
            mixed_hex = Hex(mixed),
            batches_hex = batches,
            ping_hex = Hex(ping),
        }, new System.Text.Json.JsonSerializerOptions { WriteIndented = true }));
        Console.WriteLine($"wrote {path}");
        return 0;
    }
}
