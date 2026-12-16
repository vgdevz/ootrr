use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::PathBuf as PB;

use super::*;
use crate::ainb::Input;
use crate::enemy_rando::data::{data, Death};
use crate::slice::silver_rooms::is_read;

fn real() -> Option<Romfs> {
    let p: PB = ootrr_game::test_romfs::path();
    if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
        eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
        return None;
    }
    Some(Romfs::open(&p).unwrap())
}

fn fixture() -> Ed {
    let mut d: Ed = data().unwrap().clone();
    for k in d.kinds.values_mut() {
        k.holds_item = Some(true);
        k.dies = Some(Death::Once);
    }
    let pass: BS<String> = d.placements.iter().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && crate::enemy_insanity::pick::passes(&d, p)).map(|p| p.id.clone()).collect();
    for p in d.placements.iter_mut().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && !pass.contains(&p.id)) {
        p.drop = None;
    }
    let mut by: BM<u64, String> = BM::new();
    for p in d.placements.iter_mut().filter(|p| pass.contains(&p.id)) {
        let Some(h) = p.hash else { continue };
        let n: usize = by.len() + 1;
        let name: String = by.entry(h).or_insert_with(|| format!("Fixture Enemy {n}")).clone();
        p.drop = Some(name);
    }
    d
}

fn locs(d: &Ed) -> Vec<String> {
    let v: BS<String> = d.placements.iter().filter_map(|p| p.drop.clone()).collect();
    v.into_iter().collect()
}

fn item(loc: &str) -> Item {
    Item { loc: loc.to_string(), item: "Rupees (5)".to_string(), actor: "Obj_Rupee_Blue".to_string() }
}

fn short(e: &str) -> String {
    let t: String = e.split(':').skip(1).collect::<Vec<&str>>().join(":");
    let t: &str = t.trim();
    for k in ["is in a dungeon room", "is in", "would move", "is steered by", "is not a query", "has no Dead", "nodes named", "has no", "already used"] {
        if t.contains(k) {
            return k.to_string();
        }
    }
    t.chars().take(60).collect()
}

fn census(rf: &mut Romfs, d: &Ed) -> (Vec<String>, BM<String, usize>) {
    let mut ok: Vec<String> = Vec::new();
    let mut why: BM<String, usize> = BM::new();
    for n in locs(d) {
        let mut edits: Vec<Edited> = Vec::new();
        match apply_with(rf, d, &[item(&n)], &mut edits, &Extra::default()) {
            Ok(_) => ok.push(n),
            Err(e) => {
                let hs: Vec<String> = members(d, &n).iter().filter_map(|p| p.hash).map(|h| format!("{h:016x}")).collect();
                eprintln!("enemy items refused: {} {e}", hs.join(","));
                *why.entry(short(&e.to_string())).or_insert(0) += 1
            }
        }
    }
    (ok, why)
}

fn group_of(y: &Byml, h: u64) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for g in y.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]) {
        for r in g.get("References").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            if r.get("Reference") == Some(&Node::U64(h)) {
                out.push((g.get("Logic").and_then(|v| v.as_str()).unwrap().to_string(), r.get("Id").and_then(|v| v.as_str()).unwrap().to_string()));
            }
        }
    }
    out
}

fn edited(edits: &[Edited], f: &str) -> Byml {
    Byml::parse(&edits.iter().find(|e| e.file == f).unwrap().bytes).unwrap()
}

#[test]
fn a_pair_member_that_fails_the_count_rule_gets_no_pickup_and_no_flag() {
    let e: Ed = crate::enemy_insanity::apply::tests::proven();
    let base: Pl = e.placements.iter().find(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.can_be_swapped && p.drop.is_some() && p.region.is_some() && p.hash.is_some() && p.room.is_none()).unwrap().clone();
    let name: String = base.drop.clone().unwrap();
    let mut child: Pl = base.clone();
    child.id = format!("{}/c", base.id);
    let mut adult: Pl = base.clone();
    adult.id = format!("{}/a", base.id);
    adult.hash = base.hash.map(|h| h ^ 1);
    adult.item_spot = None;
    let mut d: Ed = e.clone();
    d.placements = vec![child.clone(), adult];
    assert!(crate::enemy_insanity::pick::passes(&d, &d.placements[0]) && !crate::enemy_insanity::pick::passes(&d, &d.placements[1]));
    let ms: Vec<&Pl> = members(&d, &name);
    assert_eq!(ms.iter().map(|p| p.id.as_str()).collect::<Vec<&str>>(), vec![child.id.as_str()]);
    let want: BS<String> = [flag(child.hash.unwrap())].into_iter().collect();
    assert_eq!(crate::enemy_insanity::check::flags_in(&d, &name), want);
}

