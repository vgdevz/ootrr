use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::byml::Byml;
use crate::error::{Error as E, Res};
use crate::placement::hash_of;
use crate::pot_slice::rocks;
use crate::pot_slice::scan::peek;
use crate::pot_slice::targets::Give;
use crate::pot_slice::twin::{self, logic, place, steer, Spot};
use crate::pots::give;
use crate::romfs::Romfs;
use crate::slice::banc::fingerprint;
use crate::slice::data::Data;
use crate::slice::edit::Edited;

fn check(y: &Byml, t: &Give) -> Res<()> {
    let seen: Vec<crate::pot_slice::scan::Peek> = peek(y, t.hash);
    if let Some(p) = seen.iter().find(|p| p.drop != t.was) {
        return Err(E::Msg(format!(
            "actor {} of {} holds {:?} where {:?} was expected, the game files differ from the ones the data was made for",
            t.hash, t.name, p.drop, t.was
        )));
    }
    Ok(())
}

pub fn give_one(y: &mut Byml, t: &Give) -> Res<usize> {
    check(y, t)?;
    let n: usize = give(y, t.hash, &t.actor);
    if t.kind.wild() {
        drop_table(y, t.hash);
    }
    settle(y, t.hash);
    Ok(n)
}

/// A holder that grows back on every visit and keeps the item itself becomes its plain class,
/// which saves the permanent row the build adds (`rows::stage`), so the item is given once.
fn settle(y: &mut Byml, hash: u64) {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return;
    };
    for a in list.iter_mut().filter(|a| hash_of(a) == Some(hash)) {
        let g: String = a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if crate::pot_slice::data::respawns(&g) {
            a.set("Gyaml", crate::byml::Node::Str(crate::pot_slice::data::plain(&g).to_string()));
        }
    }
}

/// What the scene edit did: how many holders took an item, and which of them got a gold twin.
#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub n: usize,
    pub plan: twin::Plan,
}

/// The saved flag of each location, shared by all its copies.
pub fn flags(ts: &[Give]) -> BM<&str, String> {
    let mut by: BM<&str, Vec<u64>> = BM::new();
    for t in ts {
        by.entry(t.name.as_str()).or_default().push(t.hash);
    }
    by.into_iter().filter_map(|(n, hs)| twin::flag_of(hs.into_iter()).map(|f| (n, f))).collect()
}

/// What the build knows about pickup actors: whether one stays collected once taken (so it can
/// stand in the scene as a revealed pickup), how far its model must be raised, and whether the
/// graph that steers a breakable can share it with a twin.
pub struct Picks<'a> {
    pub stays: &'a mut dyn FnMut(&str) -> bool,
    pub lift: &'a dyn Fn(&str) -> f32,
    pub shares: &'a mut dyn FnMut(&place::Claim) -> Res<bool>,
}

fn tag_of(seed: &str, tags: &mut BS<u16>) -> u16 {
    let mut tag: u16 = (crate::murmur::murmur3_32(seed.as_bytes(), 0) & 0xffff) as u16;
    while !tags.insert(tag) {
        tag = tag.wrapping_add(1);
    }
    tag
}

