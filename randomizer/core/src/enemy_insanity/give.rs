use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, fresh};
use crate::enemy_rando::data::{Data as Ed, Placement as Pl, Scope as Sc, Source as Sr};
use crate::difficulty::extras::{files, EXT};
use crate::difficulty::gates::id_for;
use crate::difficulty::surprises::DROP_TABLE_KEY;
use crate::enemy_insanity::apply::kept;
use crate::enemy_insanity::check::flag;
use crate::enemy_insanity::credit::Item;
use crate::error::{Error as E, Res};
use crate::pickup_persist::Extra;
use crate::placement::hash_of;
use crate::pot_slice::twin::logic::{self, Member, ACTOR, BOOL, CREATE, DEAD, DRIVE, FLAG, NAME, SET, STR};
use crate::pot_slice::twin::place::{before, claim, claimed, extend, group, ids, Claim, FIXED, MOTION, PLAIN, PRESENCE, ROOM};
use crate::pot_slice::twin::steer::file_of;
use crate::romfs::Romfs;
use crate::slice::edit::Edited;
use crate::slice::silver_rooms::{mark_read, out_word};
use crate::staging::Out;

pub const BASE: &str = "Gimmick_EnemyItem";
pub const SEED: &str = "ootrr enemy item";
pub const LIFT: f32 = 0.5;
pub const TELL: &str = "Animal_Butterfly";
pub const TELL_LIFT: f32 = 1.0;
pub const SALT: u64 = 0x454e_4d00_0000_0000;
pub const CHUNK: usize = 16;
pub const REDEAD_DEATH: &str = "System/CombinationDataTableData/Redead_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const REDEAD_DELAY: f32 = 150.0;
pub const DELAY_KEY: &str = "DelayFinalDeathProceduresFrames";
pub const HOLD_KEY: &str = "IsDelayFinalDeathProcedures";
pub const WAIT_KEY: &str = "IsWaitForSignal";
pub const NO_DROP: &str = "None";
const STATIC: &str = "_Static";
const DYNAMIC: &str = "_Dynamic";
const TITLE_AT: usize = 0x08;

pub fn stem(path: &str) -> &str {
    path.strip_prefix("Logic/").and_then(|s| s.strip_suffix(".ainb")).unwrap_or(path)
}

pub fn title(a: &Ainb) -> Option<&str> {
    let b: [u8; 4] = a.hdr.get(TITLE_AT..TITLE_AT + 4)?.try_into().ok()?;
    a.pool.get(u32::from_le_bytes(b))
}

fn retitle(a: &mut Ainb, path: &str) {
    let o: u32 = a.pool.add(stem(path));
    a.hdr[TITLE_AT..TITLE_AT + 4].copy_from_slice(&o.to_le_bytes());
}

pub fn names(tag: u16) -> (String, String) {
    let n: String = format!("{BASE}_{tag:04x}");
    (format!("Logic/Module/{BASE}/{n}.logic.module.ain"), format!("Logic/{n}.logic.module.ainb"))
}

pub fn pick_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ SALT)
}

pub fn tell_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ SALT ^ 1)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub loc: String,
    pub hash: u64,
    pub pick: u64,
    pub file: String,
    pub actor: String,
    pub at: [f32; 3],
    pub flag: String,
    pub owned: bool,
    pub moved: bool,
    pub tell: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub from: String,
    pub path: String,
    pub adds: Vec<Member>,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub spots: Vec<Spot>,
    pub graphs: Vec<(String, Vec<u8>)>,
    pub copies: Vec<Copy>,
}

impl Plan {
    pub fn picks(&self) -> Vec<u64> {
        let v: BS<u64> = self.spots.iter().map(|s| s.pick).collect();
        v.into_iter().collect()
    }

    pub fn flags(&self) -> Vec<String> {
        let v: BS<&str> = self.spots.iter().map(|s| s.flag.as_str()).collect();
        v.into_iter().map(|s| s.to_string()).collect()
    }

    pub fn maps(&self) -> BM<String, usize> {
        let mut m: BM<String, usize> = BM::new();
        for s in &self.spots {
            *m.entry(s.file.clone()).or_insert(0) += 1;
        }
        m
    }

    pub fn tell_maps(&self) -> BS<String> {
        self.spots.iter().filter(|s| s.tell).map(|s| s.file.clone()).collect()
    }