#[test]
fn module_and_hash_names_are_our_own() {
    let (m, g): (String, String) = names(0x1a2b);
    assert_eq!(m, "Logic/Module/Gimmick_EnemyItem/Gimmick_EnemyItem_1a2b.logic.module.ain");
    assert_eq!(g, "Logic/Gimmick_EnemyItem_1a2b.logic.module.ainb");
    assert_eq!(file_of(&m).as_deref(), Some(g.as_str()));
    assert_ne!(pick_hash(7), crate::pot_slice::twin::pick_hash(7));
    assert_ne!(pick_hash(7), tell_hash(7));
    assert_eq!(pick_hash(7), pick_hash(7));
    assert_eq!(static_of("Banc/A/A_Child_Dynamic.bcett.byml.zs").as_deref(), Some("Banc/A/A_Child_Static.bcett.byml.zs"));
    assert_eq!(static_of("Banc/A/A_Child_Static.bcett.byml.zs").as_deref(), Some("Banc/A/A_Child_Static.bcett.byml.zs"));
    assert_eq!(static_of("Banc/A/A_Child.bcett.byml.zs"), None);
    assert!(in_file("1/A_Child_Static", "Banc/A/A_Child_Static.bcett.byml.zs") && !in_file("1/A_Adult_Static", "Banc/A/A_Child_Static.bcett.byml.zs") && in_file("1", "x"));
}

#[test]
fn nothing_to_give_changes_nothing() {
    let Some(mut rf) = real() else { return };
    let mut edits: Vec<Edited> = Vec::new();
    let p: Plan = apply(&mut rf, &[], &mut edits, &Extra::default()).unwrap();
    assert!(edits.is_empty() && p.spots.is_empty() && p.graphs.is_empty() && p.copies.is_empty() && p.note().is_none());
    let mut outs: Vec<Out> = Vec::new();
    stage(&mut rf, &std::env::temp_dir(), &mut outs, &p).unwrap();
    assert!(outs.is_empty());
    assert!(apply_with(&mut rf, &fixture(), &[item("Nowhere Enemy 1")], &mut edits, &Extra::default()).unwrap_err().to_string().contains("named by no"));
}

#[test]
fn each_enemy_with_an_item_spot_is_given_or_refused_for_a_stated_reason() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let all: usize = locs(&d).len();
    let (ok, why): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    eprintln!("enemy items: {} of {all} named spots can be given alone; refused: {why:?}", ok.len());
    assert_eq!(ok.len() + why.values().sum::<usize>(), all);
    assert!(ok.len() * 2 > all, "{} of {all}", ok.len());
}