/// Gives the holders of one scene file their items. A holder gets a gold twin that reveals the
/// item as a pickup and keeps its own content, if it can have a twin and taking the pickup is
/// saved; any other holds the item itself, as before. Adds the logic graphs written for the
/// twins of this file.
pub fn give_file(y: &mut Byml, raw: &[u8], f: &str, list: &[&Give], flags: &BM<&str, String>, template: &[u8], tags: &mut BS<u16>, picks: &mut Picks, plan: &mut twin::Plan) -> Res<usize> {
    let mut here: Vec<Spot> = Vec::new();
    let mut steered: BM<u64, (String, Vec<(String, Spot)>)> = BM::new();
    let mut items: BM<u64, String> = BM::new();
    for t in list {
        let claim: Option<place::Claim> = place::claim(y, t.hash);
        let shared: bool = match &claim {
            Some(c) => (picks.shares)(c)?,
            None => true,
        };
        match (place::twinable(y, t.hash), flags.get(t.name.as_str())) {
            (Ok(k), Some(flag)) if shared && (picks.stays)(&t.actor) => {
                check(y, t)?;
                let tw: u64 = place::split(y, raw, t.hash, k, flag)?;
                let pick: u64 = place::reveal(y, raw, t.hash, k, flag, &t.actor, (picks.lift)(&t.actor))?;
                items.insert(tw, t.actor.clone());
                let spot: Spot = Spot { loc: t.name.clone(), hash: t.hash, twin: tw, pick, file: f.to_string(), flag: flag.clone(), kind: k };
                match claim {
                    Some(c) => steered.entry(c.group).or_insert_with(|| (c.module, Vec::new())).1.push((c.id, spot)),
                    None => here.push(spot),
                }
            }
            _ => {
                if give_one(y, t)? == 0 {
                    return Err(E::Msg(format!("{} was not found in {f}, the game files differ", t.name)));
                }
                plan.legacy.push(t.hash);
            }
        }
    }
    let mut taken: Vec<String> = steered.keys().flat_map(|g| place::ids(y, *g)).collect();
    let mut member = |s: &Spot, refs: &mut Vec<(String, u64)>| -> logic::Member {
        let id: String = crate::difficulty::gates::id_for(&s.kind.name(), &format!("{} {f} {}", twin::SEED, s.twin), &taken);
        taken.push(id.clone());
        refs.push((id.clone(), s.twin));
        let pick: String = crate::difficulty::gates::id_for(&items[&s.twin], &format!("{} {f} {}", twin::SEED, s.pick), &taken);
        taken.push(pick.clone());
        refs.push((pick.clone(), s.pick));
        logic::Member { id, pick, flag: s.flag.clone() }
    };
    for (g, (from, spots)) in steered {
        let mut refs: Vec<(String, u64)> = Vec::new();
        let twins: Vec<steer::Steered> = spots.iter().map(|(of, s)| steer::Steered { of: of.clone(), member: member(s, &mut refs) }).collect();
        let (module, path): (String, String) = logic::names(tag_of(&format!("{} {f} steered {g}", twin::SEED), tags));
        place::extend(y, g, &from, &module, &refs)?;
        let file: String = steer::file_of(&from).ok_or_else(|| E::Msg(format!("gold twins: {from} is not a graph")))?;
        plan.copies.push(steer::Copy { from: file, path, twins });
        plan.spots.extend(spots.into_iter().map(|s| s.1));
    }
    for (ci, chunk) in here.chunks(logic::CHUNK).enumerate() {
        let mut refs: Vec<(String, u64)> = Vec::new();
        let members: Vec<logic::Member> = chunk.iter().map(|s| member(s, &mut refs)).collect();
        let (module, path): (String, String) = logic::names(tag_of(&format!("{} {f} {ci}", twin::SEED), tags));
        let hash: u64 = crate::difficulty::ambush::fresh(&[raw], &format!("{} {f} group {ci}", twin::SEED));
        place::group(y, hash, &module, &refs)?;
        plan.graphs.push((path, logic::build(template, &members)?));
    }
    let n: usize = list.len();
    plan.spots.extend(here);
    Ok(n)
}

pub fn drop_table(y: &mut Byml, hash: u64) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in list.iter_mut().filter(|a| hash_of(a) == Some(hash)) {
        if let Some(d) = a.get_mut("Dynamic").filter(|d| d.get(rocks::TABLE).is_some()) {
            d.remove(rocks::TABLE);
            n += 1;
        }
    }
    n
}

pub fn check_game(rf: &Romfs, d: &Data) -> Res<()> {
    let have: String = fingerprint(rf, &d.pots.files)?;
    if have != d.pots.game {
        return Err(E::Msg(format!(
            "the pot data was made for the game {} but this folder is {}",
            d.pots.game, have
        )));
    }
    Ok(())
}

pub fn check_rocks(rf: &Romfs, d: &Data) -> Res<()> {
    let have: String = fingerprint(rf, &d.pots.rock_files)?;
    if have != d.pots.rock_game {
        return Err(E::Msg(format!(
            "the rock and grass data was made for the game {} but this folder is {}",
            d.pots.rock_game, have
        )));
    }
    Ok(())
}

pub fn check_remake(rf: &Romfs, d: &Data) -> Res<()> {
    let have: String = fingerprint(rf, &d.pots.remake_files)?;
    if have != d.pots.remake_game {
        return Err(E::Msg(format!(
            "the remake only pot data was made for the game {} but this folder is {}",
            d.pots.remake_game, have
        )));
    }
    Ok(())
}

pub fn apply(rf: &mut Romfs, d: &Data, ts: &[Give], edits: &mut Vec<Edited>) -> Res<Applied> {
    apply_with(rf, d, ts, edits, &crate::pickup_persist::Extra::default())
}

