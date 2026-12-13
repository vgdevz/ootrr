use std::collections::HashMap as Map;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};
use ootrr_core::sarc::{self, Entry};

use crate::files::Files;

const SHARED: &str = "Pack/ResidentCommon.pack.zs";
const PARENTS: usize = 12;
const PARTS: [&str; 18] = [
    "FallingFloor",
    "MoveFloor",
    "HangingFloor",
    "ElevatorLift",
    "ElevatorMirror",
    "_lift_",
    "DrawBridge",
    "SwitchShutter",
    "ShutterGate",
    "Broken",
    "SpikeWall",
    "GatePillar",
    "TwistRelief",
    "AirWall_HidingHoleCover",
    "ZeldaBarrier",
    "MeatRock",
    "GlassTruth",
    "RedIce",
];
const STARTS: [&str; 4] = ["Obj_Ice_", "Obj_LakeHrl_Ice_", "Obj_LonLon_Gate_", "Obj_Kokiri_Door_"];

const WATER: &str = "Water";
const NO_STOP_LAYERS: [&str; 4] = ["NoHit", WATER, "CharacterSight", "CustomReceiver"];
const NO_STOP_HIT: [&str; 14] = [
    "NoHit",
    "FilterPlayer",
    "HitOnlyCameraBody",
    "HitOnlyCameraBodyAndSight",
    "HitOnlyCameraAlphaCtrlCheck",
    "HitOnlyCharacterSight",
    "HitOnlySmallObject",
    "HitOnlyObject",
    "ObjectAndSmallObject",
    "HitToWater",
    "HitOnlyGround",
    "HitOnlyGroundAndObject",
    "HitOnlyGroundAndObjectAndWater",
    "HitOnlyGroundAndObjectWithoutSmallObject",
];
const NO_STOP_SUB: [&str; 19] = [
    "NoHit",
    "HitOnlyAnimal",
    "HitOnlyBeam",
    "HitOnlyBomb",
    "HitOnlyCucco",
    "HitOnlyDodongo",
    "HitOnlyDungeonBossGohma",
    "HitOnlyElasticBody",
    "HitOnlyEnemy",
    "HitOnlyEnemyWithDedicatedAirWall",
    "HitOnlyHookshot",
    "HitOnlyHorse",
    "HitOnlyHorseAndPoe",
    "HitOnlyNavi",
    "HitOnlyNpc",
    "HitOnlyPlayerItem",
    "HitOnlyPlayerRagdollBody",
    "HitOnlyPoe",
    "HitOnlyRollingRock",
];

#[derive(Clone, Default)]
pub struct Actors {
    shared: Option<Vec<Entry>>,
    moves: Map<String, bool>,
    walls: Map<String, bool>,
    pub(crate) boxes: Map<String, Result<Option<crate::air::Span>, String>>,
    pub(crate) pit_rows: Option<Result<std::collections::BTreeMap<String, crate::air::Span>, String>>,
    pub(crate) mats: Option<Result<crate::surf::Mats, String>>,
    pub(crate) sheets: Map<String, Result<(String, std::sync::Arc<crate::mesh::Sheet>), String>>,
    waters: Map<String, Result<bool, String>>,
}

pub(crate) fn text<'a>(n: &'a Node, k: &str) -> Option<&'a str> {
    n.get(k).and_then(Node::as_str).filter(|s| !s.is_empty())
}

fn named_mover(a: &str) -> bool {
    PARTS.iter().any(|p| a.contains(p)) || STARTS.iter().any(|p| a.starts_with(p))
}

fn door_logic(r: &str) -> bool {
    let n: &str = r.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("");
    n.strip_prefix("ActorLogic").is_some_and(|x| x.contains("Door") || x.contains("Shutter") || x == "GanonCastleGate")
}

pub(crate) fn pack_of(actor: &str) -> String {
    format!("Pack/Actor/{actor}.pack.zs")
}

pub(crate) fn uses_shape(body: &Node, entity: &Node, units: &[(String, String)], shape: &str) -> bool {
    let name: Option<&str> = text(entity, "Name");
    text(body, "ShapeName") == Some(shape) || name == Some(shape) || units.iter().any(|u| u.1 == shape && name == Some(&u.0))
}