#[test]
fn every_given_enemy_reveals_its_pickup_through_one_group_and_the_build_repeats() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let items: Vec<Item> = ok.iter().map(|n| item(n)).collect();
    let mut edits: Vec<Edited> = Vec::new();
    let p: Plan = apply_with(&mut rf, &d, &items, &mut edits, &Extra::default()).unwrap();
    let work: PB = std::env::temp_dir().join(format!("ootrr_enemy_items_{}", std::process::id()));
    let mut outs: Vec<Out> = Vec::new();
    stage(&mut rf, &work, &mut outs, &p).unwrap();
    let mut again: Vec<Edited> = Vec::new();
    let q: Plan = apply_with(&mut rf, &d, &items, &mut again, &Extra::default()).unwrap();
    let mut outs2: Vec<Out> = Vec::new();
    stage(&mut rf, &work, &mut outs2, &q).unwrap();
    assert_eq!(edits.iter().map(|e| (&e.file, &e.bytes)).collect::<Vec<_>>(), again.iter().map(|e| (&e.file, &e.bytes)).collect::<Vec<_>>(), "the same items give the same map files");
    assert_eq!(outs.iter().map(|o| (&o.path, &o.z)).collect::<Vec<_>>(), outs2.iter().map(|o| (&o.path, &o.z)).collect::<Vec<_>>(), "and the same graphs");
    assert!(outs.iter().any(|o| o.path == REDEAD_DEATH));
    let graphs: BM<String, Vec<Member>> = outs.iter().filter(|o| o.path != REDEAD_DEATH).map(|o| (o.path.clone(), wired(&Ainb::parse(&o.z).unwrap()))).collect();
    for o in outs.iter().filter(|o| o.path != REDEAD_DEATH) {
        let a: Ainb = Ainb::parse(&o.z).unwrap();
        assert!(audit(&a).is_empty(), "{}", o.path);
        assert_eq!(title(&a), Some(stem(&o.path)), "{}", o.path);
        assert!(o.old > 0 || !rf.has(&o.path).unwrap(), "{}", o.path);
    }
    let mut files: BM<String, Byml> = BM::new();
    let (mut owned, mut moved, mut tells): (usize, usize, usize) = (0, 0, 0);
    for s in &p.spots {
        let y: &Byml = files.entry(s.file.clone()).or_insert_with(|| edited(&edits, &s.file));
        let pk: &Node = actors(y).iter().find(|a| hash_of(a) == Some(s.pick)).unwrap_or_else(|| panic!("{} has no pickup", s.loc));
        assert_eq!(pk.get(PRESENCE), Some(&before(&s.flag)), "{}", s.loc);
        assert_eq!(pk.get("Gyaml").and_then(|v| v.as_str()), Some("Obj_Rupee_Blue"));
        assert_eq!(pk.get("Dynamic").and_then(|x| x.get(MOTION)), Some(&Node::I32(PLAIN)));
        let at: [f32; 3] = crate::difficulty::ambush::vec3(pk, "Translate").unwrap();
        let want: [f64; 3] = d.placements.iter().find(|x| x.hash == Some(s.hash)).and_then(|x| x.item_spot).unwrap();
        assert!((at[0] - want[0] as f32).abs() < 1e-3 && (at[1] - want[1] as f32 - LIFT).abs() < 1e-3 && (at[2] - want[2] as f32).abs() < 1e-3, "{} {at:?} {want:?}", s.loc);
        let enemy_node: &Node = actors(y).iter().find(|a| hash_of(a) == Some(s.hash)).unwrap_or_else(|| panic!("{} is not in {}", s.loc, s.file));
        let room: Option<&Node> = enemy_node.get("Dynamic").and_then(|d| d.get(ROOM));
        assert_eq!(enemy_node.get("Dynamic").and_then(|d| d.get(DROP_TABLE_KEY)), Some(&Node::Str(NO_DROP.to_string())), "{} keeps its own drop", s.loc);
        let gs: Vec<(String, String)> = group_of(y, s.hash);
        assert_eq!(gs.len(), 1, "{} is in {} groups", s.loc, gs.len());
        let (module, enemy): (String, String) = gs[0].clone();
        let (pm, pick): (String, String) = group_of(y, s.pick).pop().unwrap_or_else(|| panic!("the pickup of {} is in no group", s.loc));
        assert_eq!(pm, module);
        let g: String = file_of(&module).unwrap();
        if s.owned && room.is_some() {
            assert!(!module.contains(BASE), "{module}");
            assert!(p.copies.iter().any(|c| c.from == g && c.path == g), "{module}");
        } else {
            assert!(module.contains(BASE), "{module}");
        }
        assert!(graphs[&g].contains(&Member { id: enemy, pick, flag: s.flag.clone() }), "{} {g}", s.loc);
        assert!(s.tell, "{}", s.loc);
        let t: &Node = actors(y).iter().find(|a| hash_of(a) == Some(tell_hash(s.hash))).unwrap();
        assert_eq!((t.get("Gyaml").and_then(|v| v.as_str()), t.get(PRESENCE)), (Some(TELL), Some(&before(&s.flag))));
        assert_eq!(t.get("Dynamic").and_then(|d| d.get(ROOM)), room);
        owned += usize::from(s.owned);
        moved += usize::from(s.moved);
        tells += usize::from(s.tell);
    }
    for e in &edits {
        let y: Byml = Byml::parse(&e.bytes).unwrap();
        let mut hs: BS<u64> = BS::new();
        assert!(actors(&y).iter().filter_map(hash_of).all(|h| hs.insert(h)), "{} holds a hash twice", e.file);
    }
    eprintln!("enemy items: {} spots in {} files, {owned} owned ({} copies), {moved} moved, {tells} tells on {:?}, {} new graphs", p.spots.len(), p.maps().len(), p.copies.len(), p.tell_maps(), p.graphs.len());
    assert!(owned > 0 && owned < p.spots.len() && tells > 0);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn an_owned_enemy_reveals_through_its_own_node_in_a_copy_of_its_room_graph() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let mut n: usize = 0;
    for name in &ok {
        let mut edits: Vec<Edited> = Vec::new();
        let p: Plan = apply_with(&mut rf, &d, &[item(name)], &mut edits, &Extra::default()).unwrap();
        let Some(c) = p.copies.first() else { continue };
        let raw: Vec<u8> = rf.read(&c.from).unwrap();
        let out: Vec<u8> = adopt(&raw, &c.adds).unwrap();
        let (a, b): (Ainb, Ainb) = (Ainb::parse(&raw).unwrap(), Ainb::parse(&out).unwrap());
        assert_eq!(b.els.len(), a.els.len() + 2, "{name}");
        let m: &Member = &c.adds[0];
        let e: usize = node_named(&b, &m.id).unwrap();
        assert_eq!(e, node_named(&a, &m.id).unwrap(), "the enemy's node keeps its place");
        let dead: i16 = dead_of(&b, e).unwrap();
        assert!(is_read(&b, e, dead), "{name}");
        let pk: usize = node_named(&b, &m.pick).unwrap();
        let x: Input = b.input(BOOL, b.find_in(pk, BOOL, CREATE).unwrap()).unwrap();
        assert_eq!((x.src as usize, x.plug), (e, dead), "{name}");
        assert_eq!(wired(&b), c.adds);
        assert!(wired(&a).is_empty());
        assert!(adopt(&out, &c.adds).is_err(), "an enemy is adopted once");
        n += 1;
        if n >= 25 {
            break;
        }
    }
    eprintln!("enemy items: {n} owned enemies adopted one by one");
    assert!(n >= 5, "{n}");
}

