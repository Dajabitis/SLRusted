//! Checks `DotNetRandom` against vectors produced by the real .NET runtime
//! (regenerate with `tools/random-vectors`).

use serde::Deserialize;
use sl_mapgen::DotNetRandom;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    seed: i32,
    next: Vec<i32>,
    next_max: Vec<[i32; 2]>,
    next_range: Vec<[i64; 3]>,
    next_double_bits: Vec<String>,
    bytes: String,
    after: i32,
}

#[test]
fn matches_dotnet_reference_vectors() {
    let fixture: Fixture =
        serde_json::from_str(include_str!("fixtures/dotnet_random.json")).expect("valid fixture");
    assert!(!fixture.cases.is_empty());

    for case in fixture.cases {
        let seed = case.seed;
        let mut rng = DotNetRandom::new(seed);

        for (i, &expected) in case.next.iter().enumerate() {
            assert_eq!(rng.next_int(), expected, "seed {seed}: Next() #{i}");
        }
        for &[max, expected] in &case.next_max {
            assert_eq!(rng.next_max(max), expected, "seed {seed}: Next({max})");
        }
        for &[min, max, expected] in &case.next_range {
            assert_eq!(
                rng.next_range(min as i32, max as i32) as i64,
                expected,
                "seed {seed}: Next({min}, {max})"
            );
        }
        for (i, bits) in case.next_double_bits.iter().enumerate() {
            let expected = bits.parse::<i64>().unwrap() as u64;
            assert_eq!(
                rng.next_double().to_bits(),
                expected,
                "seed {seed}: NextDouble() #{i}"
            );
        }
        let mut bytes = [0u8; 16];
        rng.next_bytes(&mut bytes);
        let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(hex, case.bytes, "seed {seed}: NextBytes");
        assert_eq!(
            rng.next_int(),
            case.after,
            "seed {seed}: Next() after the sequence"
        );
    }
}
