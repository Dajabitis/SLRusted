#[path = "../fixture_guard/mod.rs"]
mod fixture_guard;

use std::path::Path;

pub fn available<'a>(paths: impl IntoIterator<Item = &'a Path>) -> bool {
    let mut available = true;
    for path in paths {
        if !path.is_file() {
            fixture_guard::missing(path.display());
            available = false;
        }
    }
    available
}