#[test]
fn a_new_group_creates_each_enemy_and_its_pickup() {
    let Some(rf) = real() else { return };
    let t: Vec<u8> = rf.read(logic::GRAPH).unwrap();
    let ms: Vec<Member> = (0..CHUNK).map(|i| Member { id: format!("Enemy_Keese_{i:04x}"), pick: format!("Obj_Rupee_Blue_{i:04x}"), flag: crate::enemy_insanity::check::flag(i as u64) }).collect();
    let b: Ainb = Ainb::parse(&build(&t, &ms).unwrap()).unwrap();
    assert_eq!(b.els.len(), Ainb::parse(&t).unwrap().els.len() + 3 * CHUNK);
    assert_eq!(wired(&b), ms);
    for m in &ms {
        let e: usize = node_named(&b, &m.id).unwrap();
        let x: Input = b.input(BOOL, b.find_in(e, BOOL, CREATE).unwrap()).unwrap();
        assert!(x.src < 0 && x.val == 1u32.to_le_bytes().to_vec(), "{} is created by its group", m.id);
    }
    assert!(build(&t, &[ms[0].clone(), ms[0].clone()]).is_err());
}

#[test]
fn a_room_graph_another_step_copied_keeps_its_edit_when_an_enemy_joins_it() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let mut found: Option<(String, String, Claim)> = None;
    for name in &ok {
        let p: Plan = apply_with(&mut rf, &d, &[item(name)], &mut Vec::new(), &Extra::default()).unwrap();
        let Some(s) = p.spots.first().filter(|s| s.owned && !s.moved) else { continue };
        let y: Byml = rf.read_byml(&s.file).unwrap();
        found = Some((name.clone(), s.file.clone(), claim(&y, s.hash).unwrap()));
        break;
    }
    let Some((name, file, c)) = found else { panic!("no given enemy is steered by a room group") };
    eprintln!("enemy items: {name} in group {:016x} ({}) of {file}", c.group, c.module);
    let mut y: Byml = rf.read_byml(&file).unwrap();
    let raw: Vec<u8> = rf.read_zs(&file).unwrap();
    let (m1, p1): (String, String) = logic::names(0x7777);
    extend(&mut y, c.group, &c.module, &m1, &[]).unwrap();
    let mut a: Ainb = Ainb::parse(&rf.read(&file_of(&c.module).unwrap()).unwrap()).unwrap();
    let marker: Member = Member { id: "Enemy_Marker_0001".to_string(), pick: "Obj_Rupee_Gold_0001".to_string(), flag: crate::enemy_insanity::check::flag(1) };
    let at: usize = enemy_node(&mut a, &marker.id).unwrap();
    logic::reveal(&mut a, at, &marker).unwrap();
    let mut outs: Vec<Out> = vec![Out { path: p1.clone(), old: 0, new: 0, z: a.write().unwrap() }];
    let mut edits: Vec<Edited> = vec![Edited { file: file.clone(), old_len: raw.len(), bytes: y.write().unwrap(), hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }];
    let p: Plan = apply_with(&mut rf, &d, &[item(&name)], &mut edits, &Extra::default()).unwrap();
    assert_eq!(p.copies.len(), 1);
    assert_eq!(p.copies[0].from, p1, "the enemy copy is made from the earlier copy");
    stage(&mut rf, &std::env::temp_dir(), &mut outs, &p).unwrap();
    let copied: &Out = outs.iter().find(|o| o.path == p.copies[0].path).unwrap();
    let got: Vec<Member> = wired(&Ainb::parse(&copied.z).unwrap());
    assert!(got.contains(&marker), "the earlier reveal is kept: {got:?}");
    assert!(p.copies[0].adds.iter().all(|m| got.contains(m)), "and the enemy's is added: {got:?}");
    let now: Byml = edited(&edits, &file);
    let g: Vec<(String, String)> = group_of(&now, p.spots[0].hash);
    assert_eq!(g.len(), 1);
    assert_eq!(file_of(&g[0].0).unwrap(), p.copies[0].path, "the group runs the copy with both");
}

