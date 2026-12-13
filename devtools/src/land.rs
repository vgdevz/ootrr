use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::difficulty::ground::{self, Ground as Nav, Mesh};
use ootrr_core::error::{Error, Res};

use crate::air::{self, Walls};
use crate::body::Ground;
use crate::library::{Library, Open};
use crate::maps::{Cell, Grid, TILE};
use crate::mat::V3;
use crate::pit::{self, Pits};
use crate::shape::FAR;
use crate::target::Target;
use crate::solid::Solid;

const RAISED: [f64; 3] = [0.0, 0.35, 1.0];

pub struct Land {
    pub open: Open,
    pub solid: Solid,
    pub nav: Option<Nav>,
    pub notes: Vec<String>,
    pub guess: bool,
    pub keep: bool,
    pub boxed: BM<String, usize>,
    pub unboxed: BM<String, String>,
    pub freed: BM<(u64, String), usize>,
    checks: Vec<(u64, V3, String)>,
    have: BS<Option<Cell>>,
    pitted: bool,
}

fn meets(g: &Grid, c: Cell, x: f64, z: f64, reach: f64) -> bool {
    let o: V3 = g.origin(c);
    x >= o[0] - reach && x <= o[0] + TILE + reach && z >= o[2] - reach && z <= o[2] + TILE + reach
}

fn area(g: Option<&Grid>, c: Option<Cell>) -> Option<[f64; 4]> {
    let o: V3 = g?.origin(c?);
    Some([o[0], o[2], o[0] + TILE, o[2] + TILE])
}

fn sound(g: Ground) -> Res<Ground> {
    if g.tris.iter().flatten().flatten().any(|v| !v.is_finite() || v.abs() >= FAR) {
        return Err(Error::Format("a vertex of it is no number or too far out to be one"));
    }
    Ok(g)
}

fn nav(lib: &mut Library, map: &str) -> Res<Option<Nav>> {
    let one: String = format!("{}/{map}{}", ground::NAV_DIR, ground::NAV_EXT);
    let mut meshes: Vec<Mesh> = Vec::new();
    if let Some(b) = lib.fs.read_opt(&one)? {
        meshes.push(ground::parse(&lib.fs.unpack(&b)?, [0.0; 3])?);
    } else if lib.fs.has_dir(&format!("{}/{map}", ground::STITCHED_DIR))? {
        for f in lib.fs.list(&format!("{}/{map}", ground::STITCHED_DIR))? {
            if let Some(shift) = ground::tile_shift(&f) {
                let m: Mesh = ground::parse(&lib.fs.read_zs(&f)?, shift)?;
                if !ground::filler(&m) {
                    meshes.push(m);
                }
            }
        }
    }
    Ok(if meshes.is_empty() { None } else { Some(Nav::build(&meshes)) })
}

impl Land {
    pub fn of(lib: &mut Library, map: &str) -> Res<Land> {
        let open: Open = lib.map(map)?;
        let mut notes: Vec<String> = Vec::new();
        let mut got: Res<Option<Nav>> = nav(lib, map);
        if matches!(got, Ok(None)) && open.def.body != map {
            got = nav(lib, &open.def.body.clone());
        }
        let nav: Option<Nav> = got.unwrap_or_else(|e| {
            notes.push(format!("the walk mesh can't be read: {e}"));
            None
        });
        if nav.is_none() {
            notes.push("no walk mesh of this map was read: no place was checked against one".to_string());
        }
        Ok(Land { open, solid: Solid::default(), nav, notes, guess: false, keep: false, boxed: BM::new(), unboxed: BM::new(), freed: BM::new(), checks: Vec::new(), have: BS::new(), pitted: false })
    }