pub(crate) fn says_air_wall(s: &str) -> bool {
    s.to_lowercase().replace("air_wall", "airwall").contains("airwall")
}

pub(crate) fn stops_link(body: &Node) -> bool {
    let layer: bool = body.get("LayerEntity").and_then(Node::as_str).is_some_and(|l| !NO_STOP_LAYERS.contains(&l));
    let hit: bool = text(body, "EnableLayerHitMask").is_none_or(|m| !NO_STOP_HIT.contains(&m));
    layer && hit && text(body, "EnableSubLayerHitMask").is_none_or(|m| !NO_STOP_SUB.contains(&m))
}

pub(crate) fn preset_wall(shape: &Node) -> bool {
    let Node::Map(m) = shape else {
        return false;
    };
    m.iter()
        .filter_map(|(_, v)| v.as_arr())
        .flatten()
        .filter_map(|s| s.get("MaterialPresets").and_then(Node::as_arr))
        .flatten()
        .any(|p| p.as_str().is_some_and(|p| p.contains("AirWall")))
}

impl Actors {
    fn load_shared(&mut self, fs: &mut Files) -> Res<()> {
        if self.shared.is_none() {
            let b: Vec<u8> = fs.read_zs(SHARED)?;
            self.shared = Some(sarc::parse(&b)?);
        }
        Ok(())
    }

    pub(crate) fn file(&mut self, fs: &mut Files, pack: &[Entry], path: &str, depth: usize) -> Res<Node> {
        if depth > PARENTS {
            return Err(Error::Msg(format!("{path}: more than {PARENTS} parents")));
        }
        let p: &str = path.strip_prefix('?').unwrap_or(path);
        let key: String = p.strip_prefix("Work/").unwrap_or(p).replace(".gyml", ".bgyml");
        let d: Node = match sarc::get(pack, &key) {
            Some(e) => Byml::view(&e.data)?,
            None => {
                self.load_shared(fs)?;
                let found: Option<&Entry> = self.shared.as_deref().and_then(|s| sarc::get(s, &key));
                Byml::view(&found.ok_or_else(|| Error::Msg(format!("no file {key} in the actor's pack or the shared one")))?.data)?
            }
        };
        let Some(parent) = d.get("$parent").and_then(Node::as_str).map(str::to_string) else {
            return Ok(d);
        };
        let mut out: Node = self.file(fs, pack, &parent, depth + 1)?;
        let Node::Map(own) = d else {
            return Err(Error::Format("an actor file is not a table"));
        };
        for (k, v) in own {
            match (out.get_mut(&k), v) {
                (Some(old @ Node::Map(_)), Node::Map(new)) if k == "Components" => {
                    for (j, w) in new {
                        old.set(&j, w);
                    }
                }
                (_, v) => {
                    out.set(&k, v);
                }
            }
        }
        Ok(out)
    }

