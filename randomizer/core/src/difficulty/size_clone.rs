use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::size_data::SizeSpec;
use crate::difficulty::size_shapes::{self as sh, unwork, work};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const SCRIPTED_LIFE: i32 = 100;
pub const MAX_LIFE: i32 = 99;
pub const MIN_INTERVAL: f64 = 5.0;
pub const MODEL_KEY: &str = "ModelInfoRef";
pub const PHYSICS_KEY: &str = "PhysicsRef";
pub const LIFE_KEY: &str = "LifeRef";
pub const TABLE_KEY: &str = "GameParameterTableRef";
pub const BALANCE_KEY: &str = "GameBalanceClientRef";
pub const SENSE_KEY: &str = "PerceptionReceiverRef";
pub const ATTACK_COMP: &str = "gamebalance_AttackParam";
pub const MOVE_COMP: &str = "MovementParam";
pub const INTERVAL_KEY: &str = "AttackIntervalRef";
pub const SIGHT: &str = "SightParam";
pub const SIGHT_RANGES: &[&str] = &["AlertHorizontalRange", "DiscoverHorizontalRange", "TrackHorizontalRange"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalScale {
    pub hp: f32,
    pub damage: f32,
    pub speed: f32,
}

impl Default for GlobalScale {
    fn default() -> Self {
        GlobalScale { hp: 1.0, damage: 1.0, speed: 1.0 }
    }
}

pub fn life_of(base: i32, spec: &SizeSpec, g: GlobalScale) -> Option<i32> {
    if let Some(v) = spec.overrides.hp {
        return Some(v.clamp(1, i32::MAX as i64) as i32);
    }
    if !(1..SCRIPTED_LIFE).contains(&base) {
        return None;
    }
    let v: f64 = (base as f64 * spec.hp_mult * g.hp as f64).round();
    Some(v.clamp(1.0, MAX_LIFE as f64) as i32)
}

pub fn damage_of(base: i32, spec: &SizeSpec, g: GlobalScale) -> Option<i32> {
    if let Some(v) = spec.overrides.damage {
        return Some(v.clamp(1, i32::MAX as i64) as i32);
    }
    if base < 1 {
        return None;
    }
    let v: f64 = (base as f64 * spec.damage_mult * g.damage as f64).round();
    Some(v.clamp(1.0, i32::MAX as f64) as i32)
}

pub fn interval_of(v: f64, mult: f64) -> f64 {
    if v <= 0.0 {
        return v;
    }
    (v * mult).round().max(MIN_INTERVAL)
}

pub fn speed_of(key: &str, v: f64, spec: &SizeSpec, g: GlobalScale) -> Option<f64> {
    if !key.ends_with("Speed") {
        return None;
    }
    if key.contains("Rotate") {
        return Some(v * spec.turn_speed_mult);
    }
    Some(v * spec.speed_mult * g.speed as f64)
}

pub fn file_for(src: &str, class: &str) -> Res<String> {
    let (dir, name): (&str, &str) = src.rsplit_once('/').ok_or_else(|| E::Msg(format!("enemy sizes: {src} has no folder")))?;
    let ext: &str = name.split_once('.').ok_or_else(|| E::Msg(format!("enemy sizes: {src} has no extension")))?.1;
    Ok(format!("{dir}/{class}.{ext}"))
}

fn entry<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("enemy sizes: {p} is not in the pack, the game files differ")))
}

fn parse(e: &Entry) -> Res<Byml> {
    Byml::parse(&e.data).map_err(|x| E::Msg(format!("enemy sizes: {}: {x}", e.name)))
}

fn chain(es: &[Entry], p: &str) -> Res<Vec<Byml>> {
    let mut out: Vec<Byml> = vec![parse(entry(es, p)?)?];
    loop {
        let up: Option<String> = out.last().and_then(|y| y.root.get("$parent")).and_then(Node::as_str).and_then(unwork);
        let Some(up) = up else {
            return Ok(out);
        };
        if out.len() > sh::MAX_PARENTS {
            return Err(E::Msg(format!("enemy sizes: {p} has too many parents")));
        }
        let Some(e) = es.iter().find(|e| e.name == up) else {
            return Ok(out);
        };
        out.push(parse(e)?);
    }
}

fn find<'a>(ys: &'a [Byml], path: &[&str]) -> Option<&'a Node> {
    ys.iter().find_map(|y| path.iter().try_fold(&y.root, |n, k| n.get(k)))
}

fn keys(ys: &[Byml]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for y in ys {
        if let Node::Map(m) = &y.root {
            for (k, _) in m.iter().filter(|(k, _)| k != "$parent") {
                if !out.contains(k) {
                    out.push(k.clone());
                }
            }
        }
    }
    out
}

fn comp(es: &[Entry], file: &str, key: &str) -> Res<Option<String>> {
    let ys: Vec<Byml> = chain(es, file)?;
    Ok(find(&ys, &["Components", key]).and_then(Node::as_str).and_then(|s| s.strip_prefix('?')).map(|s| s.to_string()))
}

fn merged(ys: &[Byml], key: &str) -> Option<Node> {
    let mut out: Option<Node> = None;
    for y in ys.iter().rev() {
        let Some(Node::Map(m)) = y.root.get(key) else { continue };
        let o: &mut Node = out.get_or_insert_with(|| Node::Map(Vec::new()));
        for (k, v) in m {
            o.set(k, v.clone());
        }
    }
    out
}

fn num(n: &Node) -> Option<f64> {
    match n {
        Node::F32(v) => Some(*v as f64),
        Node::F64(v) => Some(*v),
        Node::I32(v) => Some(*v as f64),
        Node::U32(v) => Some(*v as f64),
        _ => None,
    }
}

fn like(n: &Node, v: f64) -> Node {
    match n {
        Node::F32(_) => Node::F32(v as f32),
        Node::F64(_) => Node::F64(v),
        Node::I32(_) => Node::I32(v.round() as i32),
        Node::U32(_) => Node::U32(v.round().max(0.0) as u32),
        other => other.clone(),
    }
}

struct Job<'a> {
    base: &'a [Entry],
    kind: &'a str,
    class: &'a str,
    spec: &'a SizeSpec,
    global: GlobalScale,
    actor: String,
    out: Vec<Entry>,
    comps: Vec<(&'static str, String)>,
}