    fn pits(&mut self, lib: &mut Library) {
        self.pitted = true;
        let found: Pits = pit::dark(&self.open.places, &mut lib.fs, &mut lib.actors);
        for p in found.rows {
            self.solid.add_pit(p);
        }
        if !found.unread.is_empty() {
            let all: Vec<String> = found.unread.iter().map(|(a, why)| format!("{a}: {why}")).collect();
            self.notes.push(format!("{} ({})", pit::UNREAD, all.join("; ")));
        }
    }

    fn take(&mut self, lib: &mut Library, c: Option<Cell>) {
        if !self.have.insert(c) {
            return;
        }
        if !self.pitted {
            self.pits(lib);
        }
        let id: String = self.open.def.id(c);
        match self.open.ground(c, &mut lib.fs, &mut lib.actors, self.guess).and_then(sound) {
            Ok(g) => {
                self.add(&id, &g);
                self.walls(lib, c);
            }
            Err(e) => {
                self.solid.lost.push(area(self.open.grid.as_ref().ok().and_then(Option::as_ref), c));
                self.notes.push(format!("the collision of {id} can't be read, so nothing of it was checked: {e}"));
            }
        }
    }

    fn walls(&mut self, lib: &mut Library, c: Option<Cell>) {
        let at: Option<[f64; 4]> = area(self.open.grid.as_ref().ok().and_then(Option::as_ref), c);
        let found: Walls = {
            let held = |h: u64| self.solid.has(h);
            air::lacking(&self.open.places, &held, at, &mut lib.fs, &mut lib.actors)
        };
        for w in &found.rows {
            for (hash, p, name) in &self.checks {
                if RAISED.iter().any(|d| w.holds([p[0], p[1] + d, p[2]])) {
                    self.solid.hold(w.hash, *hash);
                    *self.freed.entry((*hash, format!("{name}: {}", w.actor))).or_default() += 1;
                }
            }
        }
        let open: bool = self.solid.open;
        self.solid.open = open && !self.keep;
        self.solid.add(&found.ground());
        self.solid.open = open;
        for w in &found.rows {
            *self.boxed.entry(w.actor.clone()).or_default() += 1;
        }
        for (a, why) in found.unread {
            self.unboxed.entry(a).or_insert(why);
        }
    }

    pub fn wall_lines(&self) -> Vec<String> {
        self.wall_lines_of(None)
    }

    pub fn wall_lines_of(&self, only: Option<u64>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if !self.boxed.is_empty() {
            let all: Vec<String> = self.boxed.iter().map(|(a, n)| if *n > 1 { format!("{a} x {n}") } else { a.clone() }).collect();
            let n: usize = self.boxed.values().sum();
            if self.solid.open {
                out.push(format!("air walls: {n} the collision file lacks were boxed from their packs and left out, because --open leaves out what moves or is switched ({})", all.join(", ")));
            } else {
                out.push(format!("air walls: {n} the collision file lacks are boxed from their packs, each as one box that may be up or down, and count as invisible, moving collision ({})", all.join(", ")));
            }
        }
        if !self.unboxed.is_empty() {
            let all: Vec<String> = self.unboxed.iter().map(|(a, why)| format!("{a}: {why}")).collect();
            out.push(format!("air walls: the packs of {} placed actors could not give a box, so nothing of them was checked ({})", self.unboxed.len(), all.join("; ")));
        }
        let freed: Vec<(&String, &usize)> = self.freed.iter().filter(|((h, _), _)| only.is_none_or(|o| o == *h)).map(|((_, a), n)| (a, n)).collect();
        if !freed.is_empty() && !self.solid.open {
            let all: Vec<String> = freed.iter().map(|(a, n)| if **n > 1 { format!("{a} x {n}") } else { (*a).clone() }).collect();
            out.push(format!("air walls: judged without the box round its own point ({})", all.join(", ")));
        }
        out
    }

