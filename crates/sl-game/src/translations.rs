//! `TranslationReader`: the server's translation files (`Translations/<lang>/*.txt`).
//!
//! The dedicated server build always loads `en` (`GetTranslationPath` has no language
//! setting on a server); the client localizes its own UI, so network payloads that carry
//! translation ids (subtitles, death reasons, hints) are never translated here. This loader
//! serves the strings the server itself formats into text: RA/console replies and the
//! `reloadtranslations` command.
//!
//! Format rules, as the C# reader:
//! - one string per line; `\n` in a line becomes a real newline;
//! - `{...}` and `[...]` placeholders are normalized to `{n}` by their first appearance in
//!   the English fallback line (positions are per file and line);
//! - a missing or whitespace-only localized line falls back to the English line;
//! - a missing file or directory is not an error: `get` returns the caller's default.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sl_admin::fileio;

/// `TranslationReader.DefaultLanguage`.
pub const DEFAULT_LANGUAGE: &str = "en";
/// `TranslationReader.NoTranslation`.
pub const NO_TRANSLATION: &str = "NO_TRANSLATION";

/// One language's files: file name (without `.txt`) to its lines.
type Files = HashMap<String, Vec<String>>;

/// Placeholder positions per file and line: (placeholder text, first-appearance index).
type Positions = HashMap<String, Vec<Vec<(String, usize)>>>;

/// `TranslationReader` for the server: the English fallback plus an optional selected
/// language (the server build selects `en`; the parameter exists for tests and tools).
#[derive(Debug, Default, Clone)]
pub struct Translations {
    fallback: Files,
    elements: Files,
    /// The directory the files were loaded from (`None` when nothing was found).
    dir: Option<PathBuf>,
}