impl Job<'_> {
    fn copy(&self, src: &str) -> Res<(String, Byml)> {
        Ok((file_for(src, self.class)?, parse(entry(self.base, src)?)?))
    }

    fn put(&mut self, name: String, y: &Byml) -> Res<()> {
        if self.out.iter().any(|e| e.name == name) {
            return Err(E::Msg(format!("enemy sizes: {name} would be written twice")));
        }
        self.out.push(Entry { name, data: y.write()? });
        Ok(())
    }

    fn model(&mut self) -> Res<()> {
        let src: String = comp(self.base, &self.actor, MODEL_KEY)?.ok_or_else(|| E::Msg(format!("enemy sizes: {} has no model file", self.kind)))?;
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        let old: Option<&Node> = find(&ys, &["DebugModelScale"]);
        let mut s: Node = Node::Map(Vec::new());
        for k in ["X", "Y", "Z"] {
            let v: f64 = old.and_then(|o| o.get(k)).and_then(num).unwrap_or(1.0);
            s.set(k, Node::F32((v * self.spec.scale) as f32));
        }
        y.root.set("DebugModelScale", s);
        if let Some(f) = self.spec.overrides.color_frame {
            let mut anims: Vec<Node> = find(&ys, &["ModelVariationAnims"]).and_then(Node::as_arr).map(|a| a.to_vec()).unwrap_or_default();
            let first: &mut Node = anims.first_mut().ok_or_else(|| E::Msg(format!("enemy sizes: {} has no colour animation for its colour override", self.kind)))?;
            first.set("Frame", Node::F32(f as f32));
            y.root.set("ModelVariationAnims", Node::Arr(anims));
        }
        self.put(to.clone(), &y)?;
        self.comps.push((MODEL_KEY, format!("?{to}")));
        Ok(())
    }

    fn physics(&mut self) -> Res<()> {
        let src: String = comp(self.base, &self.actor, PHYSICS_KEY)?.ok_or_else(|| E::Msg(format!("enemy sizes: {} has no physics file", self.kind)))?;
        let es: Vec<Entry> = sh::physics_entries(self.base, self.kind, self.class, &src, self.spec.scale as f32)?;
        for e in es {
            if self.out.iter().any(|o| o.name == e.name) {
                return Err(E::Msg(format!("enemy sizes: {} would be written twice", e.name)));
            }
            self.out.push(e);
        }
        self.comps.push((PHYSICS_KEY, format!("?{}", sh::physics_file(self.class))));
        Ok(())
    }

    fn life(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, LIFE_KEY)? else {
            return Ok(());
        };
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let Some(lp) = find(&ys, &["LifeParameters"]).and_then(Node::as_str).and_then(unwork) else {
            return Ok(());
        };
        let ls: Vec<Byml> = chain(self.base, &lp)?;
        let Some(Node::I32(max)) = find(&ls, &["MaxLife"]) else {
            return Ok(());
        };
        let Some(n) = life_of(*max, self.spec, self.global) else {
            return Ok(());
        };
        let (lto, mut ly): (String, Byml) = self.copy(&lp)?;
        ly.root.set("MaxLife", Node::I32(n));
        self.put(lto.clone(), &ly)?;
        let (cto, mut cy): (String, Byml) = self.copy(&src)?;
        cy.root.set("LifeParameters", Node::Str(work(&lto)));
        self.put(cto.clone(), &cy)?;
        self.comps.push((LIFE_KEY, format!("?{cto}")));
        Ok(())
    }

    fn attack(&mut self, src: &str) -> Res<Option<String>> {
        let ys: Vec<Byml> = chain(self.base, src)?;
        let Some(Node::I32(base)) = find(&ys, &["BaseAttackPower"]) else {
            return Ok(None);
        };
        let Some(n) = damage_of(*base, self.spec, self.global) else {
            return Ok(None);
        };
        let (to, mut y): (String, Byml) = self.copy(src)?;
        y.root.set("BaseAttackPower", Node::I32(n));
        self.put(to.clone(), &y)?;
        Ok(Some(to))
    }

    fn movement(&mut self, src: &str) -> Res<Option<String>> {
        let ys: Vec<Byml> = chain(self.base, src)?;
        let (to, mut y): (String, Byml) = self.copy(src)?;
        let mut hit: bool = false;
        for k in keys(&ys) {
            let Some(old) = find(&ys, &[&k]) else { continue };
            let Some(v) = num(old).and_then(|v| speed_of(&k, v, self.spec, self.global)) else { continue };
            y.root.set(&k, like(old, v));
            hit = true;
        }
        if !hit {
            return Ok(None);
        }
        self.put(to.clone(), &y)?;
        Ok(Some(to))
    }

    fn table(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, TABLE_KEY)? else {
            return Ok(());
        };
        let mut edits: Vec<(&'static str, String)> = Vec::new();
        if let Some(a) = comp(self.base, &src, ATTACK_COMP)? {
            if let Some(to) = self.attack(&a)? {
                edits.push((ATTACK_COMP, to));
            }
        }
        if let Some(m) = comp(self.base, &src, MOVE_COMP)? {
            if let Some(to) = self.movement(&m)? {
                edits.push((MOVE_COMP, to));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        if y.root.get("Components").is_none() {
            y.root.set("Components", Node::Map(Vec::new()));
        }
        let c: &mut Node = y.root.get_mut("Components").ok_or(E::Format("enemy sizes: a parameter table is not a map"))?;
        for (k, v) in edits {
            c.set(k, Node::Str(format!("?{v}")));
        }
        self.put(to.clone(), &y)?;
        self.comps.push((TABLE_KEY, format!("?{to}")));
        Ok(())
    }

    fn interval(&mut self) -> Res<()> {
        let Some(gbc) = comp(self.base, &self.actor, BALANCE_KEY)? else {
            return Ok(());
        };
        let gs: Vec<Byml> = chain(self.base, &gbc)?;
        let Some(iv) = find(&gs, &[INTERVAL_KEY]).and_then(Node::as_str).and_then(unwork) else {
            return Ok(());
        };
        let is: Vec<Byml> = chain(self.base, &iv)?;
        let (ito, mut iy): (String, Byml) = self.copy(&iv)?;
        for k in keys(&is).iter().filter(|k| k.contains("Interval")) {
            let Some(old) = find(&is, &[k]) else { continue };
            let Some(v) = num(old) else { continue };
            iy.root.set(k, like(old, interval_of(v, self.spec.attack_interval_mult)));
        }
        self.put(ito.clone(), &iy)?;
        let (gto, mut gy): (String, Byml) = self.copy(&gbc)?;
        gy.root.set(INTERVAL_KEY, Node::Str(work(&ito)));
        self.put(gto.clone(), &gy)?;
        self.comps.push((BALANCE_KEY, format!("?{gto}")));
        Ok(())
    }

    fn sense(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, SENSE_KEY)? else {
            return Ok(());
        };
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        let mut hit: bool = false;
        if let Some(full) = merged(&ys, SIGHT) {
            y.root.set(SIGHT, full);
        }
        for k in SIGHT_RANGES {
            let Some(old) = find(&ys, &[SIGHT, k]) else { continue };
            let Some(v) = num(old).filter(|v| *v > 0.0) else { continue };
            let s: &mut Node = y.root.get_mut(SIGHT).ok_or(E::Format("enemy sizes: a sight block is not a map"))?;
            s.set(k, like(old, v * self.spec.sight_mult));
            hit = true;
        }
        if !hit {
            return Ok(());
        }
        self.put(to.clone(), &y)?;
        self.comps.push((SENSE_KEY, format!("?{to}")));
        Ok(())
    }
}

