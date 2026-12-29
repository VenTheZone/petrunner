use crate::parts::{FLIP, Outfit, P, Part};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Error(pub String);
impl std::fmt::Display for Error { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.0) } }
impl std::error::Error for Error {}

#[derive(Deserialize, Clone)]
pub struct Info {
    #[serde(rename = "box")] pub area: [f64; 4], pub room: [f64; 4], pub mesh: [f64; 6], pub cells: String,
    #[serde(default)] pub shape: u8,
    #[serde(skip)] pub file: String,
}
pub type Cell = ([u16; 6], u8);
impl Info {
    pub fn grid(&self, p: &Part) -> (Vec<P>, Vec<Cell>) {
        let [x0, y0, sx, sy, nx, ny] = self.mesh;
        let nx = nx as usize;
        let (mut ids, mut points, mut index) = (vec![u16::MAX; (nx + 1) * (ny as usize + 1)], vec![], vec![]);
        for (n, bits) in self.cells.bytes().map(|b| b - b'0').enumerate().filter(|c| c.1 > 0) {
            let (i, j) = (n % nx, n / nx);
            let [a, b, c, d] = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(i, j)| {
                let id = &mut ids[j * (nx + 1) + i];
                if *id == u16::MAX {
                    *id = points.len() as u16;
                    let x = x0 + i as f64 * sx + p.dx;
                    points.push([if p.flip { FLIP - x } else { x }, y0 + j as f64 * sy]);
                }
                *id
            });
            index.push(([a, b, c, b, d, c], bits));
        }
        (points, index)
    }
}

#[derive(Deserialize)]
struct Folder { parts: HashMap<String, Info>, chibi: HashMap<String, usize> }

pub struct PartsList { pub outfit: Outfit, pub parts: HashMap<String, Info>, pub scenes: HashMap<String, usize> }
impl PartsList {
    pub fn read(files: &(impl Fn(&str) -> Option<Vec<u8>> + ?Sized), outfit: Outfit) -> Result<PartsList, Error> {
        let list = |folder: &str| -> Result<Folder, Error> {
            let Some(bytes) = files(&format!("{folder}.json")) else { return Err(Error(format!("her pictures are not there: {folder}.json"))) };
            let mut all: Folder = serde_json::from_slice(&bytes).map_err(|e| Error(format!("{folder}.json: {e}")))?;
            all.chibi = all.chibi.into_iter().map(|(n, count)| (format!("{folder}/chibi/{n}"), count)).collect();
            for (n, p) in &mut all.parts {
                p.file = format!("{folder}/{n}");
                let [_, _, _, _, nx, ny] = p.mesh;
                if (nx * ny) as usize != p.cells.len() || (nx + 1.) * (ny + 1.) > 65535. || !p.cells.bytes().all(|b| (b'0'..=b'7').contains(&b)) { return Err(Error(format!("{folder}.json: the mesh of {n} is broken"))); }
            }
            Ok(all)
        };
        let (mut all, own) = (list("parts")?, list(outfit.folder)?);
        all.parts.extend(own.parts);
        all.chibi.extend(own.chibi);
        Ok(PartsList { outfit, parts: all.parts, scenes: all.chibi })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::WHALE;
    #[test]
    fn every_picture_of_an_outfit_is_there() {
        let at = |n: &str| format!("{}/../art/{n}", env!("CARGO_MANIFEST_DIR"));
        for outfit in [WHALE] {
            let list = PartsList::read(&|n: &str| std::fs::read(at(n)).ok(), outfit).unwrap();
            assert!(list.outfit == outfit && list.parts.len() > 100 && list.scenes.len() > 30);
            let parts = list.parts.values().flat_map(|p| [Some(format!("{}.webp", p.file)), (p.shape > 0).then(|| format!("{}.shape.webp", p.file))]).flatten();
            let tiny = list.scenes.iter().flat_map(|(n, count)| (1..=*count).map(move |i| format!("{n}-{i}.webp")));
            assert_eq!(parts.chain(tiny).filter(|n| !std::path::Path::new(&at(n)).exists()).collect::<Vec<_>>(), Vec::<String>::new());
        }
    }
}
