//! The editor's folder: map files and schematic files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::files::animator;
use crate::files::map::join_prefabs;
use crate::files::obj;
use crate::files::schematic::Schematic;
use crate::files::yaml::Yaml;

/// The largest mesh or material file `mp objimport` reads.
const MAX_MESH_BYTES: u64 = 64 << 20;

/// When a file was changed and how long it is; none if it is not there.
pub type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let file = path.metadata().ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// The stamps of a schematic's file and of its `-Animators.json`.
pub type SchematicStamp = (Stamp, Stamp);

fn schematic_stamp(path: &Path) -> SchematicStamp {
    let name = stem(path).unwrap_or_default();
    let companion = path.with_file_name(format!("{name}-Animators.json"));
    (stamp(path), stamp(&companion))
}

/// The maps and schematics folders.
#[derive(Debug, Default)]
pub struct Library {
    pub root: PathBuf,
    /// Parsed schematics by name, with their files' stamps: a grabbed object is placed many times.
    parsed: HashMap<String, (PathBuf, SchematicStamp, Arc<Schematic>)>,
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
                Ok(_)
                    if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(extension)) =>
                {
                    found.push(path)
                }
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

    pub fn map_stamp(&self, name: &str) -> Stamp {
        stamp(&self.map_path(name))
    }

    /// The stamps a schematic was read with, and those its files have now.
    pub fn schematic_stamps(&self, name: &str) -> Option<(SchematicStamp, SchematicStamp)> {
        let (path, read, _) = self.parsed.get(name)?;
        Some((*read, schematic_stamp(path)))
    }

    pub fn read_map(&self, name: &str) -> Result<Yaml, String> {
        let text = std::fs::read_to_string(self.map_path(checked(name)?)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("Failed to load map data: File {name}.yml does not exist!")
            } else {
                format!("Failed to load map data: {name}.yml: {e}")
            }
        })?;
        let mut data = Yaml::parse(&text).map_err(|e| {
            format!("Failed to load map data: File {name}.yml has YAML errors!\n{e}")
        })?;
        join_prefabs(&mut data);
        Ok(data)
    }

    pub fn read_schematic(&mut self, name: &str) -> Result<Arc<Schematic>, String> {
        if let Some((path, read, schematic)) = self.parsed.get(name)
            && path.exists()
            && *read == schematic_stamp(path)
        {
            return Ok(schematic.clone());
        }
        let file = format!("{}.json", checked(name)?);
        let path = files(&self.schematics(), "json")
            .into_iter()
            .find(|path| path.file_name().is_some_and(|f| f == file.as_str()))
            .ok_or_else(|| format!("Failed to load schematic data: File {file} does not exist!"))?;
        let read = schematic_stamp(&path);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to load schematic data: {file}: {e}"))?;
        let mut schematic = Schematic::parse(&text).map_err(|e| {
            format!("Failed to load schematic data: File {file} has JSON errors!\n{e}")
        })?;
        let companion = format!("{name}-Animators.json");
        match std::fs::read_to_string(path.with_file_name(&companion)) {
            Ok(text) => {
                schematic.animators = animator::parse(&text)
                    .map_err(|e| format!("File {companion} has JSON errors!\n{e}"))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{companion}: {e}")),
        }
        let schematic = Arc::new(schematic);
        self.parsed
            .insert(name.to_owned(), (path, read, schematic.clone()));
        Ok(schematic)
    }

    /// The mesh files in the schematics folder, by lower-case name without extension.
    pub fn meshes(&self) -> HashMap<String, PathBuf> {
        let mut found = HashMap::new();
        for path in files(&self.schematics(), "obj") {
            if let Some(name) = stem(&path) {
                found.entry(name.to_lowercase()).or_insert(path);
            }
        }
        found
    }

    /// `mp objimport`: writes the schematic of a mesh file.
    pub fn import_mesh(
        &self,
        path: &Path,
        options: obj::Options,
        overwrite: bool,
    ) -> Result<(String, obj::Imported), String> {
        let folder = self.schematics();
        let read = |path: &Path| {
            let size = path.metadata().map_err(|e| e.to_string())?.len();
            if size > MAX_MESH_BYTES {
                return Err("the file is larger than 64 MB".to_owned());
            }
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        };
        let failed = |e: String| format!("Import failed: {}: {e}", path.display());
        let mesh = read(path).map_err(failed)?;
        // Without its material file a mesh is gray, as in ProjectMER.
        let materials = obj::material_file(&mesh)
            .and_then(|name| read(&path.with_file_name(checked(name).ok()?)).ok())
            .unwrap_or_default();
        // `schematic_names` takes a dash for the mark of a companion file.
        let name = stem(path)
            .ok_or("The file name is not valid text.")?
            .replace('-', "_");
        let target = files(&folder, "json")
            .into_iter()
            .find(|path| stem(path).is_some_and(|s| s == name));
        if target.is_some() && !overwrite {
            return Err(format!(
                "Schematic {name} already exists. Add \"overwrite\" to replace it."
            ));
        }
        let target = target.unwrap_or_else(|| folder.join(&name).join(format!("{name}.json")));
        let imported = obj::import(&mesh, &materials, options).map_err(failed)?;
        let temporary = target.with_extension("json.tmp");
        std::fs::create_dir_all(target.parent().unwrap_or(&folder))
            .and_then(|()| std::fs::write(&temporary, &imported.json))
            .and_then(|()| std::fs::rename(&temporary, &target))
            .map_err(|e| format!("Could not save {}: {e}", target.display()))?;
        Ok((name, imported))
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
