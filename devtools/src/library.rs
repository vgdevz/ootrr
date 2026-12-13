use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;

use crate::actors::Actors;
use crate::body::{Ground, Places, World, add_places};
use crate::boxes;
use crate::diff::{self, Docs, KINDS};
use crate::files::Files;
use crate::maps::{self, Cell, Def, Grid};
use crate::mods::Mod;
use crate::names::{Names, Scope};
use crate::surf::{self, Labels};
use crate::tile;

pub const COMMIT: &str = env!("OOTRR_DEVTOOLS_COMMIT");

pub struct Library {
    pub fs: Files,
    pub defs: Vec<Def>,
    pub mods: Vec<Mod>,
    pub actors: Actors,
}

pub struct Open {
    pub def: Def,
    pub places: Places,
    pub grid: Res<Option<Grid>>,
}

pub fn age(base: &str) -> &'static str {
    if base.contains("_Adult") {
        "adult"
    } else if base.contains("_Child") {
        "child"
    } else {
        ""
    }
}

impl Library {
    pub fn open(mut fs: Files, mods: Vec<Mod>) -> Res<Library> {
        let defs: Vec<Def> = maps::list(&mut fs)?;
        Ok(Library { fs, defs, mods, actors: Actors::default() })
    }

    pub fn def(&self, base: &str) -> Res<Def> {
        self.defs.iter().find(|d| d.base == base).cloned().ok_or_else(|| Error::Msg(format!("{base} is not a map the game has a collision body for")))
    }

    fn doc(&mut self, rel: &str) -> Res<Node> {
        self.fs.view(rel)
    }

    pub fn map(&mut self, base: &str) -> Res<Open> {
        let def: Def = self.def(base)?;
        let mut places: Places = Places::new();
        for kind in ["Dynamic", "Static"] {
            let doc: Node = self.doc(&def.banc_rel(kind))?;
            add_places(&doc, &mut places);
        }
        let param: Node = maps::merged(&mut self.fs, &def.body)?;
        let grid: Res<Option<Grid>> = def.grid(&param);
        Ok(Open { def, places, grid })
    }

    pub fn list(&self, names: &Names) -> Json {
        let mut out: Vec<Json> = Vec::new();
        for d in &self.defs {
            let with: Vec<Json> = self.mods.iter().enumerate().filter(|m| m.1.has(d)).map(|m| Json::Int(m.0 as i64)).collect();
            let j: Json = Json::obj()
                .with("name", d.base.as_str().into())
                .with("area", d.area.as_str().into())
                .with("tiles", Json::Int(d.cells().len() as i64))
                .with("age", age(&d.base).into())
                .with("mods", Json::Arr(with))
                .with("variant", if d.variant { d.body.as_str().into() } else { "".into() });
            out.push(j);
        }
        let lost: Vec<String> = self.mods.iter().filter_map(|m| m.lost(&self.defs)).collect();
        let filters: Vec<Json> = names
            .filters
            .iter()
            .map(|f| Json::obj().with("id", f.id.into()).with("setting", f.setting.into()).with("label", f.label.as_str().into()).with("why", f.why.as_str().into()))
            .collect();
        let unmappable: Vec<Json> = names
            .lost()
            .iter()
            .map(|e| Json::obj().with("n", e.name.as_str().into()).with("file", e.file.into()).with("k", e.kind.as_str().into()).with("f", Json::strs(e.filters.iter().copied())))
            .collect();
        Json::obj()
            .with("maps", Json::Arr(out))
            .with("mods", Json::Arr(self.mods.iter().map(|m| Json::obj().with("name", m.name.as_str().into())).collect()))
            .with("notes", Json::strs(lost.iter().map(String::as_str)))
            .with("source", Json::obj().with("text", COMMIT.into()))
            .with("named", Json::obj().with("filters", Json::Arr(filters)).with("unmappable", Json::Arr(unmappable)))
    }

