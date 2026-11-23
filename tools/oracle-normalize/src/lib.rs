//! Normalizes oracle dumps so differential comparisons do not fail on obviously
//! nondeterministic values: runtime-assigned net ids, startup timestamps, and float noise.
//!
//! The rule: never report a physics mismatch when the comparison conditions differ. Positions
//! and distances are rounded to a tolerance; net ids are replaced by a stable order index;
//! timestamps are dropped. What remains is the seed-deterministic structure.

use serde_json::Value;

/// Round floats to this many decimal places (millimeter precision for positions).
const FLOAT_PRECISION: f64 = 1000.0;

/// Fields that are runtime-assigned or time-dependent and must not drive a mismatch.
const VOLATILE_KEYS: &[&str] = &[
    "net_id",
    "scene_id",
    "creation_time",
    "timestamp",
    "time",
    "started",
    "serial",
];

/// Normalizes a dump in place: drops volatile keys, rounds floats, and sorts object keys so
/// two dumps compare structurally. Net ids are remapped to a dense order index per array.
pub fn normalize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            // Drop volatile keys.
            for key in VOLATILE_KEYS {
                map.remove(*key);
            }
            // Remap net ids inside arrays of identities to a stable order index.
            for (_, v) in map.iter_mut() {
                normalize(v);
            }
        }
        Value::Array(items) => {
            // If the items carry net_id, replace it with the index (order is preserved by the
            // dumper's OrderBy(netId)); otherwise just normalize each item.
            let has_net_id = items
                .iter()
                .any(|v| v.as_object().is_some_and(|o| o.contains_key("net_id")));
            for (i, item) in items.iter_mut().enumerate() {
                if has_net_id && let Some(o) = item.as_object_mut() {
                    o.remove("net_id");
                    o.insert("order".into(), Value::from(i));
                }
                normalize(item);
            }
        }
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                let rounded = (f * FLOAT_PRECISION).round() / FLOAT_PRECISION;
                *value = serde_json::Number::from_f64(rounded)
                    .map(Value::Number)
                    .unwrap_or(Value::Null);
            }
        }
        _ => {}
    }
}

/// Compares two dumps after normalization. Returns the differing paths (empty = match).
pub fn diff(a: &Value, b: &Value) -> Vec<String> {
    let mut a = a.clone();
    let mut b = b.clone();
    normalize(&mut a);
    normalize(&mut b);
    let mut out = Vec::new();
    walk(&a, &b, String::new(), &mut out);
    out
}

fn walk(a: &Value, b: &Value, path: String, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            for key in ma.keys() {
                let sub = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match mb.get(key) {
                    Some(vb) => walk(&ma[key], vb, sub, out),
                    None => out.push(format!("{sub}: missing in second")),
                }
            }
            for key in mb.keys() {
                if !ma.contains_key(key) {
                    out.push(format!("{path}.{key}: missing in first"));
                }
            }
        }
        (Value::Array(aa), Value::Array(ab)) => {
            if aa.len() != ab.len() {
                out.push(format!("{path}: length {} vs {}", aa.len(), ab.len()));
                return;
            }
            for (i, (xa, xb)) in aa.iter().zip(ab).enumerate() {
                walk(xa, xb, format!("{path}[{i}]"), out);
            }
        }
        _ => {
            if a != b {
                out.push(format!("{path}: {a} vs {b}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn net_ids_become_order_indices() {
        let mut a =
            json!({"identities": [{"net_id": 100, "object": "A"}, {"net_id": 250, "object": "B"}]});
        let mut b =
            json!({"identities": [{"net_id": 7, "object": "A"}, {"net_id": 9, "object": "B"}]});
        normalize(&mut a);
        normalize(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn timestamps_are_dropped() {
        let mut a = json!({"creation_time": 12.5, "object": "A"});
        let mut b = json!({"creation_time": 99.9, "object": "A"});
        normalize(&mut a);
        normalize(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn float_noise_is_rounded() {
        let mut a = json!({"distance": 1.23456789});
        let mut b = json!({"distance": 1.23456788});
        normalize(&mut a);
        normalize(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn real_difference_is_reported() {
        let a = json!({"rooms": [{"name": "LCZ_01"}]});
        let b = json!({"rooms": [{"name": "HCZ_01"}]});
        let d = diff(&a, &b);
        assert!(!d.is_empty());
    }

    #[test]
    fn matching_dumps_have_no_diff() {
        let a = json!({"seed": 12345, "rooms": [{"name": "A", "position": [1.0, 2.0, 3.0]}]});
        let b = json!({"seed": 12345, "rooms": [{"name": "A", "position": [1.0, 2.0, 3.0]}]});
        assert!(diff(&a, &b).is_empty());
    }

    #[test]
    fn different_length_arrays_are_reported() {
        let a = json!({"doors": [1, 2]});
        let b = json!({"doors": [1]});
        assert!(!diff(&a, &b).is_empty());
    }
}
