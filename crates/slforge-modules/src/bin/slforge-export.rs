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
            || item.values.iter().any(|value| !ident(&value.name))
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
    code.push_str(&format!("[RemoteService]\npublic sealed class {} : IDisposable {{\nreadonly IRemoteClient client;\n", contract.class_name));
    for event in &contract.events {
        if !ident(&event.cs_name) || !checked_type(&event.payload, contract) {
            return Err("unsupported event".into());
        }
        code.push_str(&format!(
            "public event Action<{}>? @{};\nreadonly IDisposable sub_{};\n",
            event.payload, event.cs_name, event.cs_name
        ));
    }
    code.push_str(&format!(
        "public {}(IRemoteClient client) {{ this.client = client;\n",
        contract.class_name
    ));
    for event in &contract.events {
        code.push_str(&format!(
            "sub_{} = client.Subscribe<{}>({}, {}, {}, value => @{}?.Invoke(value));\n",
            event.cs_name,
            event.payload,
            quoted(&contract.service_id),
            contract.version,
            quoted(&event.name),
            event.cs_name
        ));
    }
    code.push_str("}\n");
    for method in &contract.methods {
        if !ident(&method.cs_name) || !checked_type(&method.result, contract) {
            return Err("unsupported method".into());
        }
        let mut parameters = Vec::new();
        let mut values = Vec::new();
        for parameter in &method.parameters {
            if !ident(&parameter.name) || !checked_type(&parameter.cs_type, contract) {
                return Err("unsupported parameter".into());
            }
            parameters.push(format!("{} @{}", parameter.cs_type, parameter.name));
            values.push(format!("{} = @{}", parameter.name, parameter.name));
        }
        code.push_str(&format!(
            "public Task<{}> @{}({}) => client.CallAsync<{}>({}, {}, {}, new {{ {} }});\n",
            method.result,
            method.cs_name,
            parameters.join(", "),
            method.result,
            quoted(&contract.service_id),
            contract.version,
            quoted(&method.name),
            values.join(", ")
        ));
    }
    code.push_str("public void Dispose() {\n");
    for event in &contract.events {
        code.push_str(&format!("sub_{}.Dispose();\n", event.cs_name));
    }
    code.push_str("}\n}\n");
    let sdk_path = sdk.canonicalize().map_err(|e| e.to_string())?;
    let sdk_path = sdk_path.to_string_lossy();
    // MSBuild does not support Windows extended-length paths in project references.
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

fn run() -> Result<(), String> {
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