    pub fn note(&self) -> Option<String> {
        if self.spots.is_empty() {
            return None;
        }
        let owned: usize = self.spots.iter().filter(|s| s.owned).count();
        let moved: usize = self.spots.iter().filter(|s| s.moved).count();
        let tells: usize = self.spots.iter().filter(|s| s.tell).count();
        Some(format!(
            "Enemy items: {} enemies in {} map files hold an item that appears at their spot when they die, in place of their own drop ({} through a copy of their room's own logic in {} graphs, {} through {} new logic groups, {} of those moved from the map's dynamic file to its static one). {} carry a visual tell while their item is not taken.",
            self.spots.len(),
            self.maps().len(),
            owned,
            self.copies.len(),
            self.spots.len() - owned,
            self.graphs.len(),
            moved,
            tells
        ))
    }
}

pub fn members<'a>(ed: &'a Ed, loc: &str) -> Vec<&'a Pl> {
    let found: Vec<&Pl> = ed.placements.iter().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.hash.is_some() && p.drop.as_deref() == Some(loc)).collect();
    kept(ed, found)
}

fn in_file(id: &str, f: &str) -> bool {
    match id.split_once('/') {
        None => true,
        Some((_, stem)) => f.rsplit('/').next().and_then(|n| n.strip_suffix(EXT)) == Some(stem),
    }
}

pub fn static_of(f: &str) -> Option<String> {
    let stem: &str = f.strip_suffix(EXT)?;
    if stem.ends_with(STATIC) {
        return Some(f.to_string());
    }
    stem.strip_suffix(DYNAMIC).map(|s| format!("{s}{STATIC}{EXT}"))
}

struct Files<'a> {
    all: Vec<String>,
    edits: &'a mut Vec<Edited>,
    open: BM<String, (Byml, Vec<u8>)>,
    dirty: BS<String>,
}

impl Files<'_> {
    fn get(&mut self, rf: &mut Romfs, f: &str) -> Res<&mut (Byml, Vec<u8>)> {
        if !self.open.contains_key(f) {
            let raw: Vec<u8> = match self.edits.iter().find(|e| e.file == f) {
                Some(e) => e.bytes.clone(),
                None => rf.read_zs(f)?,
            };
            self.open.insert(f.to_string(), (Byml::parse(&raw)?, raw));
        }
        self.open.get_mut(f).ok_or(E::Format("enemy items: a map file vanished"))
    }

    fn holds(&mut self, rf: &mut Romfs, f: &str, h: u64) -> Res<bool> {
        Ok(actors(&self.get(rf, f)?.0).iter().any(|a| hash_of(a) == Some(h)))
    }

    fn home(&mut self, rf: &mut Romfs, p: &Pl, h: u64) -> Res<String> {
        let dir: String = format!("Banc/{}/", p.map);
        let cands: Vec<String> = self.all.iter().filter(|f| f.starts_with(&dir) && f.ends_with(EXT) && in_file(&p.id, f) && static_of(f).is_some()).cloned().collect();
        let mut hits: Vec<String> = Vec::new();
        for f in cands {
            if self.holds(rf, &f, h)? {
                hits.push(f);
            }
        }
        match hits.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(E::Msg(format!("enemy items: {} ({h:016x}) is in {} map files of {dir}, wanted one", p.id, hits.len()))),
        }
    }

    fn write(self) -> Res<()> {
        for f in &self.dirty {
            let (y, raw): &(Byml, Vec<u8>) = self.open.get(f).ok_or(E::Format("enemy items: an edited map file vanished"))?;
            let bytes: Vec<u8> = y.write()?;
            match self.edits.iter_mut().find(|e| e.file == *f) {
                Some(e) => e.bytes = bytes,
                None => self.edits.push(Edited { file: f.clone(), old_len: raw.len(), bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }),
            }
        }
        Ok(())
    }
}

fn actors(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
}

fn list(y: &mut Byml) -> Res<&mut Vec<Node>> {
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("enemy items: a map file has no actor list"))
}

fn tag_of(seed: &str, tags: &mut BS<u16>) -> u16 {
    let mut tag: u16 = (crate::murmur::murmur3_32(seed.as_bytes(), 0) & 0xffff) as u16;
    while !tags.insert(tag) {
        tag = tag.wrapping_add(1);
    }
    tag
}

