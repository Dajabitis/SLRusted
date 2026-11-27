//! Compare locally captured oracle JSON without exposing the compared values.

use std::path::{Path, PathBuf};

use oracle_normalize::{ComparisonOptions, compare, normalize_with_options};
use serde_json::{Value, json};

fn read_json(path: &Path) -> Result<Value, String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))
}

fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or("expected normalize or diff")?;
    let first = PathBuf::from(args.next().ok_or("missing input file")?);
    let second = if mode == "diff" {
        Some(PathBuf::from(
            args.next().ok_or("missing second input file")?,
        ))
    } else if mode == "normalize" {
        None
    } else {
        return Err("expected normalize or diff".into());
    };
    let mut options = ComparisonOptions::default();
    let mut json_output: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--ignore-path" => {
                let pointer = args.next().ok_or("--ignore-path needs a JSON Pointer")?;
                if !pointer.starts_with('/') {
                    return Err(
                        "--ignore-path must be an absolute JSON Pointer beginning with /".into(),
                    );
                }
                options.ignored_paths.insert(pointer);
            }
            "--float-tolerance" if mode == "diff" => {
                let value: f64 = args
                    .next()
                    .ok_or("--float-tolerance needs a value")?
                    .parse()
                    .map_err(|_| "invalid float tolerance")?;
                if !value.is_finite() || value < 0.0 {
                    return Err("float tolerance must be finite and non-negative".into());
                }
                options.float_tolerance = Some(value);
            }
            "--json" if mode == "diff" => {
                json_output = Some(PathBuf::from(
                    args.next().ok_or("--json needs an output path")?,
                ));
            }
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    let mut a = read_json(&first)?;
    if let Some(second) = second {
        let b = read_json(&second)?;
        for pointer in &options.ignored_paths {
            if a.pointer(pointer).is_none() && b.pointer(pointer).is_none() {
                return Err(format!(
                    "ignored path does not exist in either input: {pointer}"
                ));
            }
        }
        let differences = compare(&a, &b, &options);
        if let Some(output) = json_output {
            // Do not overwrite either capture when the output already names an input.
            if let Ok(canonical) = output.canonicalize()
                && (first.canonicalize().ok().as_ref() == Some(&canonical)
                    || second.canonicalize().ok().as_ref() == Some(&canonical))
            {
                return Err("report path must not overwrite an input capture".into());
            }
            let report = json!({"matches": differences.is_empty(), "options": options, "differences": differences});
            let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            std::fs::write(&output, text)
                .map_err(|e| format!("writing {}: {e}", output.display()))?;
        } else if differences.is_empty() {
            println!("match");
        } else {
            for difference in &differences {
                println!("{}: {}", difference.path, difference.kind);
            }
        }
        Ok(differences.is_empty())
    } else {
        for pointer in &options.ignored_paths {
            if a.pointer(pointer).is_none() {
                return Err(format!("ignored path does not exist in input: {pointer}"));
            }
        }
        normalize_with_options(&mut a, &options);
        println!(
            "{}",
            serde_json::to_string_pretty(&a).map_err(|e| e.to_string())?
        );
        Ok(true)
    }
}

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(error) => {
            eprintln!(
                "{error}\nusage: oracle-normalize normalize FILE [--ignore-path /path] | diff A B [--ignore-path /path] [--float-tolerance N] [--json REPORT]"
            );
            std::process::exit(2);
        }
    }
}