pub fn clone_pack_entries(base_entries: &[Entry], base_kind: &str, spec: &SizeSpec, global: GlobalScale) -> Res<Vec<Entry>> {
    let class: &str = &spec.actor;
    let actor: String = pk::actor_file(base_kind);
    entry(base_entries, &actor)?;
    if base_entries.iter().any(|e| e.name == pk::actor_file(class)) {
        return Err(E::Msg(format!("enemy sizes: the {base_kind} pack already holds {class}")));
    }
    let mut j: Job = Job { base: base_entries, kind: base_kind, class, spec, global, actor, out: Vec::new(), comps: Vec::new() };
    j.model()?;
    j.physics()?;
    j.life()?;
    j.table()?;
    j.interval()?;
    j.sense()?;
    if let Some(e) = j.out.iter().find(|e| base_entries.iter().any(|b| b.name == e.name)) {
        return Err(E::Msg(format!("enemy sizes: {class} would overwrite the shared file {}", e.name)));
    }
    let comps: Vec<(&str, String)> = j.comps.iter().map(|(k, v)| (*k, v.clone())).collect();
    let own: Entry = Entry { name: pk::actor_file(class), data: pk::actor_param_with(base_kind, &comps)? };
    let mut all: Vec<Entry> = base_entries.to_vec();
    all.push(own);
    all.extend(j.out);
    Ok(all)
}

