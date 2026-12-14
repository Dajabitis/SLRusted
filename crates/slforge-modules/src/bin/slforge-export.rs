//! Generate and build a managed SDK from explicitly registered Rust contracts.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use slforge_modules::{Contract, GameApp, register_builtin_modules};

// --- ABI layout collection -------------------------------------------------
// The Rust contracts are expanded once more at module level into real
// repr(C) structs so the generator emits offsets/sizes/alignments measured
// by this compiler instead of hand-computed values. The generated C# side
// re-checks them independently through Marshal.OffsetOf.
#[repr(C)]
#[derive(Default)]
pub struct Handle {
    #[allow(dead_code)]
    pub id: u32,
    #[allow(dead_code)]
    pub generation: u32,
}

macro_rules! game_records {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[derive(Default)]
            #[allow(dead_code)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
        #[allow(dead_code)]
        pub const RECORD_LAYOUTS: &[(&str, usize, usize, &[(&str, &str, usize, usize)])] = &[
            $(
                (stringify!($name), std::mem::size_of::<$name>(), std::mem::align_of::<$name>(), &[
                    $( (stringify!($field), stringify!($ty), std::mem::offset_of!($name, $field), std::mem::align_of::<$ty>()), )*
                ]),
            )*
        ];
    };
}
include!("../../../slforge-inprocess/src/abi_records.rs");

macro_rules! game_tables {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[allow(dead_code)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
        #[allow(dead_code)]
        pub const TABLE_LAYOUTS: &[(&str, usize, usize, &[(&str, &str)])] = &[
            $(
                (stringify!($name), std::mem::size_of::<$name>(), std::mem::align_of::<$name>(), &[
                    $( (stringify!($field), stringify!($ty)), )*
                ]),
            )*
        ];
    };
}
include!("../../../slforge-inprocess/src/abi_tables.rs");

/// C# member names for one Rust field, mirroring emit_field's array
/// expansion. Returns (member name, byte delta from the field offset).
fn cs_members(record: &str, field: &str, ty: &str) -> Vec<(String, usize)> {
    let compact = ty.replace(' ', "");
    let names: Vec<&str> = match (record, field, compact.as_str()) {
        ("PlayerStateNative" | "PoseNative", "Position", "[f32;3]") => vec!["X", "Y", "Z"],
        ("PoseNative", "Rotation", "[f32;4]") => vec!["Qx", "Qy", "Qz", "Qw"],
        ("PoseNative", "Scale", "[f32;3]") => vec!["Sx", "Sy", "Sz"],
        ("PrimitiveNative", "Color", "[f32;4]") => vec!["R", "G", "B", "A"],
        (_, _, "[f32;3]") => {
            return vec![
                (format!("{field}X"), 0),
                (format!("{field}Y"), 4),
                (format!("{field}Z"), 8),
            ];
        }
        (_, _, "[f32;4]") => {
            return vec![
                (format!("{field}X"), 0),
                (format!("{field}Y"), 4),
                (format!("{field}Z"), 8),
                (format!("{field}W"), 12),
            ];
        }
        ("InventoryEntry" | "AmmoEntry", "ItemType", _) => vec!["ItemTypeId"],
        _ => return vec![(field.to_owned(), 0)],
    };
    names
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name.to_owned(), i * 4))
        .collect()
}

/// C# declaration fragment for one Rust field (scalar type on the first
/// member, bare names after), derived from cs_members so declarations and
/// generated offset checks can never disagree on member names.
fn cs_decl(record: &str, field: &str, ty: &str) -> String {
    let compact = ty.replace(' ', "");
    match compact.as_str() {
        "[f32;3]" | "[f32;4]" => {
            let members = cs_members(record, field, ty);
            let mut decl = format!("float {}", members[0].0);
            for (name, _) in &members[1..] {
                decl.push_str(&format!(", {name}"));
            }
            decl
        }
        _ => format!("{} {field}", managed_type(&compact)),
    }
}