    fn states_motion(&mut self, fs: &mut Files, pack: &[Entry], comp: Option<&Node>) -> Res<bool> {
        let Some(physics) = comp.and_then(|c| text(c, "PhysicsRef")) else {
            return Ok(false);
        };
        let physics: Node = self.file(fs, pack, physics, 0)?;
        let Some(set) = text(&physics, "ControllerSetPath") else {
            return Ok(false);
        };
        let set: Node = self.file(fs, pack, set, 0)?;
        for e in set.get("RigidBodyEntityNamePathAry").and_then(Node::as_arr).unwrap_or(&[]) {
            let p: &str = text(e, "FilePath").ok_or(Error::Format("a body has no file"))?;
            let body: Node = self.file(fs, pack, p, 0)?;
            if text(&body, "LayerEntity").is_some_and(|l| l.starts_with("Ground")) && body.get("MotionType").is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn door(&mut self, fs: &mut Files, pack: &[Entry], comp: Option<&Node>) -> Res<bool> {
        let Some(c) = comp else {
            return Ok(false);
        };
        if text(c, "ActorLogicNodeRef").is_some_and(door_logic) {
            return Ok(true);
        }
        match text(c, "GameParameterTableRef") {
            Some(t) => Ok(self.file(fs, pack, t, 0)?.get("Components").is_some_and(|c| c.get("DoorBaseParam").is_some())),
            None => Ok(false),
        }
    }

    fn judge(&mut self, fs: &mut Files, actor: &str, raw: &[u8]) -> Res<bool> {
        let pack: Vec<Entry> = sarc::parse(&fs.unpack(raw)?)?;
        let top: Node = self.file(fs, &pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml"), 0)?;
        let comp: Option<&Node> = top.get("Components");
        Ok(self.states_motion(fs, &pack, comp)? || self.door(fs, &pack, comp)?)
    }

    fn wall_of(&mut self, fs: &mut Files, actor: &str, raw: &[u8]) -> Res<bool> {
        let pack: Vec<Entry> = sarc::parse(&fs.unpack(raw)?)?;
        self.wall_in(fs, actor, &pack)
    }

    fn wall_in(&mut self, fs: &mut Files, actor: &str, pack: &[Entry]) -> Res<bool> {
        let top: Node = self.file(fs, pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml"), 0)?;
        let Some(comp) = top.get("Components") else {
            return Ok(false);
        };
        let logic: &str = text(comp, "ActorLogicNodeRef").and_then(|l| l.rsplit('/').next()).unwrap_or("");
        let named: bool = says_air_wall(actor) || says_air_wall(logic);
        let Some(physics) = text(comp, "PhysicsRef") else {
            return Ok(false);
        };
        let physics: Node = self.file(fs, pack, physics, 0)?;
        let Some(set) = text(&physics, "ControllerSetPath") else {
            return Ok(false);
        };
        let set: Node = self.file(fs, pack, set, 0)?;
        let of = |k: &str| set.get(k).and_then(Node::as_arr).unwrap_or(&[]);
        let mut units: Vec<(String, String)> = Vec::new();
        for e in of("ControllerEntityNamePathAry") {
            let c: Node = self.file(fs, pack, text(e, "FilePath").ok_or(Error::Format("a controller has no file"))?, 0)?;
            for u in c.get("RigidBodyControllerUnitAry").and_then(Node::as_arr).unwrap_or(&[]) {
                if let (Some(n), Some(s)) = (text(u, "Name"), text(u, "ShapeName")) {
                    units.push((n.to_string(), s.to_string()));
                }
            }
        }
        let mut any: bool = false;
        for e in of("RigidBodyEntityNamePathAry") {
            let body: Node = self.file(fs, pack, text(e, "FilePath").ok_or(Error::Format("a body has no file"))?, 0)?;
            if !stops_link(&body) {
                continue;
            }
            let mut wall: bool = named || text(&body, "SubLayerEntity") == Some("AirWall");
            for s in of("ShapeNamePathAry") {
                let mine: bool = text(s, "Name").is_some_and(|n| uses_shape(&body, e, &units, n));
                if let Some(p) = text(s, "FilePath").filter(|_| mine && !wall) {
                    wall = preset_wall(&self.file(fs, pack, p, 0)?);
                }
            }
            if !wall {
                return Ok(false);
            }
            any = true;
        }
        Ok(any)
    }

    pub fn air_wall(&mut self, fs: &mut Files, actor: &str) -> Res<bool> {
        if let Some(w) = self.walls.get(actor) {
            return Ok(*w);
        }
        self.load_shared(fs)?;
        let w: bool = match fs.read_opt(&pack_of(actor))? {
            Some(b) => self.wall_of(fs, actor, &b).unwrap_or_else(|_| says_air_wall(actor)),
            None => says_air_wall(actor),
        };
        self.walls.insert(actor.to_string(), w);
        Ok(w)
    }

    pub fn may_move(&mut self, fs: &mut Files, actor: &str) -> Res<bool> {
        if let Some(m) = self.moves.get(actor) {
            return Ok(*m);
        }
        self.load_shared(fs)?;
        let m: bool = named_mover(actor)
            || match fs.read_opt(&pack_of(actor))? {
                Some(b) => self.judge(fs, actor, &b).unwrap_or(true),
                None => true,
            };
        self.moves.insert(actor.to_string(), m);
        Ok(m)
    }

    pub(crate) fn water_in(&mut self, fs: &mut Files, actor: &str, pack: &[Entry]) -> Res<bool> {
        let top: Node = self.file(fs, pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml"), 0)?;
        let Some(physics) = top.get("Components").and_then(|c| text(c, "PhysicsRef")) else {
            return Ok(false);
        };
        let physics: Node = self.file(fs, pack, physics, 0)?;
        let Some(set) = text(&physics, "ControllerSetPath") else {
            return Ok(false);
        };
        let set: Node = self.file(fs, pack, set, 0)?;
        for e in set.get("RigidBodyEntityNamePathAry").and_then(Node::as_arr).unwrap_or(&[]) {
            let body: Node = self.file(fs, pack, text(e, "FilePath").ok_or(Error::Format("a body has no file"))?, 0)?;
            if text(&body, "LayerEntity") == Some(WATER) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn water(&mut self, fs: &mut Files, actor: &str) -> Result<bool, String> {
        if let Some(w) = self.waters.get(actor) {
            return w.clone();
        }
        let got = |a: &mut Actors, fs: &mut Files| -> Res<bool> {
            a.load_shared(fs)?;
            match fs.read_opt(&pack_of(actor))? {
                Some(raw) => {
                    let pack: Vec<Entry> = sarc::parse(&fs.unpack(&raw)?)?;
                    a.water_in(fs, actor, &pack)
                }
                None => Ok(false),
            }
        };
        let w: Result<bool, String> = got(self, fs).map_err(|e| e.to_string());
        self.waters.insert(actor.to_string(), w.clone());
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::folder as files;

    #[test]
    fn fixed_scenery_is_read_and_stays_fixed() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut fs: Files = Files::folder(std::path::Path::new(&root)).unwrap();
        let mut a: Actors = Actors::default();
        for n in ["Land_DeathMtTrail_Base_A_13", "Land_Deku_Ground_A_06", "Land_IvyClimbableAirWall_A_01"] {
            let b: Vec<u8> = fs.read(&pack_of(n)).unwrap();
            assert!(!a.judge(&mut fs, n, &b).unwrap(), "{n}");
        }
    }

    fn wall(a: &mut Actors, fs: &mut Files, n: &str) -> bool {
        let b: Vec<u8> = fs.read(&pack_of(n)).unwrap();
        a.wall_of(fs, n, &b).unwrap()
    }

    #[test]
    fn a_shape_may_be_named_by_the_controller_alone() {
        let of = |v: &[(&str, &str)]| Node::Map(v.iter().map(|(k, t)| (k.to_string(), Node::Str(t.to_string()))).collect());
        let (body, entity): (Node, Node) = (of(&[]), of(&[("Name", "Body")]));
        let units: [(String, String); 1] = [("Body".to_string(), "Wall".to_string())];
        assert!(uses_shape(&body, &entity, &units, "Wall"));
        assert!(!uses_shape(&body, &entity, &[], "Wall"));
        assert!(!uses_shape(&body, &of(&[("Name", "Other")]), &units, "Wall"));
        assert!(uses_shape(&of(&[("ShapeName", "Wall")]), &entity, &[], "Wall"));
    }

    fn file(path: &str, root: Node) -> Entry {
        Entry { name: path.into(), data: Byml { root, version: 7, big: false }.write().unwrap() }
    }

    fn map(v: Vec<(&str, Node)>) -> Node {
        let mut v: Vec<(String, Node)> = v.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        Node::Map(v)
    }

    fn s(t: &str) -> Node {
        Node::Str(t.into())
    }

    fn one(v: Vec<(&str, Node)>) -> Node {
        Node::Arr(vec![map(v)])
    }

    fn wall_pack(unit: &str) -> Vec<Entry> {
        vec![
            file("Actor/Obj_A.engine__actor__ActorParam.bgyml", map(vec![("Components", map(vec![("PhysicsRef", s("P.gyml"))]))])),
            file("P.bgyml", map(vec![("ControllerSetPath", s("Set.gyml"))])),
            file(
                "Set.bgyml",
                map(vec![
                    ("ControllerEntityNamePathAry", one(vec![("FilePath", s("C.gyml"))])),
                    ("RigidBodyEntityNamePathAry", one(vec![("FilePath", s("B.gyml")), ("Name", s("Body"))])),
                    ("ShapeNamePathAry", one(vec![("FilePath", s("S.gyml")), ("Name", s("Wall"))])),
                ]),
            ),
            file("C.bgyml", map(vec![("RigidBodyControllerUnitAry", one(vec![("Name", s(unit)), ("ShapeName", s("Wall"))]))])),
            file("B.bgyml", map(vec![("LayerEntity", s("Ground"))])),
            file("S.bgyml", map(vec![("Box", one(vec![("MaterialPresets", Node::Arr(vec![s("AirWall")]))]))])),
        ]
    }

    #[test]
    fn a_controller_s_unit_gives_a_body_its_shape() {
        let mut fs: Files = files(std::path::Path::new("."));
        let mut a: Actors = Actors::default();
        assert!(a.wall_in(&mut fs, "Obj_A", &wall_pack("Body")).unwrap());
        assert!(!a.wall_in(&mut fs, "Obj_A", &wall_pack("Other")).unwrap());
    }

    #[test]
    fn a_body_on_the_water_layer_makes_an_actor_water() {
        let mut fs: Files = files(std::path::Path::new("."));
        let mut a: Actors = Actors::default();
        assert!(!a.water_in(&mut fs, "Obj_A", &wall_pack("Body")).unwrap());
        let mut wet: Vec<Entry> = wall_pack("Body");
        wet.retain(|e| e.name != "B.bgyml");
        wet.push(file("B.bgyml", map(vec![("LayerEntity", s(WATER))])));
        assert!(a.water_in(&mut fs, "Obj_A", &wet).unwrap());
    }

    #[test]
    fn a_shared_pack_that_can_t_be_read_is_an_error() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-devtools-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Pack")).unwrap();
        std::fs::write(d.join(SHARED), b"not a pack").unwrap();
        let mut fs: Files = files(&d);
        assert!(Actors::default().air_wall(&mut fs, "Obj_A").is_err());
        assert!(Actors::default().may_move(&mut fs, "Obj_A").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_invisible_wall_is_told_from_scenery() {
        assert!(says_air_wall("FldObj_AirWall_A") && says_air_wall("X_Air_Wall") && !says_air_wall("Obj_Wall_A"));
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut fs: Files = Files::folder(std::path::Path::new(&root)).unwrap();
        let mut a: Actors = Actors::default();
        assert!(wall(&mut a, &mut fs, "Land_IvyClimbableAirWall_A_01"));
        assert!(!wall(&mut a, &mut fs, "Land_Deku_Ground_A_06"));
    }

    #[test]
    fn movers_are_told_by_name_where_the_data_says_nothing() {
        for a in ["DgnObj_FallingFloor_A", "Obj_Ice_A_01", "Obj_LakeHrl_Ice_B", "DgnObj_RedIce", "Obj_Kokiri_Door_A"] {
            assert!(named_mover(a), "{a}");
        }
        for a in ["Obj_Wall_A", "Enemy_Obj_Ice_A", "Obj_Pot_A"] {
            assert!(!named_mover(a), "{a}");
        }
    }

    #[test]
    fn doors_are_told_by_their_logic() {
        for r in ["Work/Logic/ActorLogicDungeonDoor.x.gyml", "ActorLogicShutterA", "a/ActorLogicGanonCastleGate.b"] {
            assert!(door_logic(r), "{r}");
        }
        for r in ["ActorLogicSimpleActor", "Door/ActorLogicSimple.x", "ActorLogicGanonCastleGateB", "None"] {
            assert!(!door_logic(r), "{r}");
        }
    }
}
