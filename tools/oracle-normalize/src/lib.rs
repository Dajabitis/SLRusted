//! Conservative structural comparison of local oracle captures.
//!
//! By default every field and every integer is compared exactly. A caller may explicitly
//! exclude individual JSON Pointer paths and set a floating-point tolerance for its own
//! reference captures; the choices must be reported with the result.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize)]
pub struct ComparisonOptions {
    /// Exact RFC 6901 JSON Pointers to exclude. Array order and length remain significant.
    pub ignored_paths: BTreeSet<String>,
    /// Absolute tolerance, applied only when both numbers are represented as floats.
    pub float_tolerance: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Difference {
    pub path: String,
    pub kind: &'static str,
}

fn child_path(parent: &str, key: &str) -> String {
    let escaped = key.replace('~', "~0").replace('/', "~1");
    format!("{parent}/{escaped}")
}

/// The default normalization is intentionally lossless.
pub fn normalize(value: &mut Value) {
    normalize_with_options(value, &ComparisonOptions::default());
}

/// Remove only explicitly excluded paths. Array elements are replaced with null to preserve
/// indices and lengths; no numbers are rounded or converted.
pub fn normalize_with_options(value: &mut Value, options: &ComparisonOptions) {
    fn visit(value: &mut Value, path: &str, options: &ComparisonOptions) {
        match value {
            Value::Object(map) => {
                let keys: Vec<String> = map.keys().cloned().collect();
                for key in keys {
                    let child = child_path(path, &key);
                    if options.ignored_paths.contains(&child) {
                        map.remove(&key);
                    } else if let Some(value) = map.get_mut(&key) {
                        visit(value, &child, options);
                    }
                }
            }
            Value::Array(items) => {
                for (index, value) in items.iter_mut().enumerate() {
                    let child = child_path(path, &index.to_string());
                    if options.ignored_paths.contains(&child) {
                        *value = Value::Null;
                    } else {
                        visit(value, &child, options);
                    }
                }
            }
            _ => {}
        }
    }
    visit(value, "", options);
}

/// Compare captures without putting their values into the result.
pub fn compare(a: &Value, b: &Value, options: &ComparisonOptions) -> Vec<Difference> {
    let mut out = Vec::new();
    walk(a, b, "", options, &mut out);
    out
}

/// Backward-compatible convenience API using strict defaults and value-free descriptions.
pub fn diff(a: &Value, b: &Value) -> Vec<String> {
    compare(a, b, &ComparisonOptions::default())
        .into_iter()
        .map(|d| format!("{}: {}", d.path, d.kind))
        .collect()
}

fn walk(a: &Value, b: &Value, path: &str, options: &ComparisonOptions, out: &mut Vec<Difference>) {
    if options.ignored_paths.contains(path) {
        return;
    }
    let mut push = |kind| {
        out.push(Difference {
            path: if path.is_empty() { "/" } else { path }.to_owned(),
            kind,
        });
    };
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            for (key, va) in ma {
                let child = child_path(path, key);
                if options.ignored_paths.contains(&child) {
                    continue;
                }
                if let Some(vb) = mb.get(key) {
                    walk(va, vb, &child, options, out);
                } else {
                    out.push(Difference {
                        path: child,
                        kind: "missing_from_second",
                    });
                }
            }
            for key in mb.keys() {
                let child = child_path(path, key);
                if !ma.contains_key(key) && !options.ignored_paths.contains(&child) {
                    out.push(Difference {
                        path: child,
                        kind: "missing_from_first",
                    });
                }
            }
        }
        (Value::Array(aa), Value::Array(ab)) => {
            if aa.len() != ab.len() {
                push("array_length");
            }
            for (index, (xa, xb)) in aa.iter().zip(ab).enumerate() {
                walk(xa, xb, &child_path(path, &index.to_string()), options, out);
            }
        }
        (Value::Number(na), Value::Number(nb)) if na.is_f64() && nb.is_f64() => {
            let tolerance = options
                .float_tolerance
                .filter(|t| t.is_finite() && *t >= 0.0)
                .unwrap_or(0.0);
            if na != nb
                && (na.as_f64().unwrap_or(f64::NAN) - nb.as_f64().unwrap_or(f64::NAN)).abs()
                    > tolerance
            {
                push("different");
            }
        }
        _ if a != b => push("different"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_keeps_runtime_and_gameplay_fields() {
        let a = json!({"scene_id": 1, "serial": 5, "time": 10, "net_id": 100});
        let b = json!({"scene_id": 2, "serial": 6, "time": 11, "net_id": 7});
        assert_eq!(diff(&a, &b).len(), 4);
    }

    #[test]
    fn ignores_only_explicit_json_pointer() {
        let a = json!({"metadata": {"timestamp": 12}, "event": {"timestamp": 20}});
        let b = json!({"metadata": {"timestamp": 99}, "event": {"timestamp": 21}});
        let options = ComparisonOptions {
            ignored_paths: ["/metadata/timestamp".to_owned()].into_iter().collect(),
            ..Default::default()
        };
        let differences = compare(&a, &b, &options);
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0].path, "/event/timestamp");
    }

    #[test]
    fn float_tolerance_is_explicit() {
        let a = json!({"distance": 1.23456789});
        let b = json!({"distance": 1.23456788});
        assert!(!diff(&a, &b).is_empty());
        let options = ComparisonOptions {
            float_tolerance: Some(0.000001),
            ..Default::default()
        };
        assert!(compare(&a, &b, &options).is_empty());
    }

    #[test]
    fn adjacent_large_integers_do_not_collapse_through_f64() {
        let a = json!({"id": 9_007_199_254_740_992u64});
        let b = json!({"id": 9_007_199_254_740_993u64});
        let options = ComparisonOptions {
            float_tolerance: Some(1.0),
            ..Default::default()
        };
        assert_eq!(compare(&a, &b, &options).len(), 1);
    }

    #[test]
    fn default_diff_does_not_emit_compared_values() {
        let a = json!({"token": "synthetic-secret-a"});
        let b = json!({"token": "synthetic-secret-b"});
        assert!(!diff(&a, &b).join("\n").contains("synthetic-secret"));
    }

    #[test]
    fn real_differences_and_array_lengths_are_reported() {
        let a = json!({"rooms": [{"name": "A"}, {"name": "B"}]});
        let b = json!({"rooms": [{"name": "C"}]});
        let differences = compare(&a, &b, &ComparisonOptions::default());
        assert!(differences.iter().any(|d| d.kind == "array_length"));
        assert!(differences.iter().any(|d| d.path == "/rooms/0/name"));
        assert!(diff(&a, &a).is_empty());
    }

    #[test]
    fn pointer_escaping_and_array_normalization_are_unambiguous() {
        let options = ComparisonOptions {
            ignored_paths: ["/a~1b/0".to_owned()].into_iter().collect(),
            ..Default::default()
        };
        let mut value = json!({"a/b": [42, 43]});
        normalize_with_options(&mut value, &options);
        assert_eq!(value, json!({"a/b": [null, 43]}));
    }
}