fn tell_actor(kind: &str, h: u64, at: [f32; 3], room: Option<Node>, flag: &str) -> Node {
    let mut t: Node = actor(kind, h, at, [0.0; 3]);
    if let Some(r) = room {
        let mut dy: Node = Node::Map(Vec::new());
        dy.set(ROOM, r);
        t.set("Dynamic", dy);
    }
    t.set(PRESENCE, before(flag));
    t
}

fn pickup(item: &str, h: u64, at: [f32; 3], room: Option<Node>, flag: &str) -> Node {
    let mut p: Node = actor(item, h, at, [0.0; 3]);
    let mut dy: Node = Node::Map(Vec::new());
    if let Some(r) = room {
        dy.set(ROOM, r);
    }
    if !FIXED.contains(&item) {
        dy.set(MOTION, Node::I32(PLAIN));
    }
    if dy != Node::Map(Vec::new()) {
        p.set("Dynamic", dy);
    }
    p.set(PRESENCE, before(flag));
    p
}

pub fn no_drop(n: &mut Node) -> bool {
    let want: Node = Node::Str(NO_DROP.to_string());
    if n.get("Dynamic").and_then(|d| d.get(DROP_TABLE_KEY)) == Some(&want) {
        return false;
    }
    let mut dy: Node = match n.get("Dynamic") {
        Some(d @ Node::Map(_)) => d.clone(),
        _ => Node::Map(Vec::new()),
    };
    dy.set(DROP_TABLE_KEY, want);
    n.set("Dynamic", dy)
}

struct Job<'a> {
    item: &'a Item,
    p: &'a Pl,
    h: u64,
}

pub fn apply(rf: &mut Romfs, items: &[Item], edits: &mut Vec<Edited>, extra: &Extra) -> Res<Plan> {
    if items.is_empty() {
        return Ok(Plan::default());
    }
    apply_with(rf, crate::enemy_rando::data::data()?, items, edits, extra)
}

