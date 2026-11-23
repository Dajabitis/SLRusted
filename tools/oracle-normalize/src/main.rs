//! The oracle-normalize command line: normalize a dump, or diff two dumps.

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("normalize") => {
            let path = args
                .get(1)
                .map(PathBuf::from)
                .expect("usage: oracle-normalize normalize FILE");
            let mut value: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            oracle_normalize::normalize(&mut value);
            println!("{}", serde_json::to_string_pretty(&value).unwrap());
        }
        Some("diff") => {
            let a = args
                .get(1)
                .map(PathBuf::from)
                .expect("usage: oracle-normalize diff A B");
            let b = args
                .get(2)
                .map(PathBuf::from)
                .expect("usage: oracle-normalize diff A B");
            let va: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&a).unwrap()).unwrap();
            let vb: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&b).unwrap()).unwrap();
            let differences = oracle_normalize::diff(&va, &vb);
            if differences.is_empty() {
                println!("match");
            } else {
                for d in &differences {
                    println!("{d}");
                }
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("usage: oracle-normalize normalize FILE | diff A B");
            std::process::exit(2);
        }
    }
}
