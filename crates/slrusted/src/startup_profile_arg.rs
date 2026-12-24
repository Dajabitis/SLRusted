use std::path::PathBuf;

/// An explicit profile is compulsory in either spelling. Parse before the
/// wrapper's single-dash arguments are filtered so a missing path is not hidden.
pub(crate) fn take_startup_profile(
    flag: &str,
    remaining: &mut impl Iterator<Item = String>,
) -> Result<Option<PathBuf>, &'static str> {
    const MISSING: &str = "--config requires a nonempty file path";
    if flag == "--config" {
        return remaining
            .next()
            .filter(|value| !value.trim().is_empty() && !value.starts_with('-'))
            .map(PathBuf::from)
            .map(Some)
            .ok_or(MISSING);
    }
    let Some(value) = flag.strip_prefix("--config=") else {
        return Ok(None);
    };
    if value.trim().is_empty() {
        return Err(MISSING);
    }
    Ok(Some(PathBuf::from(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_spellings_take_only_their_own_value() {
        let path = "profile with spaces.toml";
        let mut separate = [path.to_string(), "--offline".to_string()].into_iter();
        assert_eq!(
            take_startup_profile("--config", &mut separate),
            Ok(Some(path.into()))
        );
        assert_eq!(separate.next().as_deref(), Some("--offline"));
        let mut equals = ["--offline".to_string()].into_iter();
        assert_eq!(
            take_startup_profile(&format!("--config={path}"), &mut equals),
            Ok(Some(path.into()))
        );
        assert_eq!(equals.next().as_deref(), Some("--offline"));
    }

    #[test]
    fn rejects_missing_or_empty_without_implicit_fallback() {
        for (flag, values) in [
            ("--config", vec![]),
            ("--config", vec![""]),
            ("--config", vec![" "]),
            ("--config", vec!["--offline"]),
            ("--config", vec!["-appdatapath", "elsewhere"]),
            ("--config", vec!["--"]),
            ("--config=", vec!["fallback.toml"]),
            ("--config= ", vec![]),
        ] {
            assert!(
                take_startup_profile(flag, &mut values.into_iter().map(str::to_string)).is_err()
            );
        }
    }

    #[test]
    fn other_arguments_are_not_consumed() {
        let mut args = ["still-here".to_string()].into_iter();
        assert_eq!(take_startup_profile("--config-other", &mut args), Ok(None));
        assert_eq!(args.next().as_deref(), Some("still-here"));
    }
}
