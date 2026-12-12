//! Generate and build a managed SDK from explicitly registered Rust contracts.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use slforge_modules::{Contract, GameApp, register_builtin_modules};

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
        "using System.Text.Json.Serialization;\nusing SLForge.SDK;\nnamespace {};\n",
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
        "// <auto-generated by slforge-export />\nusing System.Runtime.InteropServices;\n",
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
            let fields = match ($name, field.as_str(), ty.as_str()) {
                ("PlayerStateNative" | "PoseNative", "Position", "[f32;3]") => {
                    "float X, Y, Z".into()
                }
                ("PoseNative", "Rotation", "[f32;4]") => "float Qx, Qy, Qz, Qw".into(),
                ("PoseNative", "Scale", "[f32;3]") => "float Sx, Sy, Sz".into(),
                ("PrimitiveNative", "Color", "[f32;4]") => "float R, G, B, A".into(),
                (_, _, "[f32;3]") => format!("float {field}X, {field}Y, {field}Z"),
                (_, _, "[f32;4]") => format!("float {field}X, {field}Y, {field}Z, {field}W"),
                ("InventoryEntry" | "AmmoEntry", "ItemType", _) => {
                    format!("readonly {} ItemTypeId", managed_type(&ty))
                }
                ("InventoryEntry" | "AmmoEntry", _, _) => {
                    format!("readonly {} {field}", managed_type(&ty))
                }
                _ => format!("{} {field}", managed_type(&ty)),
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
    code
}

#[test]
fn managed_game_tables_match_host() {
    assert_eq!(
        include_str!("../../../../slforge/SLForge.SDK/GameTables.g.cs").replace("\r\n", "\n"),
        game_bindings(),
        "regenerate with slforge-export --game-tables"
    );
}

fn run() -> Result<(), String> {
    if std::env::args_os().skip(1).eq(["--game-tables"]) {
        return std::fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slforge/SLForge.SDK/GameTables.g.cs"),
            game_bindings(),
        )
        .map_err(|e| e.to_string());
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