#[test]
fn a_copy_is_made_from_the_graph_as_the_build_left_it() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let name: String = ok.iter().find(|n| apply_with(&mut rf, &d, &[item(n)], &mut Vec::new(), &Extra::default()).unwrap().copies.len() == 1).cloned().unwrap();
    let p: Plan = apply_with(&mut rf, &d, &[item(&name)], &mut Vec::new(), &Extra::default()).unwrap();
    let c: &Copy = &p.copies[0];
    let mut a: Ainb = Ainb::parse(&rf.read(&c.from).unwrap()).unwrap();
    let marker: Member = Member { id: "Enemy_Marker_0001".to_string(), pick: "Obj_Rupee_Gold_0001".to_string(), flag: crate::enemy_insanity::check::flag(1) };
    let at: usize = enemy_node(&mut a, &marker.id).unwrap();
    logic::reveal(&mut a, at, &marker).unwrap();
    let work: PB = std::env::temp_dir().join(format!("ootrr_enemy_items_work_{}", std::process::id()));
    let local: PB = c.from.split('/').fold(work.clone(), |x, s| x.join(s));
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    std::fs::write(&local, a.write().unwrap()).unwrap();
    let mut outs: Vec<Out> = Vec::new();
    stage(&mut rf, &work, &mut outs, &p).unwrap();
    let b: Ainb = Ainb::parse(&outs[0].z).unwrap();
    let got: Vec<Member> = wired(&b);
    assert!(got.contains(&marker) && got.contains(&c.adds[0]), "{got:?}");
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn an_owned_dungeon_room_enemy_edits_its_room_graph_in_place() {
    let Some(mut rf) = real() else { return };
    let d: &Ed = data().unwrap();
    let p: &Pl = d.placements.iter().find(|p| p.drop.as_deref() == Some("Ice Cavern Beginning Enemy 1")).unwrap();
    let name: &str = p.drop.as_deref().unwrap();
    let mut edits: Vec<Edited> = Vec::new();
    let pl: Plan = apply_with(&mut rf, d, &[item(name)], &mut edits, &Extra::default()).unwrap();
    assert_eq!(pl.spots.len(), 1);
    assert!(pl.spots[0].owned);
    assert_eq!(pl.copies.len(), 1);
    assert_eq!(pl.copies[0].path, pl.copies[0].from);
    let mut outs: Vec<Out> = Vec::new();
    let work: PB = std::env::temp_dir().join(format!("ootrr_enemy_items_inplace_{}", std::process::id()));
    stage(&mut rf, &work, &mut outs, &pl).unwrap();
    let o: &Out = outs.iter().find(|o| o.path == pl.copies[0].path).unwrap();
    let raw: Vec<u8> = rf.read(&pl.copies[0].from).unwrap();
    assert_eq!(o.old, raw.len());
    let a: Ainb = Ainb::parse(&o.z).unwrap();
    assert!(audit(&a).is_empty());
    assert_eq!(title(&a), Some(stem(&o.path)));
    assert_eq!(wired(&a), pl.copies[0].adds);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn every_in_place_room_module_is_used_by_a_single_group_in_romfs() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let items: Vec<Item> = ok.iter().map(|n| item(n)).collect();
    let mut edits: Vec<Edited> = Vec::new();
    let pl: Plan = apply_with(&mut rf, &d, &items, &mut edits, &Extra::default()).unwrap();
    let inplace: Vec<&Copy> = pl.copies.iter().filter(|c| c.path == c.from).collect();
    assert!(!inplace.is_empty());
    let mut refs: BM<String, Vec<(String, u64)>> = BM::new();
    for f in files(&rf).unwrap().into_iter().filter(|f| static_of(f).as_deref() == Some(f.as_str())) {
        let y: Byml = rf.read_byml(&f).unwrap();
        for g in y.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]) {
            let Some(m) = g.get("Logic").and_then(|v| v.as_str()).and_then(file_of) else { continue };
            let Some(h) = hash_of(g) else { continue };
            refs.entry(m).or_default().push((f.clone(), h));
        }
    }
    for c in &inplace {
        let uses: &[(String, u64)] = refs.get(&c.from).map(Vec::as_slice).unwrap_or(&[]);
        assert_eq!(uses.len(), 1, "{} used by {:?}", c.from, uses);
    }
    let first_name: &str = pl.spots.iter().find(|s| s.owned && pl.copies.iter().any(|c| c.path == c.from && c.adds.iter().any(|m| m.flag == s.flag))).map(|s| s.loc.as_str()).unwrap();
    let mut dup_edits: Vec<Edited> = Vec::new();
    let first: Plan = apply_with(&mut rf, &d, &[item(first_name)], &mut dup_edits, &Extra::default()).unwrap();
    let file: &str = &first.spots[0].file;
    let mut y: Byml = rf.read_byml(file).unwrap();
    let gs: &mut Vec<Node> = y.root.get_mut(crate::pot_slice::twin::place::GROUPS).unwrap().as_arr_mut().unwrap();
    let mut dup: Node = gs.iter().find(|g| g.get("Logic").and_then(|v| v.as_str()).and_then(file_of).as_deref() == Some(first.copies[0].from.as_str())).unwrap().clone();
    dup.set("Hash", Node::U64(0xdead_beef_cafe_1234));
    dup.set("References", Node::Arr(Vec::new()));
    gs.push(dup);
    let mut blocked: Vec<Edited> = vec![Edited { file: file.to_string(), old_len: 0, bytes: y.write().unwrap(), hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }];
    assert!(apply_with(&mut rf, &d, &[item(first_name)], &mut blocked, &Extra::default()).unwrap_err().to_string().contains("cannot edit in place"));
}

