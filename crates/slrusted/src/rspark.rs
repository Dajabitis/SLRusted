//! Feeds `rspark` from the game loop and writes its reports.

use std::path::{Path, PathBuf};
use std::time::Instant;

use sl_metrics::rspark::{Cost, Heading, Piece, Pieces, Report};

use crate::slforge::Runtime;

/// Splits one pass of the game loop into pieces: each mark ends the one that began at the last mark.
pub(crate) struct Pass {
    pieces: Pieces,
    marked: Instant,
    plugins_ns: u64,
}

impl Pass {
    pub(crate) fn begin(now: Instant, plugins_ns: u64) -> Self {
        Self {
            pieces: Pieces::default(),
            marked: now,
            plugins_ns,
        }
    }

    /// `plugins_ns` is all the time plugins have ever taken. What they took since the last mark is
    /// theirs, and the rest is of `piece`.
    pub(crate) fn mark(&mut self, piece: Piece, now: Instant, plugins_ns: u64) {
        let took = now.saturating_duration_since(self.marked).as_nanos() as u64;
        let plugins = plugins_ns.saturating_sub(self.plugins_ns).min(took);
        self.pieces[Piece::Plugins as usize] += plugins;
        self.pieces[piece as usize] += took - plugins;
        self.marked = now;
        self.plugins_ns = plugins_ns;
    }

    pub(crate) fn pieces(&self) -> Pieces {
        self.pieces
    }
}

pub(crate) fn plugins_ns(slforge: Option<&Runtime>) -> u64 {
    slforge.map_or(0, Runtime::plugins_ns)
}

pub(crate) fn costs(slforge: Option<&Runtime>) -> Vec<Cost> {
    slforge.map(Runtime::take_recent_costs).unwrap_or_default()
}

/// On a thread of its own, so that the players do not feel it.
pub(crate) fn write(report: Report, app_folder: &Path) {
    let folder = app_folder.join("rspark");
    let written = std::thread::Builder::new()
        .name("rspark report".to_owned())
        .spawn(move || match write_to(&report, &folder) {
            Ok(file) => crate::log(format!("rspark: the report is {}", file.display())),
            Err(error) => crate::log(format!(
                "rspark: the report could not be written to {}: {error}",
                folder.display()
            )),
        });
    if let Err(error) = written {
        crate::log(format!("rspark: the report could not be made: {error}"));
    }
}

fn write_to(report: &Report, folder: &Path) -> std::io::Result<PathBuf> {
    let now = chrono::Local::now();
    let heading = Heading {
        date: now.format("%Y-%m-%d %H:%M").to_string(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    std::fs::create_dir_all(folder)?;
    let file = folder.join(format!("{}.html", now.format("%Y-%m-%d_%H-%M-%S")));
    std::fs::write(&file, report.html(&heading))?;
    Ok(std::path::absolute(&file).unwrap_or(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_time_of_plugins_is_taken_out_of_the_part_they_ran_in() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut pass = Pass::begin(start, 7_000_000);
        pass.mark(Piece::Receiving, at(2), 7_000_000);
        pass.mark(Piece::Game, at(10), 10_000_000);
        // A clock that disagrees must not make time out of nothing.
        pass.mark(Piece::Other, at(11), 90_000_000);
        let pieces = pass.pieces();
        assert_eq!(pieces[Piece::Receiving as usize], 2_000_000);
        assert_eq!(pieces[Piece::Game as usize], 5_000_000);
        assert_eq!(pieces[Piece::Plugins as usize], 4_000_000);
        assert_eq!(pieces[Piece::Other as usize], 0);
        assert_eq!(pieces.iter().sum::<u64>(), 11_000_000);
    }
}