/// As `apply`, with the pickup packs the build made, which a revealed pickup may be.
pub fn apply_with(rf: &mut Romfs, d: &Data, ts: &[Give], edits: &mut Vec<Edited>, extra: &crate::pickup_persist::Extra) -> Res<Applied> {
    let mut out: Applied = Applied::default();
    if ts.is_empty() {
        return Ok(out);
    }
    if ts.iter().any(|t| !t.kind.wild()) {
        check_game(rf, d)?;
    }
    if ts.iter().any(|t| t.kind.wild()) {
        check_rocks(rf, d)?;
    }
    if ts.iter().any(|t| d.pots.is_remake(&t.name)) {
        check_remake(rf, d)?;
    }
    let mut by: BM<&str, Vec<&Give>> = BM::new();
    for t in ts {
        for f in &t.files {
            by.entry(f.as_str()).or_default().push(t);
        }
    }
    let fl: BM<&str, String> = flags(ts);
    let template: Vec<u8> = rf.read(logic::GRAPH)?;
    let mut tags: BS<u16> = BS::new();
    // A pickup may stand in the scene only if taking it is saved, or it would return on each load.
    let info: Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO)?;
    let mut probe: Romfs = rf.again()?;
    let mut known: BM<String, bool> = BM::new();
    let mut stays = |a: &str| -> bool {
        if let Some(v) = known.get(a) {
            return *v;
        }
        let v: bool = crate::pickup_persist::check_swaps_with(&mut probe, &[a], extra).is_ok();
        known.insert(a.to_string(), v);
        v
    };
    let lift = |a: &str| -> f32 { if extra.has(a) { crate::pickup_pack::lift::for_pack(&info, a).unwrap_or(0.0) } else { 0.0 } };
    let graphs: Romfs = rf.again()?;
    let mut read: BM<String, Option<crate::ainb::Ainb>> = BM::new();
    let mut shares = |c: &place::Claim| -> Res<bool> {
        let Some(file) = steer::file_of(&c.module) else { return Ok(false) };
        if !read.contains_key(&file) {
            let a: Option<crate::ainb::Ainb> = if graphs.has(&file)? { Some(crate::ainb::Ainb::parse(&graphs.read(&file)?)?) } else { None };
            read.insert(file.clone(), a);
        }
        Ok(read.get(&file).and_then(|a| a.as_ref()).is_some_and(|a| steer::can(a, &c.id)))
    };
    let mut picks: Picks = Picks { stays: &mut stays, lift: &lift, shares: &mut shares };
    for (f, list) in by {
        let at: Option<usize> = edits.iter().position(|e| e.file == f);
        let (raw, old): (Vec<u8>, usize) = match at {
            Some(i) => (edits[i].bytes.clone(), edits[i].old_len),
            None => {
                let b: Vec<u8> = rf.read_zs(f)?;
                let l: usize = b.len();
                (b, l)
            }
        };
        let mut y: Byml = Byml::parse(&raw)?;
        out.n += give_file(&mut y, &raw, f, &list, &fl, &template, &mut tags, &mut picks, &mut out.plan)?;
        let bytes: Vec<u8> = y.write()?;
        match at {
            Some(i) => edits[i].bytes = bytes,
            None => edits.push(Edited {
                file: f.to_string(),
                old_len: old,
                bytes,
                hits: Vec::new(),
                used: Vec::new(),
                hearts: Vec::new(),
                wraps: Vec::new(),
                touched: Vec::new(),
            }),
        }
    }
    for path in out.plan.graphs.iter().map(|g| &g.0).chain(out.plan.copies.iter().map(|c| &c.path)) {
        if rf.has(path)? {
            return Err(E::Msg(format!("gold twins: the game already ships {path}")));
        }
    }
    Ok(out)
}