#[test]
fn a_redead_death_table_shortens_its_corpse_delay() {
    let Some(rf) = real() else { return };
    let raw: Vec<u8> = rf.read(REDEAD_DEATH).unwrap();
    let before: Byml = Byml::parse(&raw).unwrap();
    let old: &Node = before.root.get("CellList").unwrap().get("LifeDepleted___Data").unwrap();
    assert_eq!((old.get(DELAY_KEY), old.get(HOLD_KEY), old.get(WAIT_KEY)), (Some(&Node::F32(900.0)), Some(&Node::Bool(false)), Some(&Node::Bool(true))));
    let out: Vec<u8> = quick_redead(&raw).unwrap();
    let y: Byml = Byml::parse(&out).unwrap();
    let cell: &Node = y.root.get("CellList").unwrap().get("LifeDepleted___Data").unwrap();
    assert_eq!(cell.get(DELAY_KEY), Some(&Node::F32(REDEAD_DELAY)));
    assert_eq!(cell.get(HOLD_KEY), Some(&Node::Bool(true)));
    assert_eq!(cell.get(WAIT_KEY), Some(&Node::Bool(false)));
    assert_eq!(cell.get("IsSetRespawnFlagToFalse"), Some(&Node::Bool(true)));
    assert_eq!(cell.get("IsEmitDeathEffect"), Some(&Node::Bool(true)));
    assert_eq!(cell.get("DeathProcedureType"), old.get("DeathProcedureType"));
    assert_eq!(cell.get("IsDropItem"), Some(&Node::Bool(false)));
    assert!(REDEAD_DELAY >= 150.0);
    assert_eq!(quick_redead(&out).unwrap(), out);
}

