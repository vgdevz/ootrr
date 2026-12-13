use std::collections::{BTreeMap, BTreeSet};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};

use crate::files::Files;

pub const TILE: f64 = 250.0;
pub const EXT: &str = ".Nin_Ounce_NVN2";
const BODIES: &str = "Phive/StaticCompoundBody";
const DEPTH: usize = 8;

pub type Cell = (u32, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Def {
    pub base: String,
    pub area: String,
    pub body: String,
    pub tiles: BTreeSet<Cell>,
    pub variant: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub lo: [f64; 2],
    pub at: [f64; 3],
}

pub fn split(name: &str) -> Option<(String, Option<Cell>)> {
    let s: &str = name.strip_suffix(&format!("{EXT}.bphsc.zs"))?;
    let part = |t: &str| -> Option<u32> { if !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit()) { t.parse().ok() } else { None } };
    if let Some((rest, z)) = s.rsplit_once("_Z")
        && let Some((base, x)) = rest.rsplit_once("_X")
        && let (Some(x), Some(z)) = (part(x), part(z))
    {
        return Some((base.to_string(), Some((x, z))));
    }
    Some((s.to_string(), None))
}

pub fn num(n: &Node) -> Option<f64> {
    match n {
        Node::F32(v) => Some(*v as f64),
        Node::F64(v) => Some(*v),
        Node::I32(v) => Some(*v as f64),
        Node::U32(v) => Some(*v as f64),
        Node::I64(v) => Some(*v as f64),
        Node::U64(v) => Some(*v as f64),
        _ => None,
    }
}

pub fn vec3(n: Option<&Node>) -> Option<[f64; 3]> {
    let [x, y, z] = n?.as_arr()? else {
        return None;
    };
    Some([num(x)?, num(y)?, num(z)?])
}

fn param(fs: &mut Files, base: &str) -> Res<Option<Node>> {
    match fs.read_opt(&format!("Banc/GameBancParam/{base}.game__banc__GameBancParam.bgyml"))? {
        Some(b) => Ok(Some(Byml::view(&b)?)),
        None => Ok(None),
    }
}

pub fn merged(fs: &mut Files, base: &str) -> Res<Node> {
    let mut chain: Vec<Node> = Vec::new();
    let mut at: String = base.to_string();
    loop {
        if chain.len() > DEPTH {
            return Err(Error::Msg(format!("GameBancParam {base}: a parent chain deeper than {DEPTH}")));
        }
        let n: Node = param(fs, &at)?.unwrap_or(Node::Map(Vec::new()));
        let up: Option<String> = n.get("$parent").and_then(Node::as_str).map(|s| s.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("").to_string());
        chain.push(n);
        match up {
            Some(p) if !p.is_empty() => at = p,
            _ => break,
        }
    }
    let mut out: Node = Node::Map(Vec::new());
    while let Some(n) = chain.pop() {
        if let Node::Map(m) = n {
            for (k, v) in m.into_iter().filter(|e| e.0 != "$parent") {
                out.set(&k, v);
            }
        }
    }
    Ok(out)
}

impl Def {
    pub fn size(&self) -> Option<Cell> {
        Some((self.tiles.iter().map(|t| t.0).max()? + 1, self.tiles.iter().map(|t| t.1).max()? + 1))
    }

    pub fn cells(&self) -> Vec<Option<Cell>> {
        if self.tiles.is_empty() { vec![None] } else { self.tiles.iter().copied().map(Some).collect() }
    }

    pub fn id(&self, t: Option<Cell>) -> String {
        match t {
            Some((x, z)) => format!("{}_X{x}_Z{z}", self.base),
            None => self.base.clone(),
        }
    }

    pub fn body_rel(&self, t: Option<Cell>) -> String {
        let cell: String = t.map(|(x, z)| format!("_X{x}_Z{z}")).unwrap_or_default();
        format!("{BODIES}/{}/{}{cell}{EXT}.bphsc.zs", self.area, self.body)
    }

    pub fn banc_rel(&self, kind: &str) -> String {
        format!("Banc/{}/{}_{kind}.bcett.byml.zs", self.area, self.body)
    }

    pub fn grid(&self, p: &Node) -> Res<Option<Grid>> {
        let Some((w, h)) = self.size() else {
            return Ok(None);
        };
        let axis = |k: &str, a: &str| -> Option<f64> { p.get(k)?.get(a).and_then(num) };
        let get = |k: &str| -> Option<[f64; 2]> { Some([axis(k, "X")?, axis(k, "Z")?]) };
        let (Some(lo), Some(hi)) = (get("WorldAabbMin"), get("WorldAabbMax")) else {
            return Err(Error::Msg(format!("{}: the origin of its terrain has no source: no WorldAabbMin or WorldAabbMax in GameBancParam {} or its parents", self.base, self.body)));
        };
        if [hi[0] - lo[0], hi[1] - lo[1]] != [w as f64 * TILE, h as f64 * TILE] {
            return Err(Error::Msg(format!("{}: its grid of {w} by {h} tiles does not fit the world box: the terrain origin is not known", self.base)));
        }
        let at: [f64; 3] = ["X", "Y", "Z"].map(|a| axis("TerrainScenePosition", a).unwrap_or(0.0));
        Ok(Some(Grid { lo, at }))
    }
}

