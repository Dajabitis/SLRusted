//! Managed wrappers for opt-in, explicit, statically registered contracts.
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::Contract;

fn ident(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn checked_type(value: &str, contract: &Contract) -> bool {
    if ["long", "int", "uint", "double", "float", "bool", "string"].contains(&value) {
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

fn write_abi(code: &mut String, expr: &str, ty: &str, contract: &Contract, depth: usize) {
    match ty {
        "bool" => code.push_str(&format!("w.Bool({expr});\n")),
        "int" => code.push_str(&format!("w.Int32({expr});\n")),
        "uint" => code.push_str(&format!("w.UInt32({expr});\n")),
        "long" => code.push_str(&format!("w.Int64({expr});\n")),
        "float" => code.push_str(&format!("w.Single({expr});\n")),
        "double" => code.push_str(&format!("w.Double({expr});\n")),
        "string" => code.push_str(&format!("w.String({expr});\n")),
        _ if is_enum(ty, contract) => code.push_str(&format!("w.Int32((int){expr});\n")),
        _ if is_dto(ty, contract) => code.push_str(&format!("Write{ty}(w, {expr});\n")),
        _ if ty.starts_with("IReadOnlyList<") => {
            let inner = &ty["IReadOnlyList<".len()..ty.len() - 1];
            let item = format!("__slforgeItem{depth}");
            code.push_str(&format!(
                "if ({expr}.Count > 1048576) throw new ArgumentOutOfRangeException();\nw.UInt32(checked((uint){expr}.Count));\nforeach (var {item} in {expr}) {{\n"
            ));
            write_abi(code, &item, inner, contract, depth + 1);
            code.push_str("}\n");
        }
        _ => panic!("unsupported type {ty}"),
    }
}

fn minimum_wire_size(ty: &str, contract: &Contract) -> usize {
    fn size(
        ty: &str,
        contract: &Contract,
        cache: &mut std::collections::BTreeMap<String, usize>,
    ) -> usize {
        if let Some(size) = cache.get(ty) {
            return *size;
        }
        let computed = match ty {
            "bool" => 1,
            "long" | "double" => 8,
            "uint" => 4,
            _ => contract
                .dtos
                .iter()
                .find(|dto| dto.name == ty)
                .map_or(4, |dto| {
                    dto.fields.iter().fold(0usize, |total, field| {
                        total
                            .saturating_add(size(&field.cs_type, contract, cache))
                            .min(1048577)
                    })
                }),
        };
        cache.insert(ty.to_owned(), computed);
        computed
    }
    size(ty, contract, &mut std::collections::BTreeMap::new())
}

fn read_abi(ty: &str, contract: &Contract, reader: &str, depth: usize) -> String {
    match ty {
        "bool" => format!("{reader}.Bool()"),
        "int" => format!("{reader}.Int32()"),
        "uint" => format!("{reader}.UInt32()"),
        "long" => format!("{reader}.Int64()"),
        "float" => format!("{reader}.Single()"),
        "double" => format!("{reader}.Double()"),
        "string" => format!("{reader}.String()"),
        _ if is_enum(ty, contract) => format!("({ty}){reader}.Int32()"),
        _ if is_dto(ty, contract) => format!("Read{ty}(ref {reader})"),
        _ if ty.starts_with("IReadOnlyList<") => {
            let inner = &ty["IReadOnlyList<".len()..ty.len() - 1];
            let nested = format!("r{}", depth + 1);
            let read = read_abi(inner, contract, &nested, depth + 1);
            let minimum = minimum_wire_size(inner, contract).max(1);
            format!(
                "ReadList<{inner}>(ref {reader}, {minimum}, static (ref AbiReader {nested}) => {read})"
            )
        }
        _ => panic!("unsupported type {ty}"),
    }
}

fn validate_type(
    ty: &str,
    contract: &Contract,
    stack: &mut Vec<String>,
    depths: &mut std::collections::BTreeMap<String, usize>,
) -> Result<usize, String> {
    if stack.len() >= 16 {
        return Err("contract type nesting exceeds 16".into());
    }
    if let Some(depth) = depths.get(ty).copied() {
        if stack.len() + depth > 16 {
            return Err("contract type nesting exceeds 16".into());
        }
        return Ok(depth);
    }
    let depth = if let Some(inner) = ty
        .strip_prefix("IReadOnlyList<")
        .and_then(|s| s.strip_suffix('>'))
    {
        stack.push(String::new());
        let depth = 1 + validate_type(inner, contract, stack, depths)?;
        stack.pop();
        depth
    } else if let Some(dto) = contract.dtos.iter().find(|dto| dto.name == ty) {
        if stack.iter().any(|name| name == ty) {
            return Err(format!("cyclic DTO {ty}"));
        }
        if dto.fields.is_empty() {
            return Err(format!("empty DTO {ty} has no wire representation"));
        }
        stack.push(ty.to_owned());
        let mut depth = 0;
        for field in &dto.fields {
            depth = depth.max(validate_type(&field.cs_type, contract, stack, depths)?);
        }
        stack.pop();
        1 + depth
    } else {
        1
    };
    depths.insert(ty.to_owned(), depth);
    Ok(depth)
}

type OutputFiles = [(&'static str, Vec<u8>); 3];

#[cfg(test)]
fn render(contract: &Contract, sdk: &Path) -> Result<OutputFiles, String> {
    render_mode(contract, sdk, false)
}

fn render_mode(contract: &Contract, sdk: &Path, negotiated: bool) -> Result<OutputFiles, String> {
    render_with_sdk(contract, SdkReference::Project(sdk), negotiated)
}

enum SdkReference<'a> {
    Project(&'a Path),
    KitDll,
}

fn render_with_sdk(
    contract: &Contract,
    sdk: SdkReference<'_>,
    negotiated: bool,
) -> Result<OutputFiles, String> {
    if negotiated && !contract.events.is_empty() {
        return Err(
            "NegotiatedServiceV1 supports method-only contracts; strict events are unavailable"
                .into(),
        );
    }

    if contract.version == 0
        || contract.service_id.is_empty()
        || !ident(&contract.class_name)
        || !contract.namespace.split('.').all(ident)
    {
        return Err("invalid contract identity".into());
    }
    let mut depths = std::collections::BTreeMap::new();
    for dto in &contract.dtos {
        validate_type(&dto.name, contract, &mut Vec::new(), &mut depths)?;
    }
    for method in &contract.methods {
        validate_type(&method.result, contract, &mut Vec::new(), &mut depths)?;
        for parameter in &method.parameters {
            validate_type(&parameter.cs_type, contract, &mut Vec::new(), &mut depths)?;
        }
    }
    for event in &contract.events {
        validate_type(&event.payload, contract, &mut Vec::new(), &mut depths)?;
    }
    if contract.class_name == "WireSchemaFingerprint"
        || contract
            .methods
            .iter()
            .any(|method| method.cs_name == "WireSchemaFingerprint")
        || contract
            .events
            .iter()
            .any(|event| event.cs_name == "WireSchemaFingerprint")
    {
        return Err("WireSchemaFingerprint is reserved for generated schema metadata".into());
    }
    let fingerprint = contract.fingerprint().map_err(|error| error.message)?;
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
            write_abi(&mut helpers, &expr, &field.cs_type, contract, 0);
        }
        helpers.push_str("}\n");
        helpers.push_str(&format!(
            "static {n} Read{n}(ref AbiReader r) {{\n",
            n = dto.name
        ));
        let mut args = Vec::new();
        for field in &dto.fields {
            let read = read_abi(&field.cs_type, contract, "r", 0);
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
        || contract
            .events
            .iter()
            .any(|e| e.payload.starts_with("IReadOnlyList<"))
        || contract.dtos.iter().any(|d| {
            d.fields
                .iter()
                .any(|f| f.cs_type.starts_with("IReadOnlyList<"))
        });
    if has_list {
        helpers.push_str("static IReadOnlyList<T> ReadList<T>(ref AbiReader r, int minimum, ReadItem<T> read) { var size = r.UInt32(); if (size > (uint)(r.Remaining / minimum) || size > 1048576) throw new InvalidDataException(\"Invalid ABI list length\"); var count = (int)size; var items = new T[count]; for (var i = 0; i < count; i++) items[i] = read(ref r); return items; }\ndelegate T ReadItem<T>(ref AbiReader r);\n");
    }

    if negotiated {
        code.push_str("[NegotiatedSlForgeService]\n");
    }
    code.push_str(&format!(
        "[SlForgeService]\npublic sealed class {} : IDisposable {{\n",
        contract.class_name
    ));
    code.push_str(&format!(
        "public const string WireSchemaFingerprint = \"sha256:{fingerprint}\";\n"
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
    if negotiated {
        code.push_str("readonly NegotiatedService __slforgeService;\n");
    }
    code.push_str(&format!("public {}() {{\n", contract.class_name));
    if negotiated {
        code.push_str(&format!(
            "__slforgeService = NegotiatedService.Bind({}, {}, WireSchemaFingerprint);\n",
            quoted(&contract.service_id),
            contract.version
        ));
    }
    for event in &contract.events {
        let read = read_abi(&event.payload, contract, "r", 0);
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
            if !ident(&parameter.name)
                || matches!(parameter.name.as_str(), "w" | "r" | "bytes" | "result")
                || parameter.name.starts_with("__slforge")
                || !checked_type(&parameter.cs_type, contract)
            {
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
                0,
            );
        }
        let read = read_abi(&method.result, contract, "r", 0);
        let name = quoted(&method.name);
        let invoke = if negotiated {
            format!("__slforgeService.Invoke({name}, w.ToArray())")
        } else {
            format!(
                "SlForgeNative.Invoke({}, {}, {name}, w.ToArray())",
                quoted(&contract.service_id),
                contract.version
            )
        };
        code.push_str(&format!("var bytes = {invoke};\nvar r = new AbiReader(bytes);\nvar result = {read};\nr.Finish();\nreturn Task.FromResult(result);\n}}\n"));
    }

    code.push_str("public void Dispose() {\n");
    if negotiated {
        code.push_str("__slforgeService.Dispose();\n");
    }
    for event in &contract.events {
        code.push_str(&format!("sub_{}.Dispose();\n", event.cs_name));
    }
    code.push_str("}\n");
    code.push_str(&helpers);
    code.push_str("}\n");

    let (reference, prerequisite) = match sdk {
        SdkReference::Project(sdk) => {
            let sdk_path = sdk.canonicalize().map_err(|e| e.to_string())?;
            let sdk_path = sdk_path.to_string_lossy();
            let sdk = sdk_path
                .strip_prefix(r"\\?\")
                .unwrap_or(&sdk_path)
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            (format!("<ProjectReference Include=\"{sdk}\" />"), "")
        }
        // Literal, single-purpose MSBuild values. Neither the absolute kit path
        // nor any user-supplied path/XML/MSBuild expression enters this project.
        SdkReference::KitDll => (
            r#"<Reference Include="SLForge.SDK"><HintPath>../sdk/SLForge.SDK.dll</HintPath><Private>false</Private></Reference>"#.to_owned(),
            r#"<Target Name="RequireStandaloneSLForgeSdk" BeforeTargets="ResolveAssemblyReferences"><Error Code="SLFSDK001" Condition="!Exists('../sdk/SLForge.SDK.dll')" Text="SLForge.SDK.dll is missing; expected ../sdk/SLForge.SDK.dll relative to this generated project." /></Target>"#,
        ),
    };
    let project = format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net10.0</TargetFramework><Nullable>enable</Nullable><ImplicitUsings>enable</ImplicitUsings><AssemblyName>{}</AssemblyName></PropertyGroup><ItemGroup>{reference}</ItemGroup>{prerequisite}</Project>",
        contract.namespace
    );
    Ok([
        ("Generated.cs", code.into_bytes()),
        ("Generated.csproj", project.into_bytes()),
        (
            "contract.json",
            serde_json::to_vec_pretty(contract).map_err(|e| e.to_string())?,
        ),
    ])
}

/// Generate the managed wrapper from the same explicit contract a module registers.
pub fn generate(contract: &Contract, out: &Path, sdk: &Path) -> Result<(), String> {
    write_files(render_mode(contract, sdk, false)?, out)
}

/// Opt in to enforce the independently versioned method-only bridge at construction.
pub fn generate_negotiated(contract: &Contract, out: &Path, sdk: &Path) -> Result<(), String> {
    write_files(render_mode(contract, sdk, true)?, out)
}

/// Generate, but do not build, a strict wrapper in a new `wrapper/` directory.
/// The kit already contains the pinned SDK at `sdk/SLForge.SDK.dll`. The output
/// refers to that file relative to the generated project, not to this machine.
pub fn generate_negotiated_sdk_dll(
    contract: &Contract,
    kit: &Path,
    expected_sha256: &str,
) -> Result<(), String> {
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("SDK SHA-256 must be 64 hexadecimal digits".into());
    }
    if kit
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("kit path must not contain parent traversal".into());
    }
    require_plain_entry(kit, true)?;
    let kit = kit.canonicalize().map_err(|error| error.to_string())?;
    let sdk_dir = kit.join("sdk");
    let sdk = sdk_dir.join("SLForge.SDK.dll");
    let missing_sdk = || format!("SDK DLL missing; expected {}", sdk.display());
    if !has_exact_entry(&kit, "sdk")? {
        return Err(missing_sdk());
    }
    require_plain_entry(&sdk_dir, true)?;
    if !has_exact_entry(&sdk_dir, "SLForge.SDK.dll")? {
        return Err(missing_sdk());
    }
    require_plain_entry(&sdk, false)?;
    if sdk.canonicalize().map_err(|error| error.to_string())? != sdk {
        return Err("SDK DLL must resolve to the exact file inside the kit".into());
    }
    if has_exact_entry(&kit, "wrapper")? {
        return Err("wrapper output already exists; use a fresh kit".into());
    }

    let mut sdk_file = fs::File::open(&sdk).map_err(|error| error.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = sdk_file
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected_sha256) {
        return Err("SDK DLL SHA-256 mismatch; use the SDK from the pinned receipt".into());
    }

    // Render/validate the complete contract before any output is opened.
    let files = render_with_sdk(contract, SdkReference::KitDll, true)?;
    let out = kit.join("wrapper");
    fs::create_dir(&out).map_err(|error| format!("{}: {error}", out.display()))?;
    for (name, bytes) in files {
        let path = out.join(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn has_exact_entry(parent: &Path, name: &str) -> Result<bool, String> {
    let mut found = false;
    for entry in fs::read_dir(parent).map_err(|error| format!("{}: {error}", parent.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_name = entry.file_name();
        if let Some(text) = file_name.to_str()
            && text.eq_ignore_ascii_case(name)
        {
            if found || text != name {
                return Err(format!("ambiguous or incorrectly cased kit entry: {name}"));
            }
            found = true;
        }
    }
    Ok(found)
}

fn require_plain_entry(path: &Path, directory: bool) -> Result<(), String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    let wrong_kind = if directory {
        !metadata.is_dir()
    } else {
        !metadata.is_file()
    };
    if reparse || metadata.file_type().is_symlink() || wrong_kind {
        return Err(format!(
            "expected a real {}: {}",
            if directory { "directory" } else { "file" },
            path.display()
        ));
    }
    Ok(())
}

fn write_files(files: OutputFiles, out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for (name, contents) in files {
        std::fs::write(out.join(name), contents).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Verify managed source, project and contract without overwriting existing files.
pub fn check(contract: &Contract, out: &Path, sdk: &Path) -> Result<(), String> {
    check_files(render_mode(contract, sdk, false)?, out)
}

/// Check a strict wrapper without writing any output.
pub fn check_negotiated(contract: &Contract, out: &Path, sdk: &Path) -> Result<(), String> {
    check_files(render_mode(contract, sdk, true)?, out)
}

fn check_files(files: OutputFiles, out: &Path) -> Result<(), String> {
    for (name, expected) in files {
        let path = out.join(name);
        let actual = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if actual != expected {
            return Err(format!(
                "{} is stale; regenerate the wrapper",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Method, Parameter, counter_contract};

    fn test_sdk() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
    }

    #[test]
    fn standalone_sdk_project_changes_only_the_project_reference() {
        let mut contract = counter_contract();
        contract.events.clear();
        let original = render_mode(&contract, test_sdk(), true).unwrap();
        let portable = render_with_sdk(&contract, SdkReference::KitDll, true).unwrap();
        assert_eq!(portable[0], original[0]);
        assert_eq!(portable[2], original[2]);
        let original_project = std::str::from_utf8(&original[1].1).unwrap();
        let portable_project = std::str::from_utf8(&portable[1].1).unwrap();
        assert!(original_project.contains("<ProjectReference Include="));
        assert!(!portable_project.contains("<ProjectReference"));
        assert!(portable_project.contains("<AssemblyName>SLForge.Counter</AssemblyName>"));
        assert!(
            portable_project
                .contains("<HintPath>../sdk/SLForge.SDK.dll</HintPath><Private>false</Private>")
        );
        assert!(portable_project.contains(r#"Code="SLFSDK001""#));
        assert!(!portable_project.contains(env!("CARGO_MANIFEST_DIR")));
    }

    #[test]
    fn standalone_sdk_kit_requires_the_exact_pin_and_a_new_output() {
        struct Kit(std::path::PathBuf);
        impl Drop for Kit {
            fn drop(&mut self) {
                for file in [
                    "wrapper/Generated.cs",
                    "wrapper/Generated.csproj",
                    "wrapper/contract.json",
                    "sdk/SLForge.SDK.dll",
                ] {
                    let _ = fs::remove_file(self.0.join(file));
                }
                for dir in ["wrapper", "Wrapper", "sdk"] {
                    let _ = fs::remove_dir(self.0.join(dir));
                }
                let _ = fs::remove_dir(&self.0);
            }
        }
        let path = std::env::temp_dir().join(format!("slforge-dll-kit-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let kit = Kit(path);
        let out = kit.0.join("wrapper");
        let fixture_bytes = b"standalone generator fixture, not a loaded assembly";
        let pin = format!("{:x}", Sha256::digest(fixture_bytes));
        let mut contract = counter_contract();
        contract.events.clear();
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0, &pin)
                .unwrap_err()
                .contains("SDK DLL missing")
        );
        assert!(!out.exists());
        fs::create_dir(kit.0.join("sdk")).unwrap();
        fs::write(kit.0.join("sdk/SLForge.SDK.dll"), fixture_bytes).unwrap();
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0, "not-a-pin")
                .unwrap_err()
                .contains("64 hexadecimal")
        );
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0, &"0".repeat(64))
                .unwrap_err()
                .contains("SHA-256 mismatch")
        );
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0.join("sdk/.."), &pin)
                .unwrap_err()
                .contains("parent traversal")
        );
        assert!(
            generate_negotiated_sdk_dll(&counter_contract(), &kit.0, &pin)
                .unwrap_err()
                .contains("method-only")
        );
        assert!(!out.exists());

        fs::create_dir(kit.0.join("Wrapper")).unwrap();
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0, &pin)
                .unwrap_err()
                .contains("incorrectly cased")
        );
        fs::remove_dir(kit.0.join("Wrapper")).unwrap();
        generate_negotiated_sdk_dll(&contract, &kit.0, &pin.to_ascii_uppercase()).unwrap();
        let project_path = out.join("Generated.csproj");
        let project = fs::read(&project_path).unwrap();
        assert!(
            generate_negotiated_sdk_dll(&contract, &kit.0, &pin)
                .unwrap_err()
                .contains("already exists")
        );
        assert_eq!(fs::read(project_path).unwrap(), project);
        assert_eq!(
            fs::read(kit.0.join("sdk/SLForge.SDK.dll"))
                .unwrap()
                .as_slice(),
            fixture_bytes
        );
    }

    #[test]
    fn nested_primitive_lists_use_the_local_reader_and_distinct_iterators() {
        let mut contract = counter_contract();
        let nested = "IReadOnlyList<IReadOnlyList<int>>";
        contract.methods.push(Method {
            name: "echo".into(),
            cs_name: "EchoAsync".into(),
            parameters: vec![Parameter {
                name: "input".into(),
                cs_type: nested.into(),
            }],
            result: nested.into(),
        });
        let generated = render(&contract, test_sdk()).unwrap();
        let csharp = std::str::from_utf8(&generated[0].1).unwrap();
        assert!(csharp.contains("static (ref AbiReader r2) => r2.Int32()"));
        assert!(csharp.contains("foreach (var __slforgeItem1 in __slforgeItem0)"));
        assert!(csharp.contains("r.Remaining / minimum"));
        assert!(csharp.contains(&format!(
            "WireSchemaFingerprint = \"sha256:{}\"",
            contract.fingerprint().unwrap()
        )));
        assert_eq!(generated, render(&contract, test_sdk()).unwrap());
    }

    #[test]
    fn unsigned_contract_fields_use_u32_in_both_wrapper_modes() {
        let mut contract: Contract = serde_json::from_str(include_str!(
            "../../../slforge/tests/wrapper-fixtures/wire-shapes.json"
        ))
        .unwrap();
        let method = contract
            .methods
            .iter()
            .find(|method| method.name == "unsigned_round_trip")
            .unwrap();
        assert_eq!(method.parameters[0].cs_type, "uint");
        assert!(crate::abi::checked_type("uint", &contract));
        assert!(crate::abi::checked_type("IReadOnlyList<uint>", &contract));

        // Signed and unsigned have the same width, not the same service schema.
        let mut signed = contract.clone();
        let method = signed
            .methods
            .iter_mut()
            .find(|method| method.name == "unsigned_round_trip")
            .unwrap();
        method.parameters[0].cs_type = "int".into();
        assert_ne!(
            contract.fingerprint().unwrap(),
            signed.fingerprint().unwrap()
        );

        let legacy = render(&contract, test_sdk()).unwrap();
        contract.events.clear(); // NegotiatedServiceV1 intentionally supports methods only.
        let strict = render_mode(&contract, test_sdk(), true).unwrap();
        for rendered in [&legacy, &strict] {
            let code = std::str::from_utf8(&rendered[0].1).unwrap();
            assert!(code.contains("Task<UnsignedCounts> @UnsignedRoundTripAsync(uint @input"));
            assert!(code.contains("w.UInt32(@input);"));
            assert!(code.contains("w.UInt32(value.@Count);"));
            assert!(code.contains("w.UInt32(__slforgeItem0);"));
            assert!(code.contains("new UnsignedCounts(r.UInt32(), ReadList<uint>(ref r, 4,"));
            assert!(code.contains("static (ref AbiReader r1) => r1.UInt32()"));
        }
    }

    #[test]
    fn a_list_used_only_in_an_event_still_gets_the_helper() {
        let mut contract = counter_contract();
        contract.methods.clear();
        contract.events = vec![Event {
            name: "batch".into(),
            cs_name: "Batch".into(),
            payload: "IReadOnlyList<bool>".into(),
        }];
        let generated = render(&contract, test_sdk()).unwrap();
        let csharp = std::str::from_utf8(&generated[0].1).unwrap();
        assert!(
            csharp.contains("ReadList<bool>(ref r, 1, static (ref AbiReader r1) => r1.Bool())")
        );
        assert!(csharp.contains("delegate T ReadItem<T>"));
    }

    #[test]
    fn cyclic_contract_is_rejected_before_render() {
        let mut contract = counter_contract();
        contract.dtos[0].fields[0].cs_type = "IReadOnlyList<CounterSnapshot>".into();
        assert!(
            render(&contract, test_sdk())
                .unwrap_err()
                .contains("cyclic DTO")
        );
    }
    #[test]
    fn strict_export_refuses_event_contracts_and_never_uses_legacy_dispatch() {
        let mut contract = counter_contract();
        assert!(
            render_mode(&contract, test_sdk(), true)
                .unwrap_err()
                .contains("method-only")
        );
        contract.events.clear();
        let generated = render_mode(&contract, test_sdk(), true).unwrap();
        let csharp = std::str::from_utf8(&generated[0].1).unwrap();
        assert!(csharp.contains("NegotiatedService.Bind("));
        assert!(csharp.contains("__slforgeService.Invoke("));
        assert!(!csharp.contains("SlForgeNative.Invoke("));
        let legacy = render(&contract, test_sdk()).unwrap();
        let csharp = std::str::from_utf8(&legacy[0].1).unwrap();
        assert!(csharp.contains("SlForgeNative.Invoke("));
        assert!(!csharp.contains("NegotiatedService.Bind("));
    }
}