pub fn hashes(ts: &[Give]) -> Vec<u64> {
    let mut v: Vec<u64> = ts.iter().map(|t| t.hash).collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub fn lines(ts: &[Give], limit: usize) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for t in ts {
        if seen.contains(&t.name.as_str()) {
            continue;
        }
        seen.push(&t.name);
        if out.len() < limit {
            out.push(format!("  {} | now {} ({}) | drop before {}", t.name, t.item, t.actor, if t.was.is_empty() { "a table" } else { t.was.as_str() }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Node;
    use crate::pot_slice::data::Kind;

    fn pot(h: u64, drop: Option<&str>) -> Node {
        let mut m: Vec<(String, Node)> = vec![("Gyaml".to_string(), Node::Str("Obj_Pot_A_01".to_string())), ("Hash".to_string(), Node::U64(h))];
        if let Some(x) = drop {
            m.push(("Dynamic".to_string(), Node::Map(vec![("Drop__DropActor".to_string(), Node::Str(x.to_string()))])));
        }
        Node::Map(m)
    }

    fn file(list: Vec<Node>) -> Byml {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(list))]), version: 7, big: false }
    }

    fn give_of(h: u64, was: &str, actor: &'static str) -> Give {
        Give { name: "Pot".to_string(), kind: Kind::Pot, hash: h, files: vec!["f".to_string()], was: was.to_string(), item: "Rupees (5)".to_string(), actor: actor.to_string() }
    }

    #[test]
    fn a_key_item_drops_from_the_game_pot_itself() {
        let mut y: Byml = file(vec![pot(1, Some("Obj_Rupee_Green"))]);
        let mut g: Give = give_of(1, "Obj_Rupee_Green", "Obj_HoverBoot");
        g.item = "Hover Boots".to_string();
        assert_eq!(give_one(&mut y, &g).unwrap(), 1);
        let p: Vec<crate::pot_slice::scan::Peek> = peek(&y, 1);
        assert_eq!((p[0].gyaml.as_str(), p[0].drop.as_str()), ("Obj_Pot_A_01", "Obj_HoverBoot"));
    }

    #[test]
    fn a_bare_pot_and_a_pot_with_a_drop_both_take_the_new_pickup() {
        let mut y: Byml = file(vec![pot(1, None), pot(2, Some("Obj_Rupee_Green")), pot(3, Some("Obj_Heart"))]);
        assert_eq!(give_one(&mut y, &give_of(1, "", "Obj_Rupee_Blue")).unwrap(), 1);
        assert_eq!(give_one(&mut y, &give_of(2, "Obj_Rupee_Green", "Obj_Rupee_Blue")).unwrap(), 1);
        assert_eq!(give_one(&mut y, &give_of(9, "", "Obj_Rupee_Blue")).unwrap(), 0);
        let p = peek(&y, 1);
        assert_eq!(p[0].drop, "Obj_Rupee_Blue");
        assert_eq!(peek(&y, 2)[0].drop, "Obj_Rupee_Blue");
        assert_eq!(peek(&y, 3)[0].drop, "Obj_Heart");
    }

    #[test]
    fn a_pot_that_holds_something_else_is_a_changed_game() {
        let mut y: Byml = file(vec![pot(1, Some("Obj_Heart"))]);
        assert!(give_one(&mut y, &give_of(1, "", "Obj_Rupee_Blue")).is_err());
        assert!(give_one(&mut y, &give_of(1, "Obj_Rupee_Green", "Obj_Rupee_Blue")).is_err());
    }

    #[test]
    fn a_rock_with_its_own_table_takes_the_pickup_and_loses_the_table() {
        let rock = |h: u64, dy: Option<Vec<(String, Node)>>| {
            let mut m: Vec<(String, Node)> = vec![("Gyaml".to_string(), Node::Str(rocks::ROCK.to_string())), ("Hash".to_string(), Node::U64(h))];
            if let Some(x) = dy {
                m.push(("Dynamic".to_string(), Node::Map(x)));
            }
            Node::Map(m)
        };
        let table: Vec<(String, Node)> = vec![(rocks::TABLE.to_string(), Node::Str("DropTable_Obj_Bomb".to_string())), ("GameModelController_GeneralInstanceParam1".to_string(), Node::I32(2))];
        let mut y: Byml = file(vec![rock(1, Some(table)), rock(2, None), rock(3, Some(vec![(rocks::TABLE.to_string(), Node::Str("DropTable_Obj_Heart".to_string()))]))]);
        let mut g: Give = give_of(1, "", "Obj_Rupee_Red");
        g.kind = Kind::Rock;
        assert_eq!(give_one(&mut y, &g).unwrap(), 1);
        g.hash = 2;
        assert_eq!(give_one(&mut y, &g).unwrap(), 1);
        let p: Vec<crate::pot_slice::scan::Peek> = peek(&y, 1);
        assert_eq!((p[0].drop.as_str(), p[0].table.as_str()), ("Obj_Rupee_Red", ""));
        let a: &Node = crate::slice::banc::actors(&y)[0].get("Dynamic").unwrap();
        assert_eq!(a.get("GameModelController_GeneralInstanceParam1"), Some(&Node::I32(2)));
        assert_eq!(peek(&y, 2)[0].drop, "Obj_Rupee_Red");
        assert_eq!(peek(&y, 3)[0].table, "DropTable_Obj_Heart");
        let mut pot: Byml = file(vec![rock(4, Some(vec![(rocks::TABLE.to_string(), Node::Str("DropTable_Obj_Heart".to_string()))]))]);
        give_one(&mut pot, &give_of(4, "", "Obj_Rupee_Blue")).unwrap();
        assert_eq!(peek(&pot, 4)[0].table, "DropTable_Obj_Heart");
    }

    #[test]
    fn hashes_and_report_lines_are_deduplicated() {
        let a: Give = give_of(5, "", "Obj_Heart");
        let mut b: Give = give_of(5, "", "Obj_Heart");
        b.files = vec!["g".to_string()];
        let c: Give = give_of(6, "Obj_Heart", "Obj_Heart");
        assert_eq!(hashes(&[a.clone(), b.clone(), c.clone()]), vec![5, 6]);
        assert_eq!(lines(&[a, b, c], 10).len(), 1);
    }
}