    pub fn page(&mut self, base: &str, names: &Names) -> Res<Json> {
        let d: Def = self.def(base)?;
        let mut notes: Vec<String> = Vec::new();
        let mut docs: Docs = [None, None];
        for (o, k) in docs.iter_mut().zip(KINDS) {
            match self.doc(&d.banc_rel(k)) {
                Ok(n) => *o = Some(n),
                Err(e) => notes.push(format!("The game's own placement file {} can't be read, so no actor of it is shown: {e}", d.banc_rel(k))),
            }
        }
        let whole: bool = docs.iter().all(Option::is_some);
        let mut mods: Vec<(String, Docs)> = Vec::new();
        for m in self.mods.clone() {
            let got: Res<Docs> = if whole { m.docs(&d, &mut self.fs) } else { Ok([None, None]) };
            mods.push((
                m.name.clone(),
                got.unwrap_or_else(|e| {
                    notes.push(format!("{}: its placement files can't be read, so nothing it changes is shown: {e}", m.name));
                    [None, None]
                }),
            ));
        }
        let scope: Scope = Scope::new(KINDS.map(|k| d.banc_rel(k)), [d.base.clone(), d.body.clone()]);
        let got: Json = diff::actors(&docs, &mods, &d.body, names, &scope);
        notes.extend(got.get("notes").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string));
        if d.variant {
            notes.push(format!("The game switches to this state of {0} by a flag. Its collision and actors are {0}'s: the files hold no others", d.body));
        }
        let param: Node = maps::merged(&mut self.fs, &d.body)?;
        let grid: Option<Grid> = d.grid(&param).unwrap_or_else(|e| {
            notes.push(e.to_string());
            None
        });
        let mut tiles: Vec<Json> = Vec::new();
        for c in d.cells() {
            let at: [f64; 3] = match (&grid, c) {
                (Some(g), Some(c)) => g.origin(c),
                _ => [0.0; 3],
            };
            let cell: Json = c.map(|(x, z)| Json::Arr(vec![Json::Int(x as i64), Json::Int(z as i64)])).unwrap_or(Json::Null);
            tiles.push(Json::obj().with("id", d.id(c).into()).with("tile", cell).with("at", Json::Arr(at.map(Json::Num).to_vec())));
        }
        let mut out: Json = Json::obj()
            .with("name", base.into())
            .with("area", d.area.as_str().into())
            .with("body", d.body.as_str().into())
            .with("mods", Json::strs(self.mods.iter().map(|m| m.name.as_str())))
            .with("tags", Json::strs(diff::TAGS))
            .with("tiles", Json::Arr(tiles))
            .with("notes", Json::strs(notes.iter().map(String::as_str)));
        if let Json::Obj(v) = got {
            for (k, v) in v.into_iter().filter(|e| e.0 != "notes") {
                out.put(&k, v);
            }
        }
        Ok(out)
    }

    pub fn boxes(&mut self) -> Res<Json> {
        boxes::all(&mut self.fs, &self.mods)
    }

    pub fn tiles(&mut self, base: &str, ids: &[&str], names: &Names) -> Res<Vec<u8>> {
        let map: Open = self.map(base)?;
        let guess: bool = matches!(map.grid, Ok(None)) && crate::audit::viewer_guess(self, names, base).ok().flatten().is_some();
        let mut out: Vec<u8> = Vec::new();
        for id in ids {
            let cell: Option<Cell> = map.def.cells().into_iter().find(|c| map.def.id(*c) == *id).ok_or_else(|| Error::Msg(format!("{id} is not a tile of {base}")))?;
            let (ok, b): (u32, Vec<u8>) = match map.tile(cell, &mut self.fs, &mut self.actors, guess) {
                Ok(b) => (1, b),
                Err(e) => (0, e.to_string().into_bytes()),
            };
            for v in [id.len() as u32, ok, b.len() as u32] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(id.as_bytes());
            out.extend_from_slice(&b);
        }
        Ok(out)
    }
}

impl Open {
    pub fn ground(&self, cell: Option<Cell>, fs: &mut Files, actors: &mut Actors, guess: bool) -> Res<Ground> {
        let b: Vec<u8> = fs.read_zs(&self.def.body_rel(cell))?;
        let origin: Option<[f64; 3]> = match (&self.grid, cell) {
            (Ok(Some(g)), Some(c)) => Some(g.origin(c)),
            (Err(e), Some(_)) => return Err(Error::Msg(e.to_string())),
            (Ok(None), None) if guess => Some([0.0; 3]),
            _ => None,
        };
        World { places: &self.places, origin, fs, actors }.read(&b)
    }

    pub fn tile(&self, cell: Option<Cell>, fs: &mut Files, actors: &mut Actors, guess: bool) -> Res<Vec<u8>> {
        let g: Ground = self.ground(cell, fs, actors, guess)?;
        let l: Labels = surf::label(&g, surf::cached(actors, fs), &self.places)?;
        Ok(tile::pack(&g, &l))
    }
}
