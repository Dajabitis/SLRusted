//! All ranks and players as one line of text, to be pasted into the console of another server:
//! `perm1:` and then JSON, packed with gzip and written in base64.

use std::io::{Read, Write};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};

use super::{Book, DEFAULT_RANK, permission_name, rank_name, user_id};

/// The number moves when an older server could no longer read what comes after it.
const START: &str = "perm1:";
/// Far more than any server has, so that a small line cannot fill the memory.
const MAX_UNPACKED: u64 = 16 * 1024 * 1024;

/// Whether the text is meant to be such a line. The name of a backup has no colon.
pub fn is_line(text: &str) -> bool {
    text.starts_with("perm") && text.contains(':')
}

impl Book {
    pub fn to_line(&self) -> Result<String, String> {
        let mut packed = GzEncoder::new(Vec::new(), Compression::best());
        let packed = serde_json::to_vec(self)
            .map_err(std::io::Error::from)
            .and_then(|json| packed.write_all(&json))
            .and_then(|()| packed.finish())
            .map_err(|e| e.to_string())?;
        Ok(format!("{START}{}", URL_SAFE_NO_PAD.encode(packed)))
    }

    pub fn from_line(line: &str) -> Result<Self, String> {
        let Some(code) = line.trim().strip_prefix(START) else {
            return Err("it is from a server of another version".to_owned());
        };
        // Gzip ends with a checksum, so a line that was cut off or changed is noticed.
        let damaged = "it is not complete, copy the whole line again";
        let packed = URL_SAFE_NO_PAD.decode(code).map_err(|_| damaged)?;
        let mut json = Vec::new();
        GzDecoder::new(packed.as_slice())
            .take(MAX_UNPACKED + 1)
            .read_to_end(&mut json)
            .map_err(|_| damaged)?;
        if json.len() as u64 > MAX_UNPACKED {
            return Err("it is too big".to_owned());
        }
        let book: Self = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
        book.check()?;
        Ok(book)
    }

    /// The commands keep to these rules, a line made by hand may not.
    fn check(&self) -> Result<(), String> {
        let default = self.ranks.get(DEFAULT_RANK);
        if default.is_none_or(|rank| rank.weight != 0 || !rank.title.is_empty()) {
            return Err(format!("rank {DEFAULT_RANK} is missing or changed"));
        }
        for (name, rank) in &self.ranks {
            if rank_name(name)? != *name || rank.name != *name {
                return Err(format!("\"{name}\" is not the name of a rank"));
            }
            let shown = [&rank.title, &rank.color];
            if shown
                .iter()
                .any(|text| text.contains(|c: char| c.is_control() || "<>".contains(c)))
            {
                return Err(format!("the badge of rank {name} is wrong"));
            }
        }
        for id in self.users.keys() {
            if user_id(id)? != *id {
                return Err(format!("\"{id}\" is not a user ID"));
            }
        }
        let ranks = self
            .ranks
            .values()
            .map(|rank| (&rank.entries, &rank.parents));
        let users = self.users.values().map(|user| (&user.entries, &user.ranks));
        for (entries, parents) in ranks.chain(users) {
            for permission in entries.keys() {
                if permission_name(permission)? != *permission {
                    return Err(format!("\"{permission}\" is not a permission"));
                }
            }
            if let Some(rank) = parents.iter().find(|rank| !self.ranks.contains_key(*rank)) {
                return Err(format!("there is no rank {rank} in it"));
            }
        }
        Ok(())
    }
}
