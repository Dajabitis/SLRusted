use super::super::{LocalPluginChange, greenfield_local_change};

#[test]
fn greenfield_local_plugin_change_uses_only_the_exact_module_id_grammar() {
    for command in ["status", "slforge status", "slforge disable plugin"] {
        assert!(greenfield_local_change(command).is_none());
    }
    for (verb, op) in [
        ("LoAd", LocalPluginChange::Load),
        ("UnLoAd", LocalPluginChange::Unload),
        ("ReLoAd", LocalPluginChange::Reload),
    ] {
        for args in ["", "a b", "..", "foo/bar", "a\\b", "a\u{001b}b"] {
            let input = format!("slforge {verb} {args}");
            assert!(
                greenfield_local_change(&input).unwrap().is_err(),
                "{input:?}"
            );
        }
        for id in ["MiXeD.1".to_string(), "é".repeat(64)] {
            let input = format!(" SlFoRgE {verb} {id} ");
            assert_eq!(
                greenfield_local_change(&input).unwrap().unwrap(),
                (op, id.as_str())
            );
        }
        let input = format!("slforge {verb} {}", "é".repeat(65));
        assert!(greenfield_local_change(&input).unwrap().is_err());
    }
}
