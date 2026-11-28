//! `MapGeneration.MapAtlasInterpreter`: turns an atlas texture into room placements.

use crate::DotNetRandom;
use crate::data::{AtlasData, GlyphShapePair};

/// Side of a glyph in pixels (`MapAtlasInterpreter.GlyphSize`).
const GLYPH_SIZE: i32 = 3;
/// Per-channel colour tolerance of `ScanPixel`.
const COLOR_TOLERANCE: i32 = 5;

/// Decoded atlas texture, indexed like `Texture2D.GetPixel(x, y)` (origin at the bottom left).
#[derive(Clone, Debug)]
pub struct Atlas {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pixels: Vec<[u8; 4]>,
}

impl Atlas {
    pub fn from_data(data: &AtlasData) -> Result<Self, String> {
        let mut pixels = Vec::with_capacity(data.width * data.height);
        for (y, row) in data.rows.iter().enumerate() {
            if row.len() != data.width * 8 {
                return Err(format!("atlas {}: row {y} has wrong length", data.name));
            }
            for px in row.as_bytes().chunks(8) {
                let mut rgba = [0u8; 4];
                for (c, hex) in rgba.iter_mut().zip(px.chunks(2)) {
                    let s = std::str::from_utf8(hex).map_err(|e| e.to_string())?;
                    *c = u8::from_str_radix(s, 16)
                        .map_err(|e| format!("atlas {}: {e}", data.name))?;
                }
                pixels.push(rgba);
            }
        }
        if data.rows.len() != data.height {
            return Err(format!(
                "atlas {}: expected {} rows",
                data.name, data.height
            ));
        }
        Ok(Self {
            name: data.name.clone(),
            width: data.width as i32,
            height: data.height as i32,
            pixels,
        })
    }

    /// `GetPixel` with Unity's default repeat wrapping.
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let x = x.rem_euclid(self.width);
        let y = y.rem_euclid(self.height);
        self.pixels[(y * self.width + x) as usize]
    }
}

/// `MapGeneration.AtlasInterpretation`.
#[derive(Clone, Debug, PartialEq)]
pub struct Interpretation {
    pub shape: i32,
    pub specific_rooms: Vec<i32>,
    pub rotation_y: f32,
    pub coords: [i32; 2],
}

/// `MapAtlasInterpreter.Interpret`. Consumes one `Next(n)` per found glyph (its rotation).
pub fn interpret(
    atlas: &Atlas,
    pairs: &[GlyphShapePair],
    rng: &mut DotNetRandom,
) -> Vec<Interpretation> {
    let mut result = Vec::new();
    let mut step = 1;
    let mut row_start = 0;
    let mut aligned = false;

    let mut i = 0;
    while i < atlas.height {
        let mut j = row_start;
        while j < atlas.width {
            if let Some(pair) = scan_pixel(atlas, pairs, j, i) {
                if !aligned {
                    // The first glyph found determines the grid: jump to its centre.
                    j += pair.center_offset[0];
                    i += pair.center_offset[1];
                    step = GLYPH_SIZE;
                    row_start = j % GLYPH_SIZE;
                    aligned = true;
                }
                let rotation = pair.rotations[rng.next_max(pair.rotations.len() as i32) as usize];
                result.push(Interpretation {
                    shape: pair.shape,
                    specific_rooms: pair.specific_rooms.clone(),
                    rotation_y: rotation,
                    coords: [j / GLYPH_SIZE, i / GLYPH_SIZE],
                });
            }
            j += step;
        }
        i += step;
    }
    result
}

fn scan_pixel<'a>(
    atlas: &Atlas,
    pairs: &'a [GlyphShapePair],
    x: i32,
    y: i32,
) -> Option<&'a GlyphShapePair> {
    let [r, g, b, _] = atlas.pixel(x, y);
    pairs.iter().find(|p| {
        (p.color[0] as i32 - r as i32).abs() <= COLOR_TOLERANCE
            && (p.color[1] as i32 - g as i32).abs() <= COLOR_TOLERANCE
            && (p.color[2] as i32 - b as i32).abs() <= COLOR_TOLERANCE
    })
}
