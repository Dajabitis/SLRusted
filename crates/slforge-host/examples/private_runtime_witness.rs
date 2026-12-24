//! Fixture-free native hosting witness. Invoke each profile in a fresh process.
//! The caller supplies verified official nethost/runtime and a trusted witness assembly.
use netcorehost::pdcstr;
use std::path::PathBuf;

type Check = unsafe extern "system" fn(*const u8, usize) -> i32;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [nethost, assembly, root] = args.as_slice() else {
        return Err(
            "usage: private_runtime_witness <nethost> <assembly> <absolute-dotnet-root>".into(),
        );
    };
    let config = assembly.with_extension("runtimeconfig.json");
    let root_text = root
        .to_str()
        .ok_or("witness .NET root must be representable as UTF-8")?;
    let name = pdcstr!("SLForge.PrivateRuntimeWitness.Probe, PrivateRuntimeWitness");
    // SAFETY: this example only invokes Check from the supplied trusted witness component;
    // its C ABI is two immutable byte-span arguments and an integer return code.
    for _ in 0..2 {
        let loader = unsafe {
            slforge_host::hostfxr::load_trusted_component_with_dotnet_root(
                nethost, assembly, &config, root,
            )
        }?;
        let check = loader
            .get_function_with_unmanaged_callers_only::<Check>(name, pdcstr!("Check"))
            .map_err(|error| error.to_string())?;
        let result = unsafe { check(root_text.as_ptr(), root_text.len()) };
        if result != 0 {
            return Err(format!("managed private .NET witness returned {result}"));
        }
    }
    // A selected private runtime cannot be silently replaced with default FDD hosting.
    let different =
        unsafe { slforge_host::hostfxr::load_trusted_component(nethost, assembly, &config) };
    if !matches!(different, Err(ref error) if error.contains("different .NET runtime root/profile"))
    {
        return Err("private runtime did not refuse a default-profile bind".into());
    }
    println!("PASS: explicit private runtime, same-root rebind, default-profile refusal");
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