pub fn build_clones(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, requests: &[(&str, &SizeSpec)], global: GlobalScale) -> Res<Made> {
    let mut m: Made = Made::default();
    let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = pk::current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = pk::current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    for (kind, spec) in requests {
        let class: &str = &spec.actor;
        let path: String = pk::pack_of(class);
        if rf.has(&path)? || m.outs.iter().any(|o| o.path == path) {
            return Err(E::Msg(format!("enemy sizes: {class} is already a pack")));
        }
        let bz: Vec<u8> = match have(&pk::pack_of(kind)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(kind))?,
        };
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = sarc::parse(&braw)?;
        let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
        let es: Vec<Entry> = clone_pack_entries(&base, kind, spec, global)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        for e in es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)) {
            let own: u32 = file_size(rst, &near, &e.name, e.data.len())?;
            m.sizes.push((e.name.clone(), sh::chain_size(rst, &e.data, own)?));
        }
        m.sizes.push((path.clone(), pack_size(raw.len())?));
        m.outs.push(Out { path, z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut info, &mut game, kind, class, braw.len(), raw.len())?;
        pk::tags(&mut tag, kind, class)?;
    }
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as Map;

    use crate::ainb::Ainb;
    use crate::custom_enemies as ce;
    use crate::difficulty::size_data::{table, Overrides, SizeTable, Tier};
    use crate::difficulty::size_shapes::{physics_file, set_file, SHAPE_DIR, SHAPE_EXT};
    use crate::json::{self as js, Json as J};
    use crate::rsizetable;

    const KIND: &str = "Enemy_A";
    const CLASS: &str = "Enemy_C_XL_A";
    const MODEL: &str = "Component/ModelInfo/Enemy_A.engine__component__ModelInfo.bgyml";
    const LIFE: &str = "Component/LifeParam/Enemy_A.game__component__LifeParam.bgyml";
    const LIFE_UP: &str = "Component/LifeParam/Default.game__component__LifeParam.bgyml";
    const LIFE_PARAMS: &str = "Life/LifeParameters/Enemy_A.game__life__LifeParameters.bgyml";
    const TABLE: &str = "GameParameter/GameParameterTable/Enemy_A.engine__actor__GameParameterTable.bgyml";
    const ATTACK: &str = "GameBalance/AttackParam/Enemy_A.game__gamebalance__AttackParam.bgyml";
    const MOVE: &str = "BSA/MovementParam/Enemy_A.game__bsa__MovementParam.bgyml";
    const BALANCE: &str = "Component/GameBalanceClientParam/Enemy_A.game__component__GameBalanceClientParam.bgyml";
    const INTERVAL: &str = "GameBalance/AttackInterval/Default.game__gamebalance__AttackInterval.bgyml";
    const SENSE_FILE: &str = "Component/PerceptionReceiverParam/Enemy_A.game__component__PerceptionReceiverParam.bgyml";

    fn k(s: &str, n: Node) -> (String, Node) {
        (s.to_string(), n)
    }

    fn bytes(n: Node) -> Vec<u8> {
        Byml { root: n, version: 7, big: false }.write().unwrap()
    }

    fn xyz(x: f32, y: f32, z: f32) -> Node {
        Node::Map(vec![k("X", Node::F32(x)), k("Y", Node::F32(y)), k("Z", Node::F32(z))])
    }

    fn spec(scale: f64, mult: f64) -> SizeSpec {
        SizeSpec {
            actor: CLASS.to_string(),
            scale,
            hp_mult: mult,
            damage_mult: mult,
            speed_mult: mult,
            turn_speed_mult: mult,
            attack_interval_mult: mult,
            sight_mult: mult,
            hand_tuned: false,
            overrides: Overrides { color_frame: None, hp: None, damage: None, pins: Vec::new() },
        }
    }

    fn shape(kind: &str) -> Vec<u8> {
        bytes(Node::Map(vec![k(kind, Node::Arr(vec![Node::Map(vec![k("Radius", Node::F32(0.5))])]))]))
    }

    fn pack(shape_kind: &str, life: i32) -> Vec<Entry> {
        let shape_file: String = format!("{SHAPE_DIR}Enemy_A_Body{SHAPE_EXT}");
        let comps: Vec<(String, Node)> = [(MODEL_KEY, MODEL.to_string()), (PHYSICS_KEY, physics_file(KIND)), (LIFE_KEY, LIFE.to_string()), (TABLE_KEY, TABLE.to_string()), (BALANCE_KEY, BALANCE.to_string()), (SENSE_KEY, SENSE_FILE.to_string())]
            .into_iter()
            .map(|(a, b)| k(a, Node::Str(format!("?{b}"))))
            .collect();
        let anim: Node = Node::Map(vec![k("Fmab", Node::Str("Work/Model/A_Color.fmab".to_string()))]);
        let row: Node = Node::Map(vec![k("FilePath", Node::Str(work(&shape_file)))]);
        let table: Node = Node::Map(vec![k("Components", Node::Map(vec![k(ATTACK_COMP, Node::Str(format!("?{ATTACK}"))), k(MOVE_COMP, Node::Str(format!("?{MOVE}")))]))]);
        let moves: Node = Node::Map(vec![k("WalkRotateSpeed", Node::F32(240.0)), k("WalkSpeed", Node::F32(3.0)), k("WalkSpeedApproachRatio", Node::F32(0.1))]);
        let ints: Node = Node::Map(vec![k("LongIntervalMin", Node::F32(4.0)), k("ShortIntervalMax", Node::F32(60.0)), k("ShortIntervalMin", Node::F32(15.0))]);
        let sight: Node = Node::Map(vec![k(SIGHT, Node::Map(vec![k("DiscoverAngle", Node::F32(-1.0)), k("DiscoverHorizontalRange", Node::F32(50.0))]))]);
        vec![
            Entry { name: pk::actor_file(KIND), data: bytes(Node::Map(vec![k("Components", Node::Map(comps))])) },
            Entry { name: MODEL.to_string(), data: bytes(Node::Map(vec![k("DebugModelScale", xyz(2.0, 2.0, 2.0)), k("ModelVariationAnims", Node::Arr(vec![anim]))])) },
            Entry { name: shape_file, data: shape(shape_kind) },
            Entry { name: set_file(KIND), data: bytes(Node::Map(vec![k("ShapeNamePathAry", Node::Arr(vec![row]))])) },
            Entry { name: physics_file(KIND), data: bytes(Node::Map(vec![k("ControllerSetPath", Node::Str(work(&set_file(KIND))))])) },
            Entry { name: LIFE_UP.to_string(), data: bytes(Node::Map(vec![k("IsDamagedWhileInvincibile", Node::Bool(true))])) },
            Entry { name: LIFE.to_string(), data: bytes(Node::Map(vec![k("$parent", Node::Str(work(LIFE_UP))), k("LifeParameters", Node::Str(work(LIFE_PARAMS)))])) },
            Entry { name: LIFE_PARAMS.to_string(), data: bytes(Node::Map(vec![k("MaxLife", Node::I32(life))])) },
            Entry { name: TABLE.to_string(), data: bytes(table) },
            Entry { name: ATTACK.to_string(), data: bytes(Node::Map(vec![k("BaseAttackPower", Node::I32(2))])) },
            Entry { name: MOVE.to_string(), data: bytes(moves) },
            Entry { name: BALANCE.to_string(), data: bytes(Node::Map(vec![k(INTERVAL_KEY, Node::Str(work(INTERVAL)))])) },
            Entry { name: INTERVAL.to_string(), data: bytes(ints) },
            Entry { name: SENSE_FILE.to_string(), data: bytes(sight) },
        ]
    }

    fn read(es: &[Entry], p: &str) -> Byml {
        Byml::parse(&es.iter().find(|e| e.name == p).unwrap_or_else(|| panic!("{p} missing")).data).unwrap()
    }

    fn near(n: Option<&Node>, want: f32) {
        match n {
            Some(Node::F32(v)) => assert!((v - want).abs() < 1e-4, "{v} against {want}"),
            other => panic!("{other:?} against {want}"),
        }
    }

    fn reference(es: &[Entry], key: &str) -> Option<String> {
        read(es, &pk::actor_file(CLASS)).root.get("Components").and_then(|c| c.get(key)).and_then(Node::as_str).map(|s| s.to_string())
    }

    #[test]
    fn life_rounds_clamps_stacks_and_takes_an_exact_override() {
        let g: GlobalScale = GlobalScale::default();
        assert_eq!(life_of(18, &spec(1.5, 1.5), g), Some(27));
        assert_eq!(life_of(90, &spec(2.0, 2.0), g), Some(99));
        assert_eq!(life_of(1, &spec(0.5, 0.3), g), Some(1));
        assert_eq!(life_of(100, &spec(2.0, 2.0), g), None);
        assert_eq!(life_of(0, &spec(2.0, 2.0), g), None);
        assert_eq!(life_of(10, &spec(1.5, 1.5), GlobalScale { hp: 2.0, damage: 1.0, speed: 1.0 }), Some(30));
        let mut exact: SizeSpec = spec(1.5, 1.5);
        exact.overrides.hp = Some(7);
        assert_eq!(life_of(18, &exact, g), Some(7));
        assert_eq!(life_of(150, &exact, g), Some(7));
    }

    #[test]
    fn damage_rounds_never_drops_below_one_stacks_and_takes_an_exact_override() {
        let g: GlobalScale = GlobalScale::default();
        assert_eq!(damage_of(2, &spec(1.5, 1.25), g), Some(3));
        assert_eq!(damage_of(1, &spec(0.5, 0.3), g), Some(1));
        assert_eq!(damage_of(0, &spec(1.5, 2.0), g), None);
        assert_eq!(damage_of(4, &spec(1.5, 1.5), GlobalScale { hp: 1.0, damage: 0.5, speed: 1.0 }), Some(3));
        let mut exact: SizeSpec = spec(1.5, 1.25);
        exact.overrides.damage = Some(9);
        assert_eq!(damage_of(2, &exact, g), Some(9));
        assert_eq!(damage_of(0, &exact, g), Some(9));
    }

    #[test]
    fn intervals_round_keep_five_frames_and_leave_disabled_ones() {
        assert_eq!(interval_of(15.0, 0.2), 5.0);
        assert_eq!(interval_of(60.0, 1.5), 90.0);
        assert_eq!(interval_of(15.0, 1.1), 17.0);
        assert_eq!(interval_of(0.0, 2.0), 0.0);
        assert_eq!(interval_of(-1.0, 2.0), -1.0);
    }

    #[test]
    fn speeds_split_movement_from_turning_and_stack_with_the_global_speed() {
        let mut s: SizeSpec = spec(1.5, 0.8);
        s.turn_speed_mult = 0.5;
        let g: GlobalScale = GlobalScale { hp: 1.0, damage: 1.0, speed: 2.0 };
        assert_eq!(speed_of("WalkSpeed", 3.0, &s, g), Some(3.0 * 0.8 * 2.0));
        assert_eq!(speed_of("WalkRotateSpeed", 240.0, &s, g), Some(120.0));
        assert_eq!(speed_of("WalkSpeedApproachRatio", 0.1, &s, g), None);
    }

    #[test]
    fn a_synthetic_pack_clones_every_lever_under_the_clone_name() {
        let base: Vec<Entry> = pack("Capsule", 18);
        let mut s: SizeSpec = spec(1.5, 2.0);
        s.overrides.color_frame = Some(3.0);
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &s, GlobalScale::default()).unwrap();
        assert_eq!(&out[..base.len()], &base[..]);
        for e in &out[base.len()..] {
            assert!(e.name.contains(CLASS), "{}", e.name);
        }
        let model: String = format!("Component/ModelInfo/{CLASS}.engine__component__ModelInfo.bgyml");
        assert_eq!(reference(&out, MODEL_KEY), Some(format!("?{model}")));
        let m: Byml = read(&out, &model);
        near(m.root.get("DebugModelScale").and_then(|v| v.get("Y")), 3.0);
        near(m.root.get("ModelVariationAnims").and_then(Node::as_arr).and_then(|a| a[0].get("Frame")), 3.0);
        assert_eq!(reference(&out, PHYSICS_KEY), Some(format!("?{}", physics_file(CLASS))));
        let body: Byml = read(&out, &format!("{SHAPE_DIR}{CLASS}_Body{SHAPE_EXT}"));
        near(body.root.get("Capsule").and_then(Node::as_arr).and_then(|a| a[0].get("Radius")), 0.75);
        let life: String = format!("Component/LifeParam/{CLASS}.game__component__LifeParam.bgyml");
        assert_eq!(reference(&out, LIFE_KEY), Some(format!("?{life}")));
        let lp: String = format!("Life/LifeParameters/{CLASS}.game__life__LifeParameters.bgyml");
        assert_eq!(read(&out, &life).root.get("LifeParameters").and_then(Node::as_str), Some(work(&lp).as_str()));
        assert_eq!(read(&out, &life).root.get("$parent").and_then(Node::as_str), Some(work(LIFE_UP).as_str()));
        assert_eq!(read(&out, &lp).root.get("MaxLife"), Some(&Node::I32(36)));
        let table: String = format!("GameParameter/GameParameterTable/{CLASS}.engine__actor__GameParameterTable.bgyml");
        assert_eq!(reference(&out, TABLE_KEY), Some(format!("?{table}")));
        let attack: String = format!("GameBalance/AttackParam/{CLASS}.game__gamebalance__AttackParam.bgyml");
        let moves: String = format!("BSA/MovementParam/{CLASS}.game__bsa__MovementParam.bgyml");
        let t: Byml = read(&out, &table);
        assert_eq!(t.root.get("Components").and_then(|c| c.get(ATTACK_COMP)).and_then(Node::as_str), Some(format!("?{attack}").as_str()));
        assert_eq!(t.root.get("Components").and_then(|c| c.get(MOVE_COMP)).and_then(Node::as_str), Some(format!("?{moves}").as_str()));
        assert_eq!(read(&out, &attack).root.get("BaseAttackPower"), Some(&Node::I32(4)));
        let mv: Byml = read(&out, &moves);
        near(mv.root.get("WalkSpeed"), 6.0);
        near(mv.root.get("WalkRotateSpeed"), 480.0);
        near(mv.root.get("WalkSpeedApproachRatio"), 0.1);
        let interval: String = format!("GameBalance/AttackInterval/{CLASS}.game__gamebalance__AttackInterval.bgyml");
        let gbc: String = format!("Component/GameBalanceClientParam/{CLASS}.game__component__GameBalanceClientParam.bgyml");
        assert_eq!(reference(&out, BALANCE_KEY), Some(format!("?{gbc}")));
        assert_eq!(read(&out, &gbc).root.get(INTERVAL_KEY).and_then(Node::as_str), Some(work(&interval).as_str()));
        let iv: Byml = read(&out, &interval);
        near(iv.root.get("ShortIntervalMin"), 30.0);
        near(iv.root.get("ShortIntervalMax"), 120.0);
        near(iv.root.get("LongIntervalMin"), 8.0);
        let shared: &Entry = out.iter().find(|e| e.name == INTERVAL).unwrap();
        assert_eq!(shared.data, base.iter().find(|e| e.name == INTERVAL).unwrap().data);
        let sense: String = format!("Component/PerceptionReceiverParam/{CLASS}.game__component__PerceptionReceiverParam.bgyml");
        assert_eq!(reference(&out, SENSE_KEY), Some(format!("?{sense}")));
        let sight: Byml = read(&out, &sense);
        near(sight.root.get(SIGHT).and_then(|v| v.get("DiscoverHorizontalRange")), 100.0);
        near(sight.root.get(SIGHT).and_then(|v| v.get("DiscoverAngle")), -1.0);
        assert_eq!(read(&out, &pk::actor_file(CLASS)).root.get("$parent").and_then(Node::as_str), Some(work(&pk::actor_file(KIND)).as_str()));
    }

    #[test]
    fn a_shared_interval_is_never_edited_in_place_and_a_small_clone_keeps_five_frames() {
        let base: Vec<Entry> = pack("Sphere", 18);
        let mut s: SizeSpec = spec(0.5, 0.1);
        s.actor = "Enemy_C_XS_A".to_string();
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &s, GlobalScale::default()).unwrap();
        let iv: Byml = read(&out, "GameBalance/AttackInterval/Enemy_C_XS_A.game__gamebalance__AttackInterval.bgyml");
        near(iv.root.get("ShortIntervalMin"), 5.0);
        near(iv.root.get("ShortIntervalMax"), 6.0);
        assert_eq!(read(&out, "Life/LifeParameters/Enemy_C_XS_A.game__life__LifeParameters.bgyml").root.get("MaxLife"), Some(&Node::I32(2)));
        for b in &base {
            assert_eq!(out.iter().filter(|e| e.name == b.name).count(), 1, "{}", b.name);
            assert_eq!(out.iter().find(|e| e.name == b.name).unwrap().data, b.data, "{}", b.name);
        }
    }

    #[test]
    fn scripted_life_is_left_to_the_base_file() {
        let base: Vec<Entry> = pack("Capsule", 150);
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &spec(1.5, 2.0), GlobalScale::default()).unwrap();
        assert_eq!(reference(&out, LIFE_KEY), None);
        assert!(!out.iter().any(|e| e.name.starts_with("Life/LifeParameters/Enemy_C_")));
    }

    #[test]
    fn an_unknown_phive_shape_or_a_missing_physics_file_refuses_the_whole_clone() {
        let mesh: Vec<Entry> = pack("Mesh", 18);
        assert!(clone_pack_entries(&mesh, KIND, &spec(1.5, 1.5), GlobalScale::default()).unwrap_err().to_string().contains("Mesh"));
        let gone: Vec<Entry> = pack("Capsule", 18).into_iter().filter(|e| e.name != physics_file(KIND)).collect();
        assert!(clone_pack_entries(&gone, KIND, &spec(1.5, 1.5), GlobalScale::default()).is_err());
    }

    #[test]
    fn a_colour_override_without_an_animation_or_an_existing_clone_is_refused() {
        let mut base: Vec<Entry> = pack("Capsule", 18);
        base[1].data = bytes(Node::Map(vec![k("FmdbName", Node::Str("A".to_string()))]));
        let plain: Vec<Entry> = clone_pack_entries(&base, KIND, &spec(1.5, 1.5), GlobalScale::default()).unwrap();
        near(read(&plain, &format!("Component/ModelInfo/{CLASS}.engine__component__ModelInfo.bgyml")).root.get("DebugModelScale").and_then(|v| v.get("X")), 1.5);
        let mut s: SizeSpec = spec(1.5, 1.5);
        s.overrides.color_frame = Some(2.0);
        assert!(clone_pack_entries(&base, KIND, &s, GlobalScale::default()).is_err());
        assert!(clone_pack_entries(&plain, KIND, &spec(1.5, 1.5), GlobalScale::default()).is_err());
    }

    const KINDS: &str = include_str!("../../../../data/enemy_kinds.json");

    fn s<T: std::fmt::Display>(e: T) -> String {
        e.to_string()
    }

    fn staged(rf: &mut Romfs, rst: &Rst, kind: &str) -> Res<Made> {
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let one: &[&str] = &[kind];
        match kind {
            "Enemy_C_Anubis" => ce::anubis::stage(rf, &none, rst),
            "Enemy_C_BeamosLongRange" => ce::beamos::stage(rf, &none, rst),
            "Enemy_C_BigOcto" => ce::big_octo::stage(rf, &none, rst, one),
            "Enemy_C_DarkLink" => ce::darklink::stage(rf, &none, rst),
            "Enemy_C_FlareDancer" => ce::flare_dancer::stage(rf, &none, rst),
            "Enemy_C_FloormasterMini" => ce::floormaster_mini::stage(rf, &none, rst),
            "Enemy_C_Gerudo" => ce::gerudo::stage(rf, &none, rst),
            "Enemy_C_GuayFlock" => ce::guay::stage(rf, &none, rst, one),
            "Enemy_C_MiddleBossLizalfos" => ce::middle_boss_lizalfos::stage(rf, &none, rst),
            "Enemy_C_MoblinClub" => ce::moblin_club::stage(rf, &none, rst),
            "Enemy_C_MoblinSpear" => ce::moblin_spear::stage(rf, &none, rst),
            "Enemy_C_SkullKid" => ce::skull_kid::stage(rf, &none, rst),
            "Enemy_C_Wallmaster" => ce::wallmaster::stage(rf, &none, rst),
            k if k.starts_with("Enemy_C_Bubble") => ce::bubble::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Knuckle") => pk::stage_with(rf, &none, rst, one, ce::knuckles::base_of, ce::knuckles::build),
            k if k.starts_with("Enemy_C_Leever") => ce::leevers::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Poe") => ce::poe::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Stalchild") => ce::stalchild::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Tektite") => ce::tektites::stage(rf, &none, rst, one),
            _ => Err(E::Msg(format!("survey: no stager for {kind}"))),
        }
    }

    fn scales(es: &[Entry], actor: &str) -> Result<Vec<f64>, String> {
        let src: String = comp(es, actor, MODEL_KEY).map_err(s)?.ok_or("no model file")?;
        let ys: Vec<Byml> = chain(es, &src).map_err(s)?;
        let old: Option<&Node> = find(&ys, &["DebugModelScale"]);
        Ok(["X", "Y", "Z"].iter().map(|k| old.and_then(|o| o.get(k)).and_then(num).unwrap_or(1.0)).collect())
    }

    fn lens(n: &Node, inside: bool, out: &mut Vec<f64>) {
        match n {
            Node::F32(v) if inside => out.push(*v as f64),
            Node::Map(m) => m.iter().for_each(|(k, v)| lens(v, inside || sh::LENGTHS.contains(&k.as_str()), out)),
            Node::Arr(a) => a.iter().for_each(|v| lens(v, inside, out)),
            _ => {}
        }
    }

    fn shapes(es: &[Entry], actor: &str) -> Result<Vec<Vec<f64>>, String> {
        let ph: String = comp(es, actor, PHYSICS_KEY).map_err(s)?.ok_or("no physics file")?;
        let p: Byml = Byml::parse(&entry(es, &ph).map_err(s)?.data).map_err(s)?;
        let set: String = p.root.get("ControllerSetPath").and_then(Node::as_str).and_then(unwork).ok_or("no controller set")?;
        let y: Byml = sh::controller_set(es, actor, &set).map_err(s)?;
        let list: &[Node] = y.root.get("ShapeNamePathAry").and_then(Node::as_arr).ok_or("no shape list")?;
        let mut out: Vec<Vec<f64>> = Vec::new();
        for row in list {
            let at: String = row.get("FilePath").and_then(Node::as_str).and_then(unwork).ok_or("bad shape path")?;
            let y: Byml = sh::flat_shape(es, &entry(es, &at).map_err(s)?.data).map_err(s)?;
            let mut v: Vec<f64> = Vec::new();
            lens(&y.root, false, &mut v);
            out.push(v);
        }
        Ok(out)
    }

    fn life_at(es: &[Entry], actor: &str) -> Result<Option<i32>, String> {
        let Some(src) = comp(es, actor, LIFE_KEY).map_err(s)? else { return Ok(None) };
        let ys: Vec<Byml> = chain(es, &src).map_err(s)?;
        let Some(lp) = find(&ys, &["LifeParameters"]).and_then(Node::as_str).and_then(unwork) else { return Ok(None) };
        let ls: Vec<Byml> = chain(es, &lp).map_err(s)?;
        Ok(match find(&ls, &["MaxLife"]) {
            Some(Node::I32(v)) => Some(*v),
            _ => None,
        })
    }

    fn table_file(es: &[Entry], actor: &str, key: &str) -> Result<Option<Vec<Byml>>, String> {
        let Some(t) = comp(es, actor, TABLE_KEY).map_err(s)? else { return Ok(None) };
        let Some(f) = comp(es, &t, key).map_err(s)? else { return Ok(None) };
        chain(es, &f).map(Some).map_err(s)
    }

    fn numbers(ys: &[Byml], at: &[&str], pick: fn(&str) -> bool) -> Vec<(String, f64, bool)> {
        let mut out: Vec<(String, f64, bool)> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for y in ys {
            let Some(Node::Map(m)) = at.iter().try_fold(&y.root, |n, k| n.get(k)) else { continue };
            for (k, v) in m.iter() {
                if !pick(k) || seen.contains(k) {
                    continue;
                }
                seen.push(k.clone());
                if let Some(x) = num(v) {
                    out.push((k.clone(), x, matches!(v, Node::I32(_) | Node::U32(_))));
                }
            }
        }
        out
    }

    fn interval_at(es: &[Entry], actor: &str) -> Result<Vec<(String, f64, bool)>, String> {
        let Some(g) = comp(es, actor, BALANCE_KEY).map_err(s)? else { return Ok(Vec::new()) };
        let gs: Vec<Byml> = chain(es, &g).map_err(s)?;
        let Some(iv) = find(&gs, &[INTERVAL_KEY]).and_then(Node::as_str).and_then(unwork) else { return Ok(Vec::new()) };
        Ok(numbers(&chain(es, &iv).map_err(s)?, &[], |k| k.contains("Interval")))
    }

    fn sight_at(es: &[Entry], actor: &str) -> Result<Vec<(String, f64, bool)>, String> {
        let Some(src) = comp(es, actor, SENSE_KEY).map_err(s)? else { return Ok(Vec::new()) };
        Ok(numbers(&chain(es, &src).map_err(s)?, &[SIGHT], |_| true))
    }

    fn same(what: &str, got: &[(String, f64, bool)], want: &[(String, f64, bool)], f: &dyn Fn(&str, f64) -> f64) -> Result<(), String> {
        for (k, b, int) in want {
            let e: f64 = f(k, *b);
            let g: f64 = got.iter().find(|x| &x.0 == k).map(|x| x.1).ok_or(format!("{what} {k} is missing"))?;
            let tol: f64 = if *int { 0.51 } else { e.abs() * 1e-4 + 1e-4 };
            if (g - e).abs() > tol {
                return Err(format!("{what} {k} is {g}, want {e}"));
            }
        }
        Ok(())
    }

    fn added<'a>(base: &[Entry], es: &'a [Entry]) -> Vec<&'a Entry> {
        es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)).collect()
    }

    fn check(base: &[Entry], es: &[Entry], kind: &str, spec: &SizeSpec) -> Result<(), String> {
        let g: GlobalScale = GlobalScale::default();
        let (ba, ca): (String, String) = (pk::actor_file(kind), pk::actor_file(&spec.actor));
        for b in base {
            let hits: Vec<&Entry> = es.iter().filter(|e| e.name == b.name).collect();
            if hits.len() != 1 || hits[0].data != b.data {
                return Err(format!("the base entry {} changed", b.name));
            }
        }
        let new: Vec<&Entry> = added(base, es);
        if new.is_empty() {
            return Err("the clone added no files".to_string());
        }
        for (i, e) in new.iter().enumerate() {
            if new.iter().take(i).any(|o| o.name == e.name) {
                return Err(format!("{} is written twice", e.name));
            }
        }
        let (bs, cs): (Vec<f64>, Vec<f64>) = (scales(base, &ba)?, scales(es, &ca)?);
        for (b, c) in bs.iter().zip(&cs) {
            if (c - b * spec.scale).abs() > 1e-4 * (b * spec.scale).abs() + 1e-5 {
                return Err(format!("DebugModelScale is {cs:?}, base {bs:?}"));
            }
        }
        let (bp, cp): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (shapes(base, &ba)?, shapes(es, &ca)?);
        if bp.len() != cp.len() || bp.iter().zip(&cp).any(|(b, c)| b.len() != c.len()) {
            return Err("the shape list changed shape".to_string());
        }
        for (b, c) in bp.iter().flatten().zip(cp.iter().flatten()) {
            let w: f64 = b * spec.scale;
            if (c - w).abs() > w.abs() * 1e-4 + 1e-5 {
                return Err(format!("a shape length is {c}, want {w}"));
            }
        }
        if let Some(b) = life_at(base, &ba)? {
            let w: i32 = life_of(b, spec, g).unwrap_or(b);
            if life_at(es, &ca)? != Some(w) {
                return Err(format!("MaxLife is {:?}, want {w}", life_at(es, &ca)?));
            }
        }
        if let Some(bys) = table_file(base, &ba, ATTACK_COMP)? {
            if let Some(Node::I32(b)) = find(&bys, &["BaseAttackPower"]) {
                let w: i32 = damage_of(*b, spec, g).unwrap_or(*b);
                let cys: Vec<Byml> = table_file(es, &ca, ATTACK_COMP)?.ok_or("the attack file is gone")?;
                if find(&cys, &["BaseAttackPower"]) != Some(&Node::I32(w)) {
                    return Err(format!("BaseAttackPower is {:?}, want {w}", find(&cys, &["BaseAttackPower"])));
                }
            }
        }
        if let Some(bys) = table_file(base, &ba, MOVE_COMP)? {
            let cys: Vec<Byml> = table_file(es, &ca, MOVE_COMP)?.ok_or("the movement file is gone")?;
            let speed = |k: &str, v: f64| speed_of(k, v, spec, g).unwrap_or(v);
            same("MovementParam", &numbers(&cys, &[], |k| k.ends_with("Speed")), &numbers(&bys, &[], |k| k.ends_with("Speed")), &speed)?;
        }
        let gap = |_: &str, v: f64| interval_of(v, spec.attack_interval_mult);
        same("AttackInterval", &interval_at(es, &ca)?, &interval_at(base, &ba)?, &gap)?;
        let sight = |k: &str, v: f64| if SIGHT_RANGES.contains(&k) && v > 0.0 { v * spec.sight_mult } else { v };
        let bsight: Vec<(String, f64, bool)> = sight_at(base, &ba)?;
        same("SightParam", &sight_at(es, &ca)?, &bsight, &sight)?;
        if bsight.iter().any(|x| SIGHT_RANGES.contains(&x.0.as_str()) && x.1 > 0.0) {
            let own: String = comp(es, &ca, SENSE_KEY).map_err(s)?.ok_or("no sense file")?;
            let y: Byml = Byml::parse(&entry(es, &own).map_err(s)?.data).map_err(s)?;
            let mine: Vec<(String, f64, bool)> = numbers(&[y], &[SIGHT], |_| true);
            if let Some(k) = bsight.iter().find(|b| !mine.iter().any(|m| m.0 == b.0)) {
                return Err(format!("the clone SightParam map drops {}", k.0));
            }
        }
        Ok(())
    }

    fn packed(rf: &mut Romfs, m: &Made, rst: &Rst, base: &[Entry], kind: &str, spec: &SizeSpec) -> Result<(), String> {
        let path: String = pk::pack_of(&spec.actor);
        let o: &crate::staging::Out = m.outs.iter().find(|o| o.path == path).ok_or("no pack out")?;
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).map_err(s)?).map_err(s)?;
        check(base, &es, kind, spec)?;
        for e in added(base, &es) {
            let got: u32 = m.sizes.iter().find(|x| x.0 == e.name).map(|x| x.1).ok_or(format!("{} has no size entry", e.name))?;
            let up: Option<String> = Byml::parse(&e.data).ok().and_then(|y| y.root.get("$parent").and_then(Node::as_str).and_then(unwork));
            let parent: u32 = match up {
                Some(p) => rst.get(&p).or_else(|| m.sizes.iter().find(|x| x.0 == p).map(|x| x.1)).ok_or(format!("the parent {p} has no size entry"))?,
                None => 0,
            };
            if (got as usize) < e.data.len() + parent as usize {
                return Err(format!("{} is sized {got}, below {} + {parent}", e.name, e.data.len()));
            }
        }
        if !m.sizes.iter().any(|x| x.0 == path) {
            return Err("the pack has no size entry".to_string());
        }
        for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).map_err(|x| format!("{}: {x}", e.name))?;
            let bad: Vec<String> = crate::ainb::audit(&a);
            if !bad.is_empty() {
                return Err(format!("{} audit: {}", e.name, bad.join(", ")));
            }
        }
        Ok(())
    }

    #[test]
    #[ignore]
    fn survey() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            eprintln!("skipped, no RomFS dump (set OOTRR_ROMFS)");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let t: &SizeTable = table().unwrap();
        let kinds: J = js::parse(KINDS).unwrap();
        let placeable: Vec<String> = kinds.as_obj().unwrap().iter().filter(|(_, v)| ["can_be_randomly_placed", "can_be_hand_placed"].iter().any(|f| v.get(f).and_then(J::as_bool) == Some(true))).map(|(k, _)| k.clone()).collect();
        assert_eq!(placeable.len(), 79);
        let all: Vec<String> = t.kinds.keys().cloned().collect();
        assert_eq!(all.len(), 79);
        for k in &placeable {
            assert!(all.contains(k), "{k} is placeable but has no size row");
        }
        let (mut good_kinds, mut tried, mut good): (usize, usize, usize) = (0, 0, 0);
        let mut rejects: Vec<String> = Vec::new();
        for kind in &all {
            let mut files: Map<String, Vec<u8>> = Map::new();
            if kind.starts_with("Enemy_C_") {
                let m: Made = match staged(&mut rf, &rst, kind) {
                    Ok(m) => m,
                    Err(e) => {
                        rejects.push(format!("{kind}: staging failed: {e}"));
                        continue;
                    }
                };
                pk::sized(&mut rf, &mut rst, &m).unwrap();
                files.extend(m.outs.into_iter().map(|o| (o.path, o.z)));
            }
            let have = |p: &str| files.get(p).cloned();
            let bz: Vec<u8> = have(&pk::pack_of(kind)).unwrap_or_else(|| rf.read(&pk::pack_of(kind)).unwrap());
            let base: Vec<Entry> = sarc::parse(&rf.zs.decompress(&bz).unwrap()).unwrap();
            let mut ok: Vec<&SizeSpec> = Vec::new();
            let before: usize = rejects.len();
            for tier in t.tiers(kind).into_iter().filter(|x| *x != Tier::M) {
                let spec: &SizeSpec = t.spec(kind, tier).unwrap();
                tried += 1;
                match clone_pack_entries(&base, kind, spec, GlobalScale::default()).map_err(s).and_then(|es| check(&base, &es, kind, spec)) {
                    Ok(()) => ok.push(spec),
                    Err(e) => rejects.push(format!("{kind} {}: {e}", tier.key())),
                }
            }
            if !ok.is_empty() {
                let reqs: Vec<(&str, &SizeSpec)> = ok.iter().map(|x| (kind.as_str(), *x)).collect();
                match build_clones(&mut rf, &have, &rst, &reqs, GlobalScale::default()) {
                    Ok(m) => {
                        for x in &ok {
                            match packed(&mut rf, &m, &rst, &base, kind, x) {
                                Ok(()) => good += 1,
                                Err(e) => rejects.push(format!("{} packed: {e}", x.actor)),
                            }
                        }
                    }
                    Err(e) => rejects.push(format!("{kind}: build_clones failed: {e}")),
                }
            }
            if rejects.len() == before {
                good_kinds += 1;
            }
        }
        println!("survey: {good_kinds}/{} kinds clean, {good}/{tried} clones passed", all.len());
        for r in &rejects {
            println!("REJECT {r}");
        }
        assert!(rejects.is_empty(), "{} rejects", rejects.len());
    }

    #[test]
    fn clone_file_names_swap_only_the_stem() {
        assert_eq!(file_for(INTERVAL, CLASS).unwrap(), "GameBalance/AttackInterval/Enemy_C_XL_A.game__gamebalance__AttackInterval.bgyml");
        assert!(file_for("NoFolder.bgyml", CLASS).is_err());
        assert!(file_for("Dir/NoExt", CLASS).is_err());
    }
}
