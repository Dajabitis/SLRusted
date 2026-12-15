using System.Text.Json.Serialization;
using SLForge.SDK;
using SLForge.SDK.Plugin;
namespace SLForge.SDK.World.SceneWire;
public enum ScenePhase {@Awake = 0,@Enable = 1,@Update = 2,@Disable = 3,@Destroy = 4,}
public sealed record ScenePose([property: JsonPropertyName("x")] float @X, [property: JsonPropertyName("y")] float @Y, [property: JsonPropertyName("z")] float @Z, [property: JsonPropertyName("qx")] float @Qx, [property: JsonPropertyName("qy")] float @Qy, [property: JsonPropertyName("qz")] float @Qz, [property: JsonPropertyName("qw")] float @Qw, [property: JsonPropertyName("sx")] float @Sx, [property: JsonPropertyName("sy")] float @Sy, [property: JsonPropertyName("sz")] float @Sz);
public sealed record SceneView([property: JsonPropertyName("name")] string @Name, [property: JsonPropertyName("parent")] long @Parent, [property: JsonPropertyName("activeSelf")] bool @ActiveSelf, [property: JsonPropertyName("active")] bool @Active, [property: JsonPropertyName("local")] ScenePose @Local, [property: JsonPropertyName("world")] ScenePose @World);
public sealed record SceneSignal([property: JsonPropertyName("id")] long @Id, [property: JsonPropertyName("phase")] ScenePhase @Phase);
[NegotiatedSlForgeService]
[SlForgeService]
public sealed class SceneCommands : IDisposable {
public const string WireSchemaFingerprint = "sha256:c6af52b13df15fd016273e04d3c1d0332ba80a8c1efd714911807e65c0fbb7de";
readonly NegotiatedService __slforgeService;
public SceneCommands() {
__slforgeService = NegotiatedService.Bind("slforge.scene.lifecycle", 1, WireSchemaFingerprint);
}
public Task<long> @Create(string @name) {
var w = new AbiWriter();
w.String(@name);
var bytes = __slforgeService.Invoke("create", w.ToArray());
var r = new AbiReader(bytes);
var result = r.Int64();
r.Finish();
return Task.FromResult(result);
}
public Task<SceneView> @View(long @id) {
var w = new AbiWriter();
w.Int64(@id);
var bytes = __slforgeService.Invoke("view", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadSceneView(ref r);
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<long>> @Children(long @id) {
var w = new AbiWriter();
w.Int64(@id);
var bytes = __slforgeService.Invoke("children", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<long>(ref r, 8, static (ref AbiReader r1) => r1.Int64());
r.Finish();
return Task.FromResult(result);
}
public Task<bool> @Pose(long @id, bool @local, ScenePose @value) {
var w = new AbiWriter();
w.Int64(@id);
w.Bool(@local);
WriteScenePose(w, @value);
var bytes = __slforgeService.Invoke("pose", w.ToArray());
var r = new AbiReader(bytes);
var result = r.Bool();
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Reparent(long @id, long @parent, bool @preserve) {
var w = new AbiWriter();
w.Int64(@id);
w.Int64(@parent);
w.Bool(@preserve);
var bytes = __slforgeService.Invoke("reparent", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Active(long @id, bool @value) {
var w = new AbiWriter();
w.Int64(@id);
w.Bool(@value);
var bytes = __slforgeService.Invoke("active", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Attach(long @id, bool @updates) {
var w = new AbiWriter();
w.Int64(@id);
w.Bool(@updates);
var bytes = __slforgeService.Invoke("attach", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Enable(long @id, bool @value) {
var w = new AbiWriter();
w.Int64(@id);
w.Bool(@value);
var bytes = __slforgeService.Invoke("enable", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Remove(long @id) {
var w = new AbiWriter();
w.Int64(@id);
var bytes = __slforgeService.Invoke("remove", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Destroy(long @id) {
var w = new AbiWriter();
w.Int64(@id);
var bytes = __slforgeService.Invoke("destroy", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Retire() {
var w = new AbiWriter();
var bytes = __slforgeService.Invoke("retire", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public Task<IReadOnlyList<SceneSignal>> @Advance(float @delta, int @budget) {
var w = new AbiWriter();
w.Single(@delta);
w.Int32(@budget);
var bytes = __slforgeService.Invoke("advance", w.ToArray());
var r = new AbiReader(bytes);
var result = ReadList<SceneSignal>(ref r, 12, static (ref AbiReader r1) => ReadSceneSignal(ref r1));
r.Finish();
return Task.FromResult(result);
}
public void Dispose() {
__slforgeService.Dispose();
}
static void WriteScenePose(AbiWriter w, ScenePose value) {
w.Single(value.@X);
w.Single(value.@Y);
w.Single(value.@Z);
w.Single(value.@Qx);
w.Single(value.@Qy);
w.Single(value.@Qz);
w.Single(value.@Qw);
w.Single(value.@Sx);
w.Single(value.@Sy);
w.Single(value.@Sz);
}
static ScenePose ReadScenePose(ref AbiReader r) {
return new ScenePose(r.Single(), r.Single(), r.Single(), r.Single(), r.Single(), r.Single(), r.Single(), r.Single(), r.Single(), r.Single());
}
static void WriteSceneView(AbiWriter w, SceneView value) {
w.String(value.@Name);
w.Int64(value.@Parent);
w.Bool(value.@ActiveSelf);
w.Bool(value.@Active);
WriteScenePose(w, value.@Local);
WriteScenePose(w, value.@World);
}
static SceneView ReadSceneView(ref AbiReader r) {
return new SceneView(r.String(), r.Int64(), r.Bool(), r.Bool(), ReadScenePose(ref r), ReadScenePose(ref r));
}
static void WriteSceneSignal(AbiWriter w, SceneSignal value) {
w.Int64(value.@Id);
w.Int32((int)value.@Phase);
}
static SceneSignal ReadSceneSignal(ref AbiReader r) {
return new SceneSignal(r.Int64(), (ScenePhase)r.Int32());
}
static IReadOnlyList<T> ReadList<T>(ref AbiReader r, int minimum, ReadItem<T> read) { var size = r.UInt32(); if (size > (uint)(r.Remaining / minimum) || size > 1048576) throw new InvalidDataException("Invalid ABI list length"); var count = (int)size; var items = new T[count]; for (var i = 0; i < count; i++) items[i] = read(ref r); return items; }
delegate T ReadItem<T>(ref AbiReader r);
}
