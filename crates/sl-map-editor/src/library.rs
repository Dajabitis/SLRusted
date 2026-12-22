//! The editor's folder: map files and schematic files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::schematic::Schematic;
use super::yaml::Yaml;

/// The maps and schematics folders.
#[derive(Debug, Default)]
pub struct Library {
    pub root: PathBuf,
    /// Parsed schematics by name, with their file's time: a grabbed object is placed many times.
    parsed: HashMap<String, (PathBuf, Option<SystemTime>, Arc<Schematic>)>,
}

/// A name that is a file's, not a path.
pub fn checked(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?'));
    plain
        .then_some(name)
        .ok_or_else(|| format!("\"{name}\" is not a valid name!"))
}

/// Every file with an extension under a folder, shallowest first.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![folder.to_owned()];
    // Symbolic links are not followed, so this ends.
    while !level.is_empty() {
        let mut next = Vec::new();
        for entry in level
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .flatten()
        {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => next.push(path),
                Ok(_) if path.extension().is_some_and(|e| e == extension) => found.push(path),
                _ => {}
            }
        }
        level = next;
    }
    found
}

fn stem(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_str()?.to_owned())
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            parsed: HashMap::new(),
        }
    }

    pub fn maps(&self) -> PathBuf {
        self.root.join("Maps")
    }

    pub fn schematics(&self) -> PathBuf {
        self.root.join("Schematics")
    }

    pub fn map_path(&self, name: &str) -> PathBuf {
        self.maps().join(format!("{name}.yml"))
    }

    pub fn map_names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.maps())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "yml"))
            .filter_map(|path| stem(&path))
            .collect();
        names.sort();
        names
    }

    pub fn schematic_names(&self) -> Vec<String> {
        // `<name>-Rigidbodies.json` and the like are a schematic's companions.
        let mut names: Vec<_> = files(&self.schematics(), "json")
            .iter()
            .filter_map(|path| stem(path))
            .filter(|name| !name.contains('-'))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn read_map(&self, name: &str) -> Result<Yaml, String> {
        let text = std::fs::read_to_string(self.map_path(checked(name)?)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("Failed to load map data: File {name}.yml does not exist!")
            } else {
                format!("Failed to load map data: {name}.yml: {e}")
            }
        })?;
        Yaml::parse(&text)
            .map_err(|e| format!("Failed to load map data: File {name}.yml has YAML errors!\n{e}"))
    }

    pub fn read_schematic(&mut self, name: &str) -> Result<Arc<Schematic>, String> {
        let modified = |path: &Path| path.metadata().and_then(|m| m.modified()).ok();
        if let Some((path, time, schematic)) = self.parsed.get(name)
            && path.exists()
            && *time == modified(path)
        {
            return Ok(schematic.clone());
        }
        let file = format!("{}.json", checked(name)?);
        let path = files(&self.schematics(), "json")
            .into_iter()
            .find(|path| path.file_name().is_some_and(|f| f == file.as_str()))
            .ok_or_else(|| format!("Failed to load schematic data: File {file} does not exist!"))?;
        let time = modified(&path);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to load schematic data: {file}: {e}"))?;
        let schematic = Schematic::parse(&text).map_err(|e| {
            format!("Failed to load schematic data: File {file} has JSON errors!\n{e}")
        })?;
        let schematic = Arc::new(schematic);
        self.parsed
            .insert(name.to_owned(), (path, time, schematic.clone()));
        Ok(schematic)
    }

    pub fn write_map(&self, name: &str, map: &Yaml) -> Result<(), String> {
        let path = self.map_path(checked(name)?);
        let temporary = path.with_extension("yml.tmp");
        std::fs::create_dir_all(self.maps())
            .and_then(|()| std::fs::write(&temporary, map.emit()))
            .and_then(|()| std::fs::rename(&temporary, &path))
            .map_err(|e| format!("Could not save {name}.yml: {e}"))
    }
}