impl Grid {
    pub fn origin(&self, t: Cell) -> [f64; 3] {
        [self.at[0] + self.lo[0] + t.0 as f64 * TILE, self.at[1], self.at[2] + self.lo[1] + t.1 as f64 * TILE]
    }
}

pub fn list(fs: &mut Files) -> Res<Vec<Def>> {
    let mut found: BTreeMap<String, Def> = BTreeMap::new();
    for f in fs.list(BODIES)? {
        let p: Vec<&str> = f.split('/').collect();
        let [_, _, area, name] = p[..] else {
            continue;
        };
        let Some((base, cell)) = split(name) else {
            continue;
        };
        let d: &mut Def = found.entry(base.clone()).or_insert_with(|| Def { base: base.clone(), area: area.to_string(), body: base, tiles: BTreeSet::new(), variant: false });
        d.tiles.extend(cell);
    }
    let mut out: Vec<Def> = Vec::new();
    for d in found.values() {
        out.push(d.clone());
        let p: Option<Node> = param(fs, &d.base)?;
        let units: &[Node] = p.as_ref().and_then(|p| p.get("NavMeshSceneAndConditionUnits")).and_then(Node::as_arr).unwrap_or(&[]);
        for u in units {
            let Some(v) = u.get("SceneName").and_then(Node::as_str).filter(|v| !v.is_empty()) else {
                continue;
            };
            if !found.contains_key(v) && !out.iter().any(|x| x.base == v && x.body == d.base) {
                out.push(Def { base: v.to_string(), variant: true, ..d.clone() });
            }
        }
    }
    out.sort_by(|a, b| a.base.cmp(&b.base));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::folder as files;

    #[test]
    fn a_parameter_file_that_is_not_one_is_an_error() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-devtools-param-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let at: std::path::PathBuf = d.join("Banc").join("GameBancParam");
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join("A.game__banc__GameBancParam.bgyml"), b"not a table").unwrap();
        let mut fs: Files = files(&d);
        assert!(param(&mut fs, "A").is_err());
        assert!(param(&mut fs, "B").unwrap().is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_body_file_name_gives_the_map_and_the_tile() {
        let f = |s: &str| split(&format!("{s}{EXT}.bphsc.zs"));
        assert_eq!(f("HyruleField_Child_X8_Z12"), Some(("HyruleField_Child".to_string(), Some((8, 12)))));
        assert_eq!(f("ForestTemple"), Some(("ForestTemple".to_string(), None)));
        assert_eq!(f("A_X_Z1"), Some(("A_X_Z1".to_string(), None)));
        assert_eq!(f("A_X1_Zb"), Some(("A_X1_Zb".to_string(), None)));
        assert_eq!(split("A.bphsc.zs"), None);
    }

    fn def() -> Def {
        Def { base: "M".into(), area: "A".into(), body: "B".into(), tiles: [(0, 0), (1, 0)].into(), variant: false }
    }

    fn xz(x: f32, z: f32) -> Node {
        Node::Map(vec![("X".into(), Node::F32(x)), ("Y".into(), Node::F32(0.0)), ("Z".into(), Node::F32(z))])
    }

    #[test]
    fn a_tile_starts_where_the_world_box_says() {
        let p: Node = Node::Map(vec![("WorldAabbMax".into(), xz(400.0, 100.0)), ("WorldAabbMin".into(), xz(-100.0, -150.0))]);
        let g: Grid = def().grid(&p).unwrap().unwrap();
        assert_eq!(g.origin((1, 0)), [150.0, 0.0, -150.0]);
    }

    #[test]
    fn a_grid_that_does_not_fit_has_no_origin() {
        let p: Node = Node::Map(vec![("WorldAabbMax".into(), xz(401.0, 100.0)), ("WorldAabbMin".into(), xz(-100.0, -150.0))]);
        assert!(def().grid(&p).is_err());
        assert!(def().grid(&Node::Map(Vec::new())).is_err());
        assert_eq!(Def { tiles: BTreeSet::new(), ..def() }.grid(&Node::Null).unwrap(), None);
    }

    #[test]
    fn files_are_named_after_the_body() {
        assert_eq!(def().body_rel(Some((1, 0))), "Phive/StaticCompoundBody/A/B_X1_Z0.Nin_Ounce_NVN2.bphsc.zs");
        assert_eq!(def().banc_rel("Static"), "Banc/A/B_Static.bcett.byml.zs");
        assert_eq!(def().id(Some((1, 0))), "M_X1_Z0");
    }
}