fn abi_manifest() -> String {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x86-64",
        other => other,
    };
    let mut manifest = format!(
        "slforge-abi-v1 arch={arch} ptr-size={} convention=externC record-count={} table-count={}\n",
        std::mem::size_of::<usize>(),
        RECORD_LAYOUTS.len(),
        TABLE_LAYOUTS.len()
    );
    for (name, size, align, fields) in RECORD_LAYOUTS {
        let fields = fields
            .iter()
            .map(|(field, ty, offset, falign)| {
                format!("{}:{}@{}:{}", field, ty.replace(' ', ""), offset, falign)
            })
            .collect::<Vec<_>>()
            .join(",");
        manifest.push_str(&format!(
            "record {name} size={size} align={align} fields={fields}\n"
        ));
    }
    for (name, size, align, functions) in TABLE_LAYOUTS {
        let functions = functions
            .iter()
            .map(|(field, ty)| format!("{}:{}", field, ty.replace(char::is_whitespace, "")))
            .collect::<Vec<_>>()
            .join(",");
        manifest.push_str(&format!(
            "table {name} size={size} align={align} functions={functions}\n"
        ));
    }
    manifest
}

fn abi_fingerprint() -> String {
    // FNV-1a 64 over the canonical manifest; diagnostic identity only.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in abi_manifest().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

fn fingerprint_file() -> String {
    format!(
        "// <auto-generated by slforge-export --game-tables; do not edit>\n\
         pub const ABI_FINGERPRINT: &str = {};\n\
         pub const ABI_MANIFEST: &str = {};\n",
        quoted(&abi_fingerprint()),
        quoted(&abi_manifest())
    )
}

fn ident(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn checked_type(value: &str, contract: &Contract) -> bool {
    if ["long", "int", "double", "float", "bool", "string"].contains(&value) {
        return true;
    }
    if let Some(inner) = value
        .strip_prefix("IReadOnlyList<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return checked_type(inner, contract);
    }
    contract
        .dtos
        .iter()
        .any(|dto| dto.name == value && ident(value))
        || contract
            .enums
            .iter()
            .any(|item| item.name == value && ident(value))
}

fn upper_first(value: &str) -> String {
    let mut chars = value.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

fn quoted(value: &str) -> String {
    serde_json::to_string(value).expect("string serialization")
}

fn is_dto(ty: &str, contract: &Contract) -> bool {
    contract.dtos.iter().any(|d| d.name == ty)
}
fn is_enum(ty: &str, contract: &Contract) -> bool {
    contract.enums.iter().any(|e| e.name == ty)
}

fn write_abi(code: &mut String, expr: &str, ty: &str, contract: &Contract) {
    match ty {
        "bool" => code.push_str(&format!("w.Bool({expr});\n")),
        "int" => code.push_str(&format!("w.Int32({expr});\n")),
        "long" => code.push_str(&format!("w.Int64({expr});\n")),
        "float" => code.push_str(&format!("w.Single({expr});\n")),
        "double" => code.push_str(&format!("w.Double({expr});\n")),
        "string" => code.push_str(&format!("w.String({expr});\n")),
        _ if is_enum(ty, contract) => code.push_str(&format!("w.Int32((int){expr});\n")),
        _ if is_dto(ty, contract) => code.push_str(&format!("Write{ty}(w, {expr});\n")),
        _ if ty.starts_with("IReadOnlyList<") => {
            let inner = &ty["IReadOnlyList<".len()..ty.len() - 1];
            code.push_str(&format!(
                "w.UInt32(checked((uint){expr}.Count));\nforeach (var item in {expr}) {{\n"
            ));
            write_abi(code, "item", inner, contract);
            code.push_str("}\n");
        }
        _ => panic!("unsupported type {ty}"),
    }
}

fn read_abi(ty: &str, contract: &Contract) -> String {
    match ty {
        "bool" => "r.Bool()".into(),
        "int" => "r.Int32()".into(),
        "long" => "r.Int64()".into(),
        "float" => "r.Single()".into(),
        "double" => "r.Double()".into(),
        "string" => "r.String()".into(),
        _ if is_enum(ty, contract) => format!("({ty})r.Int32()"),
        _ if is_dto(ty, contract) => format!("Read{ty}(ref r)"),
        _ if ty.starts_with("IReadOnlyList<") => {
            let inner = &ty["IReadOnlyList<".len()..ty.len() - 1];
            let read = read_abi(inner, contract);
            format!(
                "ReadList(ref r, (ref AbiReader r2) => {read})",
                read = read.replace("ref r", "ref r2")
            )
        }
        _ => panic!("unsupported type {ty}"),
    }
}

fn generate(contract: &Contract, out: &Path, sdk: &Path) -> Result<(), String> {
    if contract.version == 0
        || contract.service_id.is_empty()
        || !ident(&contract.class_name)
        || !contract.namespace.split('.').all(ident)
    {
        return Err("invalid contract identity".into());
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut code = format!(
        "using System.Text.Json.Serialization;\nusing SLForge.SDK;\nusing SLForge.SDK.Plugin;\nnamespace {};\n",
        contract.namespace
    );
    for item in &contract.enums {
        if !ident(&item.name)
            || item.values.is_empty()
            || item.values.iter().any(|v| !ident(&v.name))
        {
            return Err("invalid enum".into());
        }
        code.push_str(&format!("public enum {} {{", item.name));
        for value in &item.values {
            code.push_str(&format!("@{} = {},", value.name, value.value));
        }
        code.push_str("}\n");
    }
    for dto in &contract.dtos {
        if !ident(&dto.name) {
            return Err("invalid DTO name".into());
        }
        let mut fields = Vec::new();
        for field in &dto.fields {
            if !ident(&field.name) || !checked_type(&field.cs_type, contract) {
                return Err("unsupported DTO field".into());
            }
            fields.push(format!(
                "[property: JsonPropertyName({})] {} @{}",
                quoted(&field.name),
                field.cs_type,
                upper_first(&field.name)
            ));
        }
        code.push_str(&format!(
            "public sealed record {}({});\n",
            dto.name,
            fields.join(", ")
        ));
    }

    // ABI helpers for DTOs and lists
    let mut helpers = String::new();
    for dto in &contract.dtos {
        helpers.push_str(&format!(
            "static void Write{n}(AbiWriter w, {n} value) {{\n",
            n = dto.name
        ));
        for field in &dto.fields {
            let expr = format!("value.@{}", upper_first(&field.name));
            write_abi(&mut helpers, &expr, &field.cs_type, contract);
        }
        helpers.push_str("}\n");
        helpers.push_str(&format!(
            "static {n} Read{n}(ref AbiReader r) {{\n",
            n = dto.name
        ));
        let mut args = Vec::new();
        for field in &dto.fields {
            let read = read_abi(&field.cs_type, contract);
            args.push(read);
        }
        helpers.push_str(&format!(
            "return new {n}({});\n}}\n",
            args.join(", "),
            n = dto.name
        ));
    }
    let has_list = contract
        .methods
        .iter()
        .any(|m| m.result.starts_with("IReadOnlyList<"))
        || contract.dtos.iter().any(|d| {
            d.fields
                .iter()
                .any(|f| f.cs_type.starts_with("IReadOnlyList<"))
        });
    if has_list {
        helpers.push_str("static IReadOnlyList<T> ReadList<T>(ref AbiReader r, ReadItem<T> read) { var count = checked((int)r.UInt32()); var items = new T[count]; for (var i = 0; i < count; i++) items[i] = read(ref r); return items; }\ndelegate T ReadItem<T>(ref AbiReader r);\n");
    }

    code.push_str(&format!(
        "[SlForgeService]\npublic sealed class {} : IDisposable {{\n",
        contract.class_name
    ));
    for event in &contract.events {
        if !ident(&event.cs_name) || !checked_type(&event.payload, contract) {
            return Err("unsupported event".into());
        }
        code.push_str(&format!(
            "public event Action<{}>? @{};\nreadonly IDisposable sub_{};\n",
            event.payload, event.cs_name, event.cs_name
        ));
    }
    code.push_str(&format!("public {}() {{\n", contract.class_name));
    for event in &contract.events {
        let read = read_abi(&event.payload, contract);
        code.push_str(&format!(
            "sub_{ev} = SlForgeNative.Subscribe({svc}, {ver}, {name}, payload => {{ var r = new AbiReader(payload); var value = {read}; r.Finish(); @{}?.Invoke(value); }});\n",
            event.cs_name, ev = event.cs_name, svc = quoted(&contract.service_id), ver = contract.version, name = quoted(&event.name), read = read
        ));
    }
    code.push_str("}\n");

    for method in &contract.methods {
        if !ident(&method.cs_name) || !checked_type(&method.result, contract) {
            return Err("unsupported method".into());
        }
        let mut parameters = Vec::new();
        for parameter in &method.parameters {
            if !ident(&parameter.name) || !checked_type(&parameter.cs_type, contract) {
                return Err("unsupported parameter".into());
            }
            parameters.push(format!("{} @{}", parameter.cs_type, parameter.name));
        }
        code.push_str(&format!(
            "public Task<{}> @{}({}) {{\nvar w = new AbiWriter();\n",
            method.result,
            method.cs_name,
            parameters.join(", ")
        ));
        for parameter in &method.parameters {
            write_abi(
                &mut code,
                &format!("@{}", parameter.name),
                &parameter.cs_type,
                contract,
            );
        }
        let read = read_abi(&method.result, contract);
        code.push_str(&format!(
            "var bytes = SlForgeNative.Invoke({svc}, {ver}, {name}, w.ToArray());\nvar r = new AbiReader(bytes);\nvar result = {read};\nr.Finish();\nreturn Task.FromResult(result);\n}}\n",
            svc = quoted(&contract.service_id), ver = contract.version, name = quoted(&method.name), read = read
        ));
    }

    code.push_str("public void Dispose() {\n");
    for event in &contract.events {
        code.push_str(&format!("sub_{}.Dispose();\n", event.cs_name));
    }
    code.push_str("}\n");
    code.push_str(&helpers);
    code.push_str("}\n");

    let sdk_path = sdk.canonicalize().map_err(|e| e.to_string())?;
    let sdk_path = sdk_path.to_string_lossy();
    let sdk = sdk_path
        .strip_prefix(r"\\?\")
        .unwrap_or(&sdk_path)
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let project = format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net8.0</TargetFramework><Nullable>enable</Nullable><ImplicitUsings>enable</ImplicitUsings><AssemblyName>{}</AssemblyName></PropertyGroup><ItemGroup><ProjectReference Include=\"{}\" /></ItemGroup></Project>",
        contract.namespace, sdk
    );
    std::fs::write(out.join("Generated.cs"), code).map_err(|e| e.to_string())?;
    std::fs::write(out.join("Generated.csproj"), project).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("contract.json"),
        serde_json::to_vec_pretty(contract).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn managed_type(ty: &str) -> String {
    let compact = ty.replace(' ', "");
    match compact.as_str() {
        "*mut()" => "IntPtr".into(),
        "Handle" => "EntityHandle".into(),
        "InventoryEntryV1" => "InventoryEntry".into(),
        "AmmoEntryV1" => "AmmoEntry".into(),
        "i32" => "int".into(),
        "u32" => "uint".into(),
        "u64" => "ulong".into(),
        "u8" => "byte".into(),
        "f32" => "float".into(),
        "f64" => "double".into(),
        name if name.starts_with('*') => {
            let inner = name
                .strip_prefix("*const")
                .or_else(|| name.strip_prefix("*mut"))
                .expect("pointer type");
            format!("{}*", managed_type(inner))
        }
        name if name.ends_with("V1") => format!("{}Native", name.trim_end_matches("V1")),
        _ => panic!("unsupported SLForge ABI type {ty}"),
    }
}

fn game_bindings() -> String {
    let mut code = String::from(
        "// <auto-generated by slforge-export />\n// Do not edit; regenerate with: cargo run -p slforge-modules --bin slforge-export -- --game-tables\nusing System.Runtime.InteropServices;\n",
    );
    macro_rules! emit_record {
        ($name:ident) => {{
            let name = managed_type(stringify!($name));
            let access = match name.as_str() {
                "InventoryEntry" | "AmmoEntry" => "public readonly",
                _ => "internal",
            };
            code.push_str(&format!(
                "\n[StructLayout(LayoutKind.Sequential)]\n{access} partial struct {name}\n{{\n"
            ));
        }};
    }
    macro_rules! emit_field {
        ($name:expr, $field:ident, $ty:ty) => {{
            let field = stringify!($field)
                .split('_')
                .map(upper_first)
                .collect::<String>();
            let ty = stringify!($ty).replace(' ', "");
            let fields = match ($name, field.as_str()) {
                ("InventoryEntry" | "AmmoEntry", "ItemType") => {
                    format!("readonly {} ItemTypeId", managed_type(&ty))
                }
                ("InventoryEntry" | "AmmoEntry", _) => {
                    format!("readonly {} {field}", managed_type(&ty))
                }
                _ => cs_decl($name, &field, &ty),
            };
            code.push_str(&format!("    public {fields};\n"));
        }};
    }
    // Public inventory entries live with the Items facades; every other record is
    // an internal native layout type under SLForge.SDK.Native. Block namespaces:
    // a file may contain only one file-scoped namespace declaration.
    code.push_str("\nnamespace SLForge.SDK.Features.Items\n{\n");
    macro_rules! game_records {
        ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {{
            $(
                let record_name = managed_type(stringify!($name));
                if matches!(record_name.as_str(), "InventoryEntry" | "AmmoEntry") {
                    emit_record!($name);
                    $(emit_field!(record_name.as_str(), $field, $ty);)*
                    code.push_str("}\n");
                }
            )*
        }};
    }
    include!("../../../slforge-inprocess/src/abi_records.rs");
    code.push_str("}\n\nnamespace SLForge.SDK.Native\n{\n");
    macro_rules! game_records {
        ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {{
            $(
                let record_name = managed_type(stringify!($name));
                if !matches!(record_name.as_str(), "InventoryEntry" | "AmmoEntry") {
                    emit_record!($name);
                    $(emit_field!(record_name.as_str(), $field, $ty);)*
                    code.push_str("}\n");
                }
            )*
        }};
    }
    include!("../../../slforge-inprocess/src/abi_records.rs");
    macro_rules! game_tables {
        ($($name:ident { $(pub $field:ident: unsafe extern "C" fn($($arg:ty),*) -> $ret:ty,)* })*) => {{
            $(
                code.push_str(&format!("\n[StructLayout(LayoutKind.Sequential)]\ninternal unsafe struct {}\n{{\n", managed_type(stringify!($name))));
                $(
                    let field = stringify!($field).split('_').map(upper_first).collect::<String>();
                    let types = [$(managed_type(stringify!($arg)),)* managed_type(stringify!($ret))];
                    code.push_str(&format!("    public delegate* unmanaged[Cdecl]<{}> {field};\n", types.join(", ")));
                )*
                code.push_str("}\n");
            )*
        }};
    }
    include!("../../../slforge-inprocess/src/abi_tables.rs");
    code.push_str("}\n");

    // Generated layout verification + contract identity. Sizes, alignments
    // and offsets come from the Rust compiler's own layout of the contracts
    // (RECORD_LAYOUTS above); the C# side checks them independently.
    let field_count: usize = RECORD_LAYOUTS.iter().map(|record| record.3.len()).sum();
    code.push_str(
        "\nnamespace SLForge.SDK.Native\n{\npublic static unsafe partial class SlForgeGame\n{\n",
    );
    code.push_str(&format!(
        "    internal const string AbiFingerprint = {};\n",
        quoted(&abi_fingerprint())
    ));
    code.push_str(&format!(
        "    internal const string AbiManifest = {};\n",
        quoted(&abi_manifest())
    ));
    code.push_str(&format!(
        "    internal const int AbiRecordCount = {};\n    internal const int AbiFieldCount = {};\n",
        RECORD_LAYOUTS.len(),
        field_count
    ));
    code.push_str(
        "    internal static void VerifyGeneratedLayout()\n    {\n\
         static void Check<T>(int size, int align, params (string Field, int Offset, int Align)[] fields) where T : unmanaged\n    {\n\
         if (sizeof(T) != size)\n        \
         throw new ArgumentException($\"ABI layout mismatch for {typeof(T).Name}: size {sizeof(T)} != {size}\");\n\
         if (size % align != 0)\n        \
         throw new ArgumentException($\"ABI layout mismatch for {typeof(T).Name}: size {size} is not a multiple of alignment {align}\");\n\
         foreach (var (field, offset, fieldAlign) in fields)\n        {\n        \
         int actual = (int)System.Runtime.InteropServices.Marshal.OffsetOf<T>(field);\n        \
         if (actual != offset)\n            \
         throw new ArgumentException($\"ABI layout mismatch for {typeof(T).Name}.{field}: offset {actual} != {offset}\");\n        \
         if (actual % fieldAlign != 0)\n            \
         throw new ArgumentException($\"ABI layout mismatch for {typeof(T).Name}.{field}: offset {actual} is not {fieldAlign}-aligned\");\n        }\n    }\n",
    );
    for (rust_name, size, align, fields) in RECORD_LAYOUTS {
        let cs_name = managed_type(rust_name);
        let qualified = match cs_name.as_str() {
            "InventoryEntry" | "AmmoEntry" => {
                format!("SLForge.SDK.Features.Items.{cs_name}")
            }
            _ => cs_name.clone(),
        };
        let mut entries = Vec::new();
        for (rust_field, ty, offset, falign) in *fields {
            let pascal = rust_field.split('_').map(upper_first).collect::<String>();
            for (member, delta) in cs_members(&cs_name, &pascal, ty) {
                entries.push(format!("(\"{member}\", {}, {falign})", offset + delta));
            }
        }
        code.push_str(&format!(
            "    Check<{qualified}>({size}, {align}, {});\n",
            entries.join(", ")
        ));
    }
    for (rust_name, size, align, functions) in TABLE_LAYOUTS {
        let cs_name = managed_type(rust_name);
        let entries = functions
            .iter()
            .enumerate()
            .map(|(slot, (field, _))| {
                let name = field.split('_').map(upper_first).collect::<String>();
                format!(
                    "(nameof({cs_name}.{name}), {}, {align})",
                    slot * std::mem::size_of::<usize>()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        code.push_str(&format!(
            "    Check<{cs_name}>({size}, {align}, {entries});\n"
        ));
    }
    code.push_str("    }\n}\n}\n");
    code
}

#[test]
fn managed_game_tables_match_host() {
    assert_eq!(
        include_str!("../../../../slforge/SLForge.SDK/GameTables.g.cs").replace("\r\n", "\n"),
        game_bindings(),
        "regenerate with slforge-export --game-tables"
    );
    assert_eq!(
        include_str!("../../../slforge-inprocess/src/abi_fingerprint.rs").replace("\r\n", "\n"),
        fingerprint_file(),
        "regenerate with slforge-export --game-tables"
    );
}

fn game_tables_paths() -> (PathBuf, PathBuf) {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    (
        manifest_dir.join("../../slforge/SLForge.SDK/GameTables.g.cs"),
        manifest_dir.join("../slforge-inprocess/src/abi_fingerprint.rs"),
    )
}

fn check_file(path: &Path, expected: &str) -> Result<(), String> {
    let actual = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if actual.replace("\r\n", "\n") != expected {
        return Err(format!(
            "{} is stale; regenerate with: cargo run -p slforge-modules --bin slforge-export -- --game-tables",
            path.display()
        ));
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (tables_path, fingerprint_path) = game_tables_paths();
    if args == ["--game-tables"] {
        std::fs::write(&tables_path, game_bindings()).map_err(|e| e.to_string())?;
        return std::fs::write(&fingerprint_path, fingerprint_file()).map_err(|e| e.to_string());
    }
    if args == ["--game-tables-check"] {
        check_file(&tables_path, &game_bindings())?;
        return check_file(&fingerprint_path, &fingerprint_file());
    }
    let mut args = std::env::args_os().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: slforge-export OUTPUT_DIR SDK_CSPROJ")?,
    );
    let sdk = PathBuf::from(
        args.next()
            .ok_or("usage: slforge-export OUTPUT_DIR SDK_CSPROJ")?,
    );
    if args.next().is_some() {
        return Err("too many arguments".into());
    }
    let mut app = GameApp::default();
    register_builtin_modules(&mut app)?;
    for contract in app.contracts() {
        let directory = out.join(&contract.namespace);
        generate(&contract, &directory, &sdk)?;
        let mut child = Command::new("dotnet")
            .arg("build")
            .arg(directory.join("Generated.csproj"))
            .arg("-c")
            .arg("Release")
            .arg("--nologo")
            .spawn()
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err(format!("SDK build failed: {status}"));
                }
                break;
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "SDK build timed out; process {} was not forcibly stopped",
                    child.id()
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