pub fn apply_with(rf: &mut Romfs, ed: &Ed, items: &[Item], edits: &mut Vec<Edited>, extra: &Extra) -> Res<Plan> {
    let mut out: Plan = Plan::default();
    if items.is_empty() {
        return Ok(out);
    }
    let mut probe: Romfs = rf.again()?;
    let info: Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO)?;
    let mut jobs: Vec<Job> = Vec::new();
    for it in items {
        if crate::pickup_persist::check_swaps_with(&mut probe, &[it.actor.as_str()], extra).is_err() {
            return Err(E::Msg(format!("enemy items: {} holds {} ({}), whose pickup is not saved once taken, so it cannot stand at an enemy", it.loc, it.item, it.actor)));
        }
        let ms: Vec<&Pl> = members(ed, &it.loc);
        if ms.is_empty() {
            return Err(E::Msg(format!("enemy items: {} is named by no vanilla enemy placement", it.loc)));
        }
        for p in ms {
            let h: u64 = p.hash.ok_or_else(|| E::Msg(format!("enemy items: {} has no hash", p.id)))?;
            jobs.push(Job { item: it, p, h });
        }
    }
    let mut fs: Files = Files { all: files(rf)?, edits, open: BM::new(), dirty: BS::new() };
    let mut steered: BM<(String, u64), (String, bool, Vec<(String, Spot)>)> = BM::new();
    let mut here: BM<String, Vec<(String, Spot)>> = BM::new();
    for j in &jobs {
        let home: String = fs.home(rf, j.p, j.h)?;
        let stat: String = static_of(&home).ok_or_else(|| E::Msg(format!("enemy items: {home} is not a map file")))?;
        if !fs.all.contains(&stat) {
            return Err(E::Msg(format!("enemy items: {} stands in {home}, which has no {stat}", j.p.id)));
        }
        let owned: bool = claimed(&fs.get(rf, &stat)?.0, j.h);
        let moved: bool = home != stat && !owned;
        if moved && j.p.id.contains('/') {
            return Err(E::Msg(format!("enemy items: {} would move out of the file its id names", j.p.id)));
        }
        let (node, quiet): (Node, bool) = {
            let y: &mut Byml = &mut fs.get(rf, &home)?.0;
            let l: &mut Vec<Node> = list(y)?;
            let k: usize = l.iter().position(|a| hash_of(a) == Some(j.h)).ok_or_else(|| E::Msg(format!("enemy items: {} left {home}", j.p.id)))?;
            let quiet: bool = no_drop(&mut l[k]);
            if moved {
                (l.remove(k), quiet)
            } else {
                (l[k].clone(), quiet)
            }
        };
        if moved || quiet {
            fs.dirty.insert(home.clone());
        }
        if moved {
            list(&mut fs.get(rf, &stat)?.0)?.push(node.clone());
        }
        let kind: String = node.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let room: Option<Node> = node.get("Dynamic").and_then(|d| d.get(ROOM)).cloned();
        let in_room: bool = room.is_some();
        let ph: u64 = pick_hash(j.h);
        let fl: String = flag(j.h);
        let spot: [f64; 3] = j.p.item_spot.ok_or_else(|| E::Msg(format!("enemy items: {} has no item spot", j.p.id)))?;
        let lift: f32 = if extra.has(&j.item.actor) { crate::pickup_pack::lift::for_pack(&info, &j.item.actor).unwrap_or(0.0) } else { 0.0 };
        let at: [f32; 3] = [spot[0] as f32, spot[1] as f32 + LIFT + lift, spot[2] as f32];
        let tell_at: [f32; 3] = [at[0], spot[1] as f32 + TELL_LIFT, at[2]];
        let tell: bool = true;
        {
            let (y, raw): &mut (Byml, Vec<u8>) = fs.get(rf, &stat)?;
            for n in [ph, tell_hash(j.h)] {
                if raw.windows(8).any(|w| w == n.to_le_bytes()) || actors(y).iter().any(|a| hash_of(a) == Some(n)) {
                    return Err(E::Msg(format!("enemy items: the hash {n:016x} made for {} is already used in {stat}", j.p.id)));
                }
            }
            let l: &mut Vec<Node> = list(y)?;
            l.push(pickup(&j.item.actor, ph, at, room.clone(), &fl));
            l.push(tell_actor(TELL, tell_hash(j.h), tell_at, room, &fl));
        }
        fs.dirty.insert(stat.clone());
        let s: Spot = Spot { loc: j.item.loc.clone(), hash: j.h, pick: ph, file: stat.clone(), actor: j.item.actor.clone(), at, flag: fl, owned, moved, tell };
        if owned {
            let c: Claim = claim(&fs.get(rf, &stat)?.0, j.h).ok_or_else(|| E::Msg(format!("enemy items: {} is steered by more than one logic group, or not by its own id", j.p.id)))?;
            steered.entry((stat.clone(), c.group)).or_insert_with(|| (c.module.clone(), in_room, Vec::new())).2.push((c.id, s));
        } else {
            here.entry(stat.clone()).or_default().push((kind, s));
        }
    }
    let mut tagged: BS<u16> = BS::new();
    for ((stat, g), (from, in_room, spots)) in steered {
        let y: &mut Byml = &mut fs.get(rf, &stat)?.0;
        let mut taken: Vec<String> = ids(y, g);
        let mut refs: Vec<(String, u64)> = Vec::new();
        let mut adds: Vec<Member> = Vec::new();
        for (id, s) in &spots {
            let pick: String = id_for(&s.actor, &format!("{SEED} {stat} {} pick", s.hash), &taken);
            taken.push(pick.clone());
            refs.push((pick.clone(), s.pick));
            adds.push(Member { id: id.clone(), pick, flag: s.flag.clone() });
        }
        let file: String = file_of(&from).ok_or_else(|| E::Msg(format!("enemy items: {from} is not a graph")))?;
        if in_room {
            let uses: usize = y.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|v| v.as_arr()).map(|gs| gs.iter().filter(|gr| gr.get("Logic").and_then(|v| v.as_str()) == Some(&from)).count()).unwrap_or(0);
            if uses != 1 {
                return Err(E::Msg(format!("enemy items: {from} is referenced by {uses} logic groups in {stat}, cannot edit in place")));
            }
        }
        let (module, path): (String, String) = if in_room {
            (from.clone(), file.clone())
        } else {
            names(tag_of(&format!("{SEED} {stat} steered {g}"), &mut tagged))
        };
        extend(y, g, &from, &module, &refs)?;
        out.copies.push(Copy { from: file, path, adds });
        out.spots.extend(spots.into_iter().map(|s| s.1));
    }
    let mut seen_copies: BS<&str> = BS::new();
    for c in &out.copies {
        if !seen_copies.insert(c.path.as_str()) {
            return Err(E::Msg(format!("enemy items: {} is scheduled for more than one copy", c.path)));
        }
    }
    let mut template: Option<Vec<u8>> = None;
    for (stat, spots) in here {
        for (ci, chunk) in spots.chunks(CHUNK).enumerate() {
            let (y, raw): &mut (Byml, Vec<u8>) = fs.get(rf, &stat)?;
            let mut taken: Vec<String> = Vec::new();
            let mut refs: Vec<(String, u64)> = Vec::new();
            let mut ms: Vec<Member> = Vec::new();
            for (kind, s) in chunk {
                let id: String = id_for(kind, &format!("{SEED} {stat} {} enemy", s.hash), &taken);
                taken.push(id.clone());
                let pick: String = id_for(&s.actor, &format!("{SEED} {stat} {} pick", s.hash), &taken);
                taken.push(pick.clone());
                refs.push((id.clone(), s.hash));
                refs.push((pick.clone(), s.pick));
                ms.push(Member { id, pick, flag: s.flag.clone() });
            }
            let (module, path): (String, String) = names(tag_of(&format!("{SEED} {stat} {ci}"), &mut tagged));
            let gh: u64 = fresh(&[raw.as_slice()], &format!("{SEED} {stat} group {ci}"));
            group(y, gh, &module, &refs)?;
            if template.is_none() {
                template = Some(rf.read(logic::GRAPH)?);
            }
            let t: &[u8] = template.as_deref().ok_or(E::Format("enemy items: no template graph"))?;
            let bytes: Vec<u8> = build_for(t, &ms, &path)?;
            out.graphs.push((path, bytes));
            out.spots.extend(chunk.iter().map(|s| s.1.clone()));
        }
    }
    fs.write()?;
    for path in out.graphs.iter().map(|g| &g.0).chain(out.copies.iter().filter(|c| c.path != c.from).map(|c| &c.path)) {
        if rf.has(path)? {
            return Err(E::Msg(format!("enemy items: the game already ships {path}")));
        }
    }
    Ok(out)
}

