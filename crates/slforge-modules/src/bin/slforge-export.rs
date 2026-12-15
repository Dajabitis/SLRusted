//! Generate and build a managed SDK from explicitly registered Rust contracts.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use slforge_modules::{Contract, GameApp, export, register_builtin_modules};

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

fn upper_first(value: &str) -> String {
    let mut chars = value.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

fn managed_field(field: &str) -> String {
    field.split('_').map(upper_first).collect()
}

fn quoted(value: &str) -> String {
    serde_json::to_string(value).expect("string serialization")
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
            let field = managed_field(stringify!($field));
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
                    let field = managed_field(stringify!($field));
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
            let pascal = managed_field(rust_field);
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
                let name = managed_field(field);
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
    code.push_str("    }\n");
    emit_required_slots(&mut code);
    code.push_str("}\n}\n");
    code
}

// V1 tables are optional, but every slot is required when a table is installed.
// Keep checks in declaration order, without reflection or boxing in the SDK.
fn emit_required_slots(code: &mut String) {
    for (rust_name, _, _, functions) in TABLE_LAYOUTS {
        let table = managed_type(rust_name);
        let extension = rust_name
            .strip_suffix("ApiV1")
            .expect("required slot policy is specific to V1 tables")
            .to_ascii_lowercase();
        code.push_str(&format!(
            "\n    private static void ValidateRequiredSlots(in {table} api)\n    {{\n"
        ));
        for (field, _) in *functions {
            let slot = managed_field(field);
            code.push_str(&format!(
                "        if (api.{slot} == null)\n        {{\n            throw new ArgumentException(\"Incomplete {extension} extension: missing {table}.{slot}\", nameof(api));\n        }}\n"
            ));
        }
        code.push_str("    }\n");
    }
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

fn read_contract(input: &Path) -> Result<Contract, String> {
    let file = std::fs::File::open(input).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 1024 * 1024 {
        return Err("contract file exceeds 1 MiB".into());
    }
    serde_json::from_reader(file).map_err(|e| e.to_string())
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
    if args
        .first()
        .is_some_and(|arg| arg == "--contract-v1-sdk-dll")
    {
        let [_, input, kit, pin] = args.as_slice() else {
            return Err(
                "usage: slforge-export --contract-v1-sdk-dll CONTRACT_JSON KIT_DIR SDK_SHA256"
                    .into(),
            );
        };
        let pin = pin
            .to_str()
            .ok_or("SDK SHA-256 must be ASCII hexadecimal")?;
        let contract = read_contract(Path::new(input))?;
        return export::generate_negotiated_sdk_dll(&contract, Path::new(kit), pin);
    }

    let (contracts, sdk, negotiated) = match args.as_slice() {
        [output, sdk] => {
            let mut app = GameApp::default();
            register_builtin_modules(&mut app)?;
            let output = PathBuf::from(output);
            let contracts = app.contracts().into_iter()
                .map(|contract| (output.join(&contract.namespace), contract))
                .collect::<Vec<_>>();
            (contracts, PathBuf::from(sdk), false)
        }
        [mode, input, output, sdk] if mode == "--contract" || mode == "--contract-check"
                || mode == "--contract-v1" || mode == "--contract-v1-check" => {
            let contract = read_contract(Path::new(input))?;
            if mode == "--contract-check" {
                return export::check(&contract, Path::new(output), Path::new(sdk));
            }
            let output = PathBuf::from(output);
            if mode == "--contract-v1-check" {
                return export::check_negotiated(&contract, &output, Path::new(sdk));
            }
            (vec![(output, contract)], PathBuf::from(sdk), mode == "--contract-v1")
        }
        _ => return Err(
            "usage: slforge-export [--contract|--contract-check|--contract-v1|--contract-v1-check CONTRACT_JSON] OUTPUT_DIR SDK_CSPROJ".into(),
        ),
    };
    for (directory, contract) in contracts {
        if negotiated {
            export::generate_negotiated(&contract, &directory, &sdk)?;
        } else {
            export::generate(&contract, &directory, &sdk)?;
        }
        let mut child = Command::new("dotnet")
            .arg("build")
            .arg(directory.join("Generated.csproj"))
            .arg("-c")
            .arg("Release")
            .args([
                "--nologo",
                "-p:NuGetAudit=false",
                "-p:RestoreIgnoreFailedSources=true",
            ])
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