    pub fn check_points<'a>(&mut self, all: impl IntoIterator<Item = &'a Target>) {
        self.checks = all.into_iter().filter(|t| !t.checks.is_empty()).map(|t| (t.hash, t.at, t.checks.join("/"))).collect();
    }

    fn add(&mut self, id: &str, g: &Ground) {
        self.solid.add(g);
        if !g.undecoded.is_empty() {
            self.notes.push(format!("{id}: {} parts of its collision were not read, the first: {}", g.undecoded.len(), g.undecoded[0]));
        }
    }

    pub fn all(&mut self, lib: &mut Library) {
        for c in self.open.def.cells() {
            self.take(lib, c);
        }
    }

    pub fn near(&mut self, lib: &mut Library, x: f64, z: f64) {
        for c in self.open.def.cells() {
            let wanted: bool = match (&self.open.grid, c) {
                (Ok(Some(g)), Some(t)) => meets(g, t, x, z, TILE),
                _ => true,
            };
            if wanted {
                self.take(lib, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actors::Actors;
    use std::path::PathBuf as PB;

    #[test]
    fn a_tile_and_the_ones_beside_it_are_needed() {
        let g: Grid = Grid { lo: [-250.0, 0.0], at: [0.0; 3] };
        assert!(meets(&g, (0, 0), -1.0, 5.0, 0.0));
        assert!(!meets(&g, (1, 0), -1.0, 5.0, 0.0));
        assert!(meets(&g, (1, 0), -1.0, 5.0, TILE));
        assert!(!meets(&g, (2, 0), -1.0, 5.0, TILE));
        assert!(!meets(&g, (0, 2), -1.0, 5.0, TILE));
    }

    #[test]
    fn a_tile_with_a_vertex_that_is_no_number_or_too_far_is_not_read() {
        for (v, ok) in [(5.0f32, true), (-99_999.0, true), (1e5, false), (-1e30, false), (f32::NAN, false), (f32::INFINITY, false)] {
            for k in 0..3 {
                let mut g: Ground = Ground { tris: vec![[[0.0; 3]; 3]], flags: vec![1], ..Ground::default() };
                g.tris[0][1][k] = v;
                assert_eq!(sound(g).is_ok(), ok, "{v}");
            }
        }
    }

    #[test]
    fn a_lost_tile_is_its_own_square_and_a_lost_map_everywhere() {
        let g: Grid = Grid { lo: [-250.0, 0.0], at: [0.0; 3] };
        let [x, z, x1, z1]: [f64; 4] = area(Some(&g), Some((1, 2))).unwrap();
        assert_eq!([x, z], [g.origin((1, 2))[0], g.origin((1, 2))[2]]);
        assert_eq!([x1 - x, z1 - z], [TILE; 2]);
        assert!(area(Some(&g), None).is_none() && area(None, Some((1, 2))).is_none());
    }

    #[test]
    fn a_map_whose_collision_is_not_read_has_no_ground_and_a_gap() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        for m in ["DarkLinkStage", "FireTemple", "FlareDancerStage", "GerudoThiefStage", "LizalfosStage", "MorphaStage", "VolvagiaStage", "WaterTemple"] {
            let mut l: Land = Land::of(&mut lib, m).unwrap();
            l.near(&mut lib, 0.0, 0.0);
            println!("{m}: {} triangles, {:?}", l.solid.len(), l.solid.gap(0.0, 0.0, 0.0));
            assert_eq!(l.solid.len() == 0, l.solid.gap(0.0, 0.0, 0.0) == Some("the collision of this map can't be read"), "{m}");
        }
    }

    #[test]
    fn the_origin_guess_of_a_gridless_map_is_taken_only_where_land_for_finds_it_supported() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        let open: Open = lib.map("FireTemple").unwrap();
        assert!(matches!(open.grid, Ok(None)));
        assert!(open.tile(None, &mut lib.fs, &mut lib.actors, false).is_err());
        assert!(open.ground(None, &mut lib.fs, &mut lib.actors, false).is_err());
        assert!(open.ground(None, &mut lib.fs, &mut lib.actors, true).is_ok());
        let mut plain: Land = Land::of(&mut lib, "FireTemple").unwrap();
        plain.all(&mut lib);
        assert_eq!(plain.solid.len(), 0);
        assert!(plain.solid.gap(0.0, 0.0, 0.0).is_some());
        let mut guessing: Land = Land::of(&mut lib, "FireTemple").unwrap();
        guessing.guess = true;
        guessing.all(&mut lib);
        assert!(guessing.solid.len() > 0);
        let names: crate::names::Names = crate::names::Names::load().ok().unwrap();
        let mut supported: Land = crate::audit::land_for(&mut lib, &names, "FireTemple").unwrap();
        assert!(supported.guess && supported.notes.iter().any(|n| n.starts_with("terrain origin guessed at 0 0 0, supported by ")), "{:?}", supported.notes);
        supported.all(&mut lib);
        assert_eq!(supported.solid.len(), guessing.solid.len());
        let mut refused: Land = crate::audit::land_at(&mut lib, &names, "FireTemple", 0.7, 0.5).unwrap();
        assert!(!refused.guess && refused.notes.iter().any(|n| n.contains("origin guess of 0 0 0 is not supported")), "{:?}", refused.notes);
        refused.all(&mut lib);
        assert_eq!(refused.solid.len(), 0);
        let grid: Land = crate::audit::land_for(&mut lib, &names, "KokiriForest_Child").unwrap();
        assert!(!grid.guess && grid.notes.iter().all(|n| !n.contains("guess")), "{:?}", grid.notes);
    }

    #[test]
    fn a_map_with_a_grid_has_the_same_tile_bytes_with_or_without_the_guess() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        let open: Open = lib.map("KokiriForest_Child").unwrap();
        assert!(matches!(open.grid, Ok(Some(_))));
        let cell: Option<Cell> = open.def.cells()[0];
        let plain: Vec<u8> = open.tile(cell, &mut lib.fs, &mut lib.actors, false).unwrap();
        let guess: Vec<u8> = open.tile(cell, &mut lib.fs, &mut lib.actors, true).unwrap();
        assert!(!plain.is_empty());
        assert_eq!(plain, guess);
    }

    fn answer(lib: &mut Library, names: &crate::names::Names, map: &str, id: &str) -> (u32, Vec<u8>) {
        let a: Vec<u8> = lib.tiles(map, &[id], names).unwrap();
        let n: usize = u32::from_le_bytes(a[0..4].try_into().unwrap()) as usize;
        let ok: u32 = u32::from_le_bytes(a[4..8].try_into().unwrap());
        (ok, a[12 + n..].to_vec())
    }

    #[test]
    fn the_tiles_answer_takes_the_origin_guess_only_where_land_for_finds_it_supported() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        let names: crate::names::Names = crate::names::Names::load().ok().unwrap();
        let (ok, body): (u32, Vec<u8>) = answer(&mut lib, &names, "FireTemple", "FireTemple");
        assert_eq!(ok, 1, "{}", String::from_utf8_lossy(&body));
        let open: Open = lib.map("FireTemple").unwrap();
        let want: Vec<u8> = open.tile(None, &mut lib.fs, &mut lib.actors, true).unwrap();
        assert!(!body.is_empty());
        assert_eq!(body, want);
        assert!(crate::audit::viewer_guess(&mut lib, &names, "FireTemple").unwrap().unwrap().starts_with("terrain origin guessed at 0 0 0, supported by "));
        let mut refused: usize = 0;
        for m in ["DarkLinkStage", "FlareDancerStage", "GerudoThiefStage", "LizalfosStage", "MorphaStage", "VolvagiaStage", "WaterTemple"] {
            let Ok(o) = lib.map(m) else {
                continue;
            };
            let Some(c) = o.def.cells().first().copied() else {
                continue;
            };
            let id: String = o.def.id(c);
            let (ok, body): (u32, Vec<u8>) = answer(&mut lib, &names, m, &id);
            let guessed: bool = crate::audit::viewer_guess(&mut lib, &names, m).unwrap().is_some();
            println!("{m}: ok {ok}, guessed {guessed}, {} bytes", body.len());
            if !guessed && matches!(o.grid, Ok(None)) && o.tile(None, &mut lib.fs, &mut lib.actors, false).is_err() {
                refused += 1;
                assert_eq!(ok, 0, "{m}");
                assert_eq!(String::from_utf8_lossy(&body), "format: a terrain mesh and no tile grid, so its origin has no source", "{m}");
            }
        }
        println!("refused: {refused}");
        assert!(refused > 0);
    }

    #[test]
    fn the_tiles_answer_of_a_grid_map_is_the_tile_without_the_guess() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        let names: crate::names::Names = crate::names::Names::load().ok().unwrap();
        let open: Open = lib.map("KokiriForest_Child").unwrap();
        let cell: Option<Cell> = open.def.cells()[0];
        let want: Vec<u8> = open.tile(cell, &mut lib.fs, &mut lib.actors, false).unwrap();
        let (ok, body): (u32, Vec<u8>) = answer(&mut lib, &names, "KokiriForest_Child", &open.def.id(cell));
        assert_eq!(ok, 1);
        assert_eq!(body, want);
        assert!(crate::audit::viewer_guess(&mut lib, &names, "KokiriForest_Child").unwrap().is_none());
    }

    #[test]
    fn the_air_wall_lines_follow_open_and_a_kept_box_survives_it() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        let mut count = |open: bool, keep: bool| -> (usize, usize, Vec<String>) {
            let mut l: Land = Land::of(&mut lib, "InsideTheDekuTree").unwrap();
            l.solid.open = open;
            l.keep = keep;
            l.all(&mut lib);
            l.freed.insert((7, "A: PushAirWall_Box".to_string()), 1);
            (l.solid.len(), l.boxed.values().sum(), l.wall_lines())
        };
        let (closed, boxes, lines): (usize, usize, Vec<String>) = count(false, false);
        assert!(boxes > 0);
        assert!(lines.iter().any(|n| n.contains("count as invisible, moving collision")), "{lines:?}");
        assert!(!lines.iter().any(|n| n.contains("left out")), "{lines:?}");
        assert!(lines.iter().any(|n| n.ends_with("judged without the box round its own point (A: PushAirWall_Box)")), "{lines:?}");
        let (open, _, lines): (usize, usize, Vec<String>) = count(true, false);
        assert!(lines.iter().any(|n| n.contains("left out, because --open")), "{lines:?}");
        assert!(!lines.iter().any(|n| n.contains("count as invisible") || n.contains("judged without")), "{lines:?}");
        let (kept, _, _): (usize, usize, Vec<String>) = count(true, true);
        assert_eq!(kept - open, boxes * 12);
        assert!(closed >= kept);
    }

    #[test]
    fn a_walk_mesh_folder_that_can_t_be_listed_is_an_error_and_none_at_all_is_no_mesh() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-land-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(ground::STITCHED_DIR).join("Empty")).unwrap();
        let mut lib: Library = Library { fs: crate::files::tests::folder(&d), defs: Vec::new(), mods: Vec::new(), actors: Actors::default() };
        let why: String = nav(&mut lib, "Empty").err().map(|e| e.to_string()).unwrap_or_default();
        assert!(why.ends_with(&format!("the game has no {}/Empty", ground::STITCHED_DIR)), "{why}");
        assert!(nav(&mut lib, "NoSuchMap").unwrap().is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_game_s_fields_and_rooms_have_walk_meshes() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: Library = Library::open(fs, Vec::new()).unwrap();
        for m in ["HyruleField_Child", "HyruleField_Adult_WithLakeHyliaDrained", "ForestTemple"] {
            assert!(nav(&mut lib, m).unwrap().is_some_and(|n| n.faces.len() > 100), "{m}");
        }
        assert!(nav(&mut lib, "NoSuchMap").unwrap().is_none());
    }
}