fn enemy_node(a: &mut Ainb, id: &str) -> Res<usize> {
    logic::unused(a, id)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let on: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name).idle(BOOL, CREATE, on);
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

fn checked(a: &Ainb, what: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy items: {what} no longer checks out: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("enemy items: {what} does not read back")));
    }
    Ok(out)
}

pub fn build(template: &[u8], ms: &[Member]) -> Res<Vec<u8>> {
    build_with(template, ms, None)
}

pub fn build_for(template: &[u8], ms: &[Member], path: &str) -> Res<Vec<u8>> {
    build_with(template, ms, Some(path))
}

fn build_with(template: &[u8], ms: &[Member], path: Option<&str>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(template)?;
    if let Some(p) = path {
        retitle(&mut a, p);
    }
    for m in ms {
        let at: usize = enemy_node(&mut a, &m.id)?;
        logic::reveal(&mut a, at, m)?;
    }
    checked(&a, "a new logic graph")
}

pub fn dead_of(a: &Ainb, i: usize) -> Option<i16> {
    let n: u32 = a.params.get(i)?.ioe[BOOL][3];
    (0..n).filter_map(|k| i16::try_from(k).ok()).find(|k| out_word(a, i, *k).is_some_and(|w| a.s(w & 0x3fff_ffff) == DEAD))
}

pub fn node_named(a: &Ainb, id: &str) -> Res<usize> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id)).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Msg(format!("enemy items: the room graph has {} nodes named {id}", hits.len()))),
    }
}

fn adopt_one(a: &mut Ainb, m: &Member) -> Res<()> {
    logic::unused(a, &m.pick)?;
    let at: usize = node_named(a, &m.id)?;
    if a.role(at) != QUERY {
        return Err(E::Msg(format!("enemy items: the node {} ({}) is not a query node", m.id, a.el_name(at))));
    }
    let dead: i16 = dead_of(a, at).ok_or_else(|| E::Msg(format!("enemy items: the node {} ({}) has no Dead output", m.id, a.el_name(at))))?;
    mark_read(a, at, dead)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(&m.pick).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {}", m.pick);
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name).linked(BOOL, CREATE, at, dead);
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    let taken: usize = a.add_node(&s)?;
    let fl: Vec<u8> = a.pool.add(&m.flag).to_le_bytes().to_vec();
    let seed2: String = format!("{SEED} {} set", m.pick);
    let mut t: Spec = Spec::node(SET, &seed2).idle(0, "GameDataArrayIndex", (-1i32).to_le_bytes().to_vec()).linked(BOOL, DRIVE, taken, 0).constant(STR, FLAG, fl);
    t.role = QUERY;
    a.add_node(&t)?;
    Ok(())
}