#[test]
fn a_given_enemy_drops_nothing_of_its_own() {
    let room: (String, Node) = (ROOM.to_string(), Node::I32(7));
    let none: (String, Node) = (DROP_TABLE_KEY.to_string(), Node::Str(NO_DROP.to_string()));
    let mut bare: Node = Node::Map(vec![("Gyaml".to_string(), Node::Str("Enemy_ReDead".to_string()))]);
    assert!(no_drop(&mut bare));
    assert_eq!(bare.get("Dynamic"), Some(&Node::Map(vec![none.clone()])));
    let mut roomed: Node = Node::Map(vec![("Dynamic".to_string(), Node::Map(vec![room.clone()]))]);
    assert!(no_drop(&mut roomed));
    let mut want: Vec<(String, Node)> = vec![room, none.clone()];
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(roomed.get("Dynamic"), Some(&Node::Map(want)));
    let mut tabled: Node = Node::Map(vec![("Dynamic".to_string(), Node::Map(vec![(DROP_TABLE_KEY.to_string(), Node::Str("DropTable_Obj_Heart".to_string()))]))]);
    assert!(no_drop(&mut tabled));
    assert_eq!(tabled.get("Dynamic"), Some(&Node::Map(vec![none.clone()])));
    let mut quiet: Node = Node::Map(vec![("Dynamic".to_string(), Node::Map(vec![none]))]);
    let was: Node = quiet.clone();
    assert!(!no_drop(&mut quiet));
    assert_eq!(quiet, was);
}