/// The `{...}`/`[...]` matches of a line, in order (`TranslationReader._matchFormat`).
fn placeholders(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let (open, close) = match bytes[i] {
            b'{' => (b'{', b'}'),
            b'[' => (b'[', b']'),
            _ => {
                i += 1;
                continue;
            }
        };
        let _ = open;
        // The regex is non-greedy: the first closing bracket of the same kind ends it.
        if let Some(end) = line[i + 1..].find(close as char) {
            let end = i + 1 + end + 1;
            if line.is_char_boundary(i) && line.is_char_boundary(end) {
                out.push(line[i..end].to_owned());
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// `LoadTranslation`: reads every `.txt` of a directory, expanding `\n` and normalizing
/// placeholders against the fallback positions. `positions` is filled from the fallback
/// load and reused for the selected language.
fn load_dir(dir: &Path, positions: &Positions) -> std::io::Result<(Files, Positions)> {
    let mut files = Files::new();
    let mut new_positions = Positions::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        // The C# renames the historical typo file to the correct name.
        let name = if name == "Legancy_Interfaces" {
            "Legacy_Interfaces".to_owned()
        } else {
            name
        };
        let fallback_positions = positions.get(&name);
        let mut lines = Vec::new();
        let mut line_positions = Vec::new();
        for (i, raw) in fileio::read_lines(&path)?.iter().enumerate() {
            let mut line = raw.replace("\\n", fileio::NEWLINE);
            let mut found: Vec<(String, usize)> = Vec::new();
            for (k, place) in placeholders(&line).into_iter().enumerate() {
                if !found.iter().any(|(p, _)| *p == place) {
                    found.push((place.clone(), k));
                }
            }
            // Normalize against the fallback line's positions when they exist.
            let reference = fallback_positions.and_then(|p| p.get(i));
            for (place, _) in &found {
                let index = reference
                    .and_then(|r| r.iter().find(|(p, _)| p == place).map(|(_, k)| *k))
                    .unwrap_or_else(|| {
                        found
                            .iter()
                            .find(|(p, _)| p == place)
                            .map(|(_, k)| *k)
                            .unwrap_or(0)
                    });
                line = line.replace(place.as_str(), &format!("{{{index}}}"));
            }
            lines.push(line);
            line_positions.push(found);
        }
        new_positions.insert(name.clone(), line_positions);
        files.insert(name, lines);
    }
    Ok((files, new_positions))
}

impl Translations {
    /// `TranslationReader.Refresh`: loads `Translations/en` as the fallback and the selected
    /// language (the server always uses `en`). Missing directories leave the loader empty;
    /// `get` then returns the caller's default. Returns the number of files loaded.
    pub fn load(root: &Path, language: &str) -> std::io::Result<Self> {
        let en = root.join(DEFAULT_LANGUAGE);
        let (fallback, positions) = match load_dir(&en, &HashMap::new()) {
            Ok(loaded) => loaded,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Files::new(), HashMap::new()),
            Err(e) => return Err(e),
        };
        let lang_dir = root.join(language);
        let elements = if language == DEFAULT_LANGUAGE || !lang_dir.is_dir() {
            Files::new()
        } else {
            load_dir(&lang_dir, &positions)
                .map(|(files, _)| files)
                .unwrap_or_default()
        };
        Ok(Self {
            fallback,
            elements,
            dir: en.is_dir().then_some(en),
        })
    }

    /// Whether any translation file was found.
    pub fn loaded(&self) -> bool {
        self.dir.is_some()
    }

    /// The directory the fallback was loaded from.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// `TranslationReader.Get(keyName, index, defaultValue)`: the localized line, the
    /// English fallback, or the caller's default. Whitespace-only lines count as missing.
    pub fn get(&self, file: &str, index: usize, default: &str) -> String {
        let file = if file == "Legancy_Interfaces" {
            "Legacy_Interfaces"
        } else {
            file
        };
        for files in [&self.elements, &self.fallback] {
            if let Some(line) = files.get(file).and_then(|lines| lines.get(index))
                && !line.trim().is_empty()
            {
                return line.clone();
            }
        }
        default.to_owned()
    }

    /// `TranslationReader.GetFormatted`: `string.Format` over the line's `{n}` placeholders.
    /// Literal braces are `{{`/`}}` as in .NET; an out-of-range index keeps the placeholder.
    pub fn get_formatted(&self, file: &str, index: usize, default: &str, args: &[&str]) -> String {
        format_line(&self.get(file, index, default), args)
    }

    /// The English fallback lines of a file (`TranslationReader.GetKeys`), for callers that
    /// search by content (e.g. `ServerRoles.TranslateGlobalBadge`).
    pub fn fallback_lines(&self, file: &str) -> Option<&[String]> {
        self.fallback.get(file).map(Vec::as_slice)
    }
}

/// `string.Format` with string arguments: `{n}` picks `args[n]`, `{{` and `}}` are literal
/// braces. A placeholder without a matching argument is kept as it is (the game would
/// throw; keeping the text is safer for a server reply).
pub fn format_line(line: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                if chars.peek() == Some(&'{') {
                    chars.next();
                    out.push('{');
                    continue;
                }
                let mut digits = String::new();
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() {
                        digits.push(d);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&'}') && !digits.is_empty() {
                    chars.next();
                    let index: usize = digits.parse().unwrap_or(usize::MAX);
                    match args.get(index) {
                        Some(arg) => out.push_str(arg),
                        None => {
                            out.push('{');
                            out.push_str(&digits);
                            out.push('}');
                        }
                    }
                } else {
                    out.push('{');
                    out.push_str(&digits);
                }
            }
            '}' => {
                if chars.peek() == Some(&'}') {
                    chars.next();
                }
                out.push('}');
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "slrusted-tr-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_files_give_the_default() {
        let dir = temp_dir("missing");
        let t = Translations::load(&dir, "en").unwrap();
        assert!(!t.loaded());
        assert_eq!(t.get("Facility", 0, "fallback"), "fallback");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn placeholders_normalize_against_the_fallback() {
        let dir = temp_dir("placeholders");
        let en = dir.join("en");
        std::fs::create_dir_all(&en).unwrap();
        std::fs::write(
            en.join("Subtitles.txt"),
            "Unit [designation] entered.\nAwaiting [count] subjects.\n",
        )
        .unwrap();
        let ru = dir.join("ru");
        std::fs::create_dir_all(&ru).unwrap();
        // The localized line uses the same named placeholder; a blank line falls back.
        std::fs::write(
            ru.join("Subtitles.txt"),
            "Отряд [designation] вошёл.\n   \n",
        )
        .unwrap();
        let t = Translations::load(&dir, "ru").unwrap();
        assert!(t.loaded());
        assert_eq!(
            t.get_formatted("Subtitles", 0, "", &["ALPHA-01"]),
            "Отряд ALPHA-01 вошёл."
        );
        // Whitespace-only localization falls back to English.
        assert_eq!(
            t.get_formatted("Subtitles", 1, "", &["3"]),
            "Awaiting 3 subjects."
        );
        // The English fallback is available for content searches.
        assert_eq!(
            t.fallback_lines("Subtitles").unwrap()[0],
            "Unit {0} entered."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cyrillic_bom_and_newlines() {
        let dir = temp_dir("unicode");
        let en = dir.join("en");
        std::fs::create_dir_all(&en).unwrap();
        // UTF-8 BOM, a literal \n, and rich text that must survive.
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend("Первая строка\\nвторая <color=red>часть</color>\n".as_bytes());
        std::fs::write(en.join("Test.txt"), bytes).unwrap();
        let t = Translations::load(&dir, "en").unwrap();
        let line = t.get("Test", 0, "");
        assert!(line.starts_with("Первая строка"));
        assert!(line.contains("<color=red>часть</color>"));
        assert!(line.contains(fileio::NEWLINE));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_line_matches_string_format() {
        assert_eq!(format_line("{0} and {1}", &["a", "b"]), "a and b");
        assert_eq!(format_line("{{literal}}", &[]), "{literal}");
        assert_eq!(format_line("no args", &["x"]), "no args");
        // Out-of-range keeps the placeholder instead of throwing.
        assert_eq!(format_line("{2}", &["x"]), "{2}");
        assert_eq!(format_line("{0}{0}", &["x"]), "xx");
    }

    #[test]
    fn legacy_typo_file_is_renamed() {
        let dir = temp_dir("legacy");
        let en = dir.join("en");
        std::fs::create_dir_all(&en).unwrap();
        std::fs::write(en.join("Legancy_Interfaces.txt"), "(hidden)\n").unwrap();
        let t = Translations::load(&dir, "en").unwrap();
        assert_eq!(t.get("Legacy_Interfaces", 0, ""), "(hidden)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The installed server's own files: the loader must read them without errors.
    #[test]
    fn installed_translations_load() {
        let root = Path::new(
            "C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server/Translations",
        );
        if !root.join("en").is_dir() {
            return;
        }
        let t = Translations::load(root, "en").unwrap();
        assert!(t.loaded());
        // Subtitles.txt line 1 is the plural SCP recontainment line with [count].
        let line = t.get_formatted("Subtitles", 1, "", &["5"]);
        assert!(line.contains('5'));
        // Legacy_Interfaces line 18 is "(hidden)".
        assert_eq!(t.get("Legacy_Interfaces", 18, ""), "(hidden)");
    }
}