pub fn adopt(owner: &[u8], adds: &[Member]) -> Res<Vec<u8>> {
    adopt_as(owner, adds, None)
}

pub fn adopt_as(owner: &[u8], adds: &[Member], path: Option<&str>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(owner)?;
    if let Some(p) = path {
        retitle(&mut a, p);
    }
    for m in adds {
        adopt_one(&mut a, m)?;
    }
    checked(&a, "a copied room graph")
}

pub fn wired(a: &Ainb) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for i in a.find_els(SET) {
        let Some(f) = a.in_str(i, FLAG).filter(|f| f.starts_with(crate::enemy_insanity::check::FLAG_HEAD)) else { continue };
        let Some(x) = a.find_in(i, BOOL, DRIVE).and_then(|g| a.input(BOOL, g)) else { continue };
        let Ok(p) = usize::try_from(x.src) else { continue };
        let Some(pick) = a.prop_str(p, NAME) else { continue };
        let Some(y) = a.find_in(p, BOOL, CREATE).and_then(|g| a.input(BOOL, g)) else { continue };
        let Some(id) = usize::try_from(y.src).ok().and_then(|e| a.prop_str(e, NAME)) else { continue };
        out.push(Member { id: id.to_string(), pick: pick.to_string(), flag: f.to_string() });
    }
    out
}

fn source(rf: &Romfs, work: &P, outs: &[Out], path: &str) -> Res<Vec<u8>> {
    if let Some(o) = outs.iter().rev().find(|o| o.path == path) {
        return Ok(o.z.clone());
    }
    let local: std::path::PathBuf = path.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    if local.is_file() {
        return Ok(std::fs::read(&local)?);
    }
    rf.read(path)
}

pub fn quick_redead(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let cell: &mut Node = y.root.get_mut("CellList").and_then(|c| c.get_mut("LifeDepleted___Data")).ok_or(E::Format("enemy items: the redead death table has no LifeDepleted cell"))?;
    if !cell.set(DELAY_KEY, Node::F32(REDEAD_DELAY)) || !cell.set(HOLD_KEY, Node::Bool(true)) || !cell.set(WAIT_KEY, Node::Bool(false)) {
        return Err(E::Format("enemy items: the redead LifeDepleted cell is not a map"));
    }
    y.write()
}

fn put_out(outs: &mut Vec<Out>, path: String, old_if_new: usize, z: Vec<u8>) {
    let new: usize = z.len();
    if let Some(o) = outs.iter_mut().rev().find(|o| o.path == path) {
        o.new = new;
        o.z = z;
    } else {
        outs.push(Out { path, old: old_if_new, new, z });
    }
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, plan: &Plan) -> Res<()> {
    for (path, bytes) in &plan.graphs {
        put_out(outs, path.clone(), 0, bytes.clone());
    }
    for c in &plan.copies {
        let raw: Vec<u8> = source(rf, work, outs, &c.from)?;
        let renamed: Option<&str> = (c.path != c.from).then_some(c.path.as_str());
        let z: Vec<u8> = adopt_as(&raw, &c.adds, renamed)?;
        let old: usize = if c.path == c.from { raw.len() } else { 0 };
        put_out(outs, c.path.clone(), old, z);
    }
    if !plan.spots.is_empty() {
        let raw: Vec<u8> = source(rf, work, outs, REDEAD_DEATH)?;
        let z: Vec<u8> = quick_redead(&raw)?;
        put_out(outs, REDEAD_DEATH.to_string(), raw.len(), z);
    }
    Ok(())
}

pub fn sources() -> Vec<String> {
    vec![logic::GRAPH.to_string(), crate::pickup_pack::rows::ACTOR_INFO.to_string(), REDEAD_DEATH.to_string()]
}

#[cfg(test)]
mod tests;