#[test]
fn every_named_enemy_carries_no_drop_actor_that_no_drop_would_leave_behind() {
    let Some(mut rf) = real() else { return };
    let d: &Ed = data().unwrap();
    let all: Vec<String> = files(&rf).unwrap();
    let mut seen: usize = 0;
    let mut quiet: usize = 0;
    for f in all.iter().filter(|f| f.ends_with(EXT)) {
        let hs: BS<u64> = d.placements.iter().filter(|p| p.drop.is_some() && f.starts_with(&format!("Banc/{}/", p.map))).filter_map(|p| p.hash).collect();
        if hs.is_empty() {
            continue;
        }
        let y: Byml = Byml::parse(&rf.read_zs(f).unwrap()).unwrap();
        for a in actors(&y).iter().filter(|a| hash_of(a).is_some_and(|h| hs.contains(&h))) {
            seen += 1;
            let keys: Vec<&str> = match a.get("Dynamic") {
                Some(Node::Map(m)) => m.iter().map(|e| e.0.as_str()).filter(|k| k.starts_with("Drop__")).collect(),
                _ => Vec::new(),
            };
            assert!(keys.iter().all(|k| *k == DROP_TABLE_KEY), "{f} {:016x} {keys:?}", hash_of(a).unwrap_or(0));
            quiet += usize::from(a.get("Dynamic").and_then(|x| x.get(DROP_TABLE_KEY)) == Some(&Node::Str(NO_DROP.to_string())));
        }
    }
    eprintln!("enemy items: {seen} named enemies in the maps, {quiet} already drop nothing in the game");
    assert!(seen > 0 && quiet > 0 && quiet < seen);
}

#[test]
fn every_in_place_room_edit_adds_pickups_to_matching_far_delete_and_simultaneous_groups() {
    let Some(mut rf) = real() else { return };
    let d: Ed = fixture();
    let (ok, _): (Vec<String>, BM<String, usize>) = census(&mut rf, &d);
    let items: Vec<Item> = ok.iter().map(|n| item(n)).collect();
    let mut edits: Vec<Edited> = Vec::new();
    let pl: Plan = apply_with(&mut rf, &d, &items, &mut edits, &Extra::default()).unwrap();
    let owned_in_room: Vec<&Spot> = pl.spots.iter().filter(|s| s.owned && pl.copies.iter().any(|c| c.path == c.from && c.adds.iter().any(|m| m.flag == s.flag))).collect();
    assert!(!owned_in_room.is_empty());
    let mut by_file: BM<&str, Vec<&Spot>> = BM::new();
    for s in owned_in_room {
        by_file.entry(s.file.as_str()).or_default().push(s);
    }
    let val_of = |n: &Node| -> Option<u64> {
        match n {
            Node::U64(v) => Some(*v),
            Node::I64(v) => Some(*v as u64),
            _ => None,
        }
    };
    for (file, spots) in by_file {
        let edited: &Edited = edits.iter().find(|e| e.file == file).unwrap();
        let now: Byml = Byml::parse(&edited.bytes).unwrap();
        let old: Byml = rf.read_byml(file).unwrap();
        let o_groups: Vec<&Node> = old.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]).iter().collect();
        for s in spots {
            let g: &Node = now.root.get(crate::pot_slice::twin::place::GROUPS).unwrap().as_arr().unwrap().iter().find(|g| g.get("References").and_then(|r| r.as_arr()).is_some_and(|rs| rs.iter().any(|r| r.get("Reference") == Some(&Node::U64(s.pick))))).unwrap();
            let h: u64 = hash_of(g).unwrap();
            let og: &Node = o_groups.iter().find(|x| hash_of(x) == Some(h)).copied().unwrap();
            let o_refs: BS<u64> = og.get("References").unwrap().as_arr().unwrap().iter().filter_map(|r| r.get("Reference").and_then(val_of)).collect();
            for key in crate::difficulty::ambush::GROUPS {
                let lists: &[Node] = now.root.get(key).and_then(|a| a.as_arr()).unwrap_or(&[]);
                let matched: Vec<Vec<u64>> = lists.iter().filter_map(|x| x.as_arr()).map(|a| a.iter().filter_map(val_of).collect::<Vec<u64>>()).filter(|a| a.iter().any(|x| o_refs.contains(x))).collect();
                assert_eq!(matched.len(), 1, "{file} {} {key}", s.loc);
                assert!(matched[0].contains(&s.pick), "{file} {} missing {} in {key}", s.loc, s.pick);
                assert!(matched[0].windows(2).all(|w| w[0] < w[1]), "{file} {} {key} unsorted or duplicated", s.loc);
            }
        }
    }
}
