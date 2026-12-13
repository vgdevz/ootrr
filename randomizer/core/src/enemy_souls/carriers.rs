#[cfg(test)]
mod tests {
    use std::collections::HashMap as HM;
    use std::path::PathBuf as PB;

    use crate::bfevfl::{Bf as Bn, Flow as Fw};
    use crate::boss_souls::carrier::{of as car_of, Carrier as Cr};
    use crate::boss_souls::seeds::tests::{credits_at as cred, souls_in as sin, talks as tk, writes as wr};
    use crate::boss_souls::Boss as Bs;
    use crate::byml::{Byml as By, Node as Nd};
    use crate::flow_extra::sim::{broken as brk, run as go, sim as mk, state as st_of, Scene as Sc};
    use crate::flow_sim::run::{End as En, Env as Ev, Fin as Fx, Mach as Mc, Sim as Sm};
    use crate::flow_sim::state::State as Stt;
    use crate::logic_items::ItemId as Iid;
    use crate::romfs::Romfs as Rom;
    use crate::settings::{Settings as St, Value as Va};
    use crate::slice::data::Data as Dt;
    use crate::slice::generate::{allowed as ok_at, generate_data as mkseed, GenOpts as Go, Generated as Gn};
    use crate::slice::logic::world_with as ww;
    use crate::slice::support::{plan as mkplan, Plan as Pl};
    use crate::world::World as Wd;

    pub const PLANDO: [(&str, &str, Cr); 6] = [
        ("KF Midos Top Left Chest", "Keese Soul", Cr::Chest),
        ("Kak Man on Roof", "Wolfos Soul", Cr::Gift),
        ("Kak Impas House Freestanding PoH", "Lizalfos Soul", Cr::Ground),
        ("KF Shop Right Side Top Right", "Stalfos Soul", Cr::Shop),
        ("Market GS Guard House", "Octorok Soul", Cr::Skull),
        ("Ice Cavern Iron Boots Chest", "Freezard Soul", Cr::StoryChest),
    ];
    pub const NPC_SOUL: &str = "Wallmaster Soul";

    pub fn settings() -> St {
        let mut s: St = St::default();
        s.set(crate::enemy_souls::SETTING, Va::Bool(true)).unwrap();
        s.set(crate::qol::NAVI, Va::s("everywhere")).unwrap();
        s.set(crate::slice::skulls::SETTING, Va::s(crate::slice::skulls::ALL)).unwrap();
        s.set("shuffle_shops", Va::s("deals_4")).unwrap();
        s.set("shuffle_cows", Va::Bool(true)).unwrap();
        s
    }

    fn soul(item: &str) -> &'static Bs {
        crate::enemy_souls::of_item(item).unwrap()
    }

    fn plant(d: &Dt, s: &St, want: &[(String, String)]) -> Gn {
        let es: Vec<crate::slice::plando::Entry> = want.iter().map(|(l, i)| crate::slice::plando::parse(&format!("{l}={i}")).unwrap()).collect();
        let mut g: Gn = mkseed(d, s, "enemy souls carriers", &Go { plando: es, ..Go::default() }).unwrap();
        for (loc, item) in want {
            assert_eq!(g.seed_file.placements.values().filter(|v| *v == item).count(), 1, "{item} is placed once");
            assert_eq!(g.seed_file.placements.get(loc), Some(item), "{loc}");
            g.seed_file.placements.insert(loc.clone(), item.clone());
            if let Some(e) = g.seed_file.shops.get_mut(loc) {
                e.item = item.clone();
            }
        }
        g
    }

    fn place(d: &Dt, s: &St, npc: &str) -> Gn {
        let want: Vec<(String, String)> = PLANDO.iter().map(|(l, i, _)| (l.to_string(), i.to_string())).chain(std::iter::once((npc.to_string(), NPC_SOUL.to_string()))).collect();
        plant(d, s, &want)
    }

    fn ends_well(fins: &[Fx], flag: &str, what: &str) {
        assert!(!fins.is_empty(), "{what}");
        assert_eq!(brk(fins), 0, "{what}");
        for f in fins {
            assert!(matches!(f.end, En::Done), "{what}: {:?}", f.end);
            let trace: Vec<String> = crate::flow_sim::run::lines(&f.m.log).into_iter().rev().map(|(_, t)| t).collect();
            assert_eq!(f.m.writes.get(flag).map(|v| v.as_str()), Some("true"), "{what}\n{}", trace.join("\n"));
            let others: Vec<&String> = f.m.writes.keys().filter(|k| (k.starts_with(crate::enemy_souls::souls::FLAG_PREFIX) || k.starts_with("Ootrr_BossSoul_")) && k.as_str() != flag).collect();
            assert!(others.is_empty(), "{what}: {others:?}");
        }
    }

    fn credited_in_menu(fins: &[Fx], flag: &str, what: &str) -> usize {
        assert!(!fins.is_empty(), "{what}");
        let mut hit: usize = 0;
        for f in fins {
            assert!(matches!(f.end, En::Done | En::Menu(_) | En::Loop(_) | En::Limit), "{what}: {:?}", f.end);
            let others: Vec<&String> = f.m.writes.keys().filter(|k| (k.starts_with(crate::enemy_souls::souls::FLAG_PREFIX) || k.starts_with("Ootrr_BossSoul_")) && k.as_str() != flag).collect();
            assert!(others.is_empty(), "{what}: {others:?}");
            hit += (f.m.writes.get(flag).map(|v| v.as_str()) == Some("true")) as usize;
        }
        assert!(hit > 0, "{what}: no outcome sets {flag}");
        hit
    }

    fn from_event(m: &mut Sm, f: &Fw, at: u16, set: &[(&str, &str)]) -> Vec<Fx> {
        let sc: Sc = Sc { flow: f.name.clone(), entry: f.entries[0].name.clone(), set: set.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), own: Vec::new() };
        let st: Stt = st_of(m, &sc).unwrap();
        let mut x: Mc = m.start(&sc.flow, &sc.entry, st, Ev::new()).unwrap();
        x.pc = at;
        m.explore(x)
    }

    fn granted_at<'a>(d: &Dt, flows: &'a HM<String, Fw>, loc: &str, flag: &str) -> Vec<(&'a Fw, u16)> {
        let l: &crate::flow_locations::Loc = d.flow.by_name(loc).unwrap();
        let gate: Option<crate::bfevfl::Val> = crate::flow_extra::cows::flag_of(loc).map(crate::bfevfl::Val::Str);
        let mut out: Vec<(&Fw, u16)> = Vec::new();
        for e in l.edits.iter().filter(|e| e.role == "grant" || e.role == "offer") {
            let stem: &str = e.file.trim_end_matches(".bfevfl");
            for f in flows.values().filter(|f| f.name == stem || f.events.get(e.index).is_some_and(|x| x.name == e.event)) {
                let found: Option<usize> = match &gate {
                    Some(v) => f.events.iter().position(|x| matches!(x.kind, crate::bfevfl::Kind::Action { .. }) && x.kind.params().and_then(|c| c.get("GameDataName")) == Some(v)),
                    None if f.events.get(e.index).is_some_and(|x| x.name == e.event) => Some(e.index),
                    None => f.events.iter().position(|x| x.name == e.event),
                };
                let Some(at) = found else { continue };
                if sin(&wr(f, at as u16, &[], &[])) == vec![flag.to_string()] {
                    out.push((f, at as u16));
                }
            }
        }
        out
    }

    fn simulated(d: &Dt, m: &mut Sm, flows: &HM<String, Fw>, loc: &str, item: &str, c: Cr) -> usize {
        let bs: &Bs = soul(item);
        let mut runs: usize = 0;
        match c {
            Cr::Gift => {
                let hits: Vec<(&Fw, u16)> = granted_at(d, flows, loc, bs.flag);
                assert!(!hits.is_empty(), "{loc} does not credit {}", bs.flag);
                for (f, at) in hits {
                    ends_well(&from_event(m, f, at, &[]), bs.flag, &format!("{loc} {} event {at}", f.name));
                    runs += 1;
                }
            }
            Cr::Ground => {
                let pack: String = crate::dungeon_packs::of(d, item).unwrap().name();
                for (stem, i, _) in crate::dungeon_packs::GETS {
                    let f: &Fw = flows.get(stem).unwrap();
                    ends_well(&from_event(m, f, i as u16, &[(crate::dungeon_packs::PICKED, pack.as_str())]), bs.flag, &format!("{loc} {stem} picked {pack}"));
                    let other: Vec<Fx> = from_event(m, f, i as u16, &[(crate::dungeon_packs::PICKED, "Obj_Rupee_Green")]);
                    assert_eq!(brk(&other), 0, "{loc} {stem}");
                    assert!(other.iter().all(|x| x.m.writes.keys().all(|k| sin(&[k.clone()]).is_empty())), "{loc} {stem}: a rupee sets a soul");
                    runs += 1;
                }
            }
            Cr::Shop => {
                let pack: String = crate::dungeon_packs::of(d, item).unwrap().name();
                let f: &Fw = flows.get("DisplayShop").unwrap();
                let asks: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(f.events[i].kind, crate::bfevfl::Kind::Switch { .. }) && f.events[i].kind.params().and_then(|c| c.get("Value")) == Some(&crate::bfevfl::Val::Str(pack.clone()))).collect();
                assert_eq!(asks.len(), crate::dungeon_packs::SHOP_GRANTS, "{loc}");
                for a in asks {
                    let fins: Vec<Fx> = from_event(m, f, a as u16, &[(crate::dungeon_packs::ON_SALE, pack.as_str())]);
                    let hit: usize = credited_in_menu(&fins, bs.flag, &format!("{loc} DisplayShop event {a}"));
                    eprintln!("{loc}: DisplayShop event {a}, {} outcomes, {hit} set {}, {} stop at the shop's own menu loop or the path limit", fins.len(), bs.flag, brk(&fins));
                    runs += 1;
                }
            }
            Cr::Skull => {
                let p: crate::slice::key_spots::Pick = crate::slice::key_spots::dungeon_pick(d, item).unwrap();
                let kit: String = crate::pickup_pack::kit::name_of(&p.pack);
                let sc: Sc = Sc { flow: "GetPouchContent".to_string(), entry: "OOTRRKeySweep".to_string(), set: Vec::new(), own: Vec::new() };
                let mut st: Stt = st_of(m, &sc).unwrap();
                st.grants.insert(kit.clone(), 1);
                let owning: Mc = m.start(&sc.flow, &sc.entry, st, Ev::new()).unwrap();
                ends_well(&m.explore(owning), bs.flag, &format!("{loc} sweep owning {kit}"));
                let none: Vec<Fx> = go(m, &sc).unwrap();
                assert_eq!(brk(&none), 0, "{loc}");
                assert!(none.iter().all(|x| !x.m.writes.contains_key(bs.flag)), "{loc}: the sweep credits {} without {kit}", bs.flag);
                runs += 1;
            }
            Cr::Npc => {
                let hits: Vec<(&Fw, u16)> = granted_at(d, flows, loc, bs.flag);
                assert!(!hits.is_empty(), "{loc} does not credit {}", bs.flag);
                for (f, at) in hits {
                    ends_well(&from_event(m, f, at, &[]), bs.flag, &format!("{loc} {} event {at}", f.name));
                    runs += 1;
                }
            }
            k => panic!("{} is not simulated here", k.name()),
        }
        runs
    }

    #[test]
    fn enemy_souls_at_every_carrier_kind_set_exactly_their_flag_and_the_mod_loads() {
        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Dt = Dt::load().unwrap();
        let s: St = settings();
        let p: Pl = mkplan(&s).unwrap();
        assert!(p.enemy_souls && !p.souls.on());
        let w: Wd = ww(&d, &p.logic()).unwrap();
        let it: Iid = w.item(NPC_SOUL).unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(&d, &w, &p);
        let npc: String = pk.free.iter().map(|l| w.locs[*l].name.clone()).find(|n| car_of(&d, n) == Some(Cr::Npc) && ok_at(&d, &w, &p, it, w.loc(n).unwrap())).unwrap();
        for (l, _, c) in PLANDO {
            assert_eq!(car_of(&d, l), Some(c), "{l}");
        }
        let g: Gn = place(&d, &s, &npc);
        for (l, i, _) in PLANDO {
            assert_eq!(g.seed_file.placements[l], i);
        }
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/enemy_souls_carriers");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-enemy-souls", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Rom = Rom::open(&r).unwrap();
        let mut flows: HM<String, Fw> = HM::new();
        for e in std::fs::read_dir(romfs.join("Event/EventFlow")).unwrap() {
            let path: PB = e.unwrap().path();
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&path).unwrap()).unwrap();
            for f in Bn::parse(&raw).unwrap().flows {
                flows.insert(f.name.clone(), f);
            }
        }
        let mut m: Sm = mk(&r, flows.clone()).unwrap();
        for (loc, item, c) in PLANDO {
            let bs: &Bs = soul(item);
            match c {
                Cr::StoryChest => {
                    let wraps: Vec<(&str, &str, Vec<String>, Vec<String>)> =
                        flows.values().flat_map(|f| f.entries.iter().filter(|e| e.name.starts_with("KeyCredit_")).map(move |e| (f.name.as_str(), e.name.as_str(), sin(&wr(f, e.main, &[], &[])), tk(f, e.main)))).collect();
                    let mine: Vec<&(&str, &str, Vec<String>, Vec<String>)> = wraps.iter().filter(|(_, _, w, _)| *w == vec![bs.flag.to_string()]).collect();
                    assert!(!mine.is_empty() && mine.iter().all(|x| x.3.is_empty()), "{loc}: {wraps:?}");
                    assert!(wraps.iter().all(|x| x.2.len() <= 1));
                    for (fl, en, _, _) in mine {
                        let fins: Vec<Fx> = go(&mut m, &Sc { flow: fl.to_string(), entry: en.to_string(), set: Vec::new(), own: Vec::new() }).unwrap();
                        ends_well(&fins, bs.flag, &format!("{loc} {fl} {en}"));
                    }
                }
                _ => {
                    cred(&d, &r, &romfs, loc, item, c);
                    if c != Cr::Chest {
                        let runs: usize = simulated(&d, &mut m, &flows, loc, item, c);
                        assert!(runs > 0, "{loc}");
                        eprintln!("{loc}: {} simulated from {runs} start(s), no outcome sets another soul and at least one sets {}", c.name(), bs.flag);
                    }
                }
            }
            if c == Cr::Chest {
                for stem in ["Dm_SY_Treasurebox", "Dm_SY_TreasureboxSmall"] {
                    let entry: String = crate::boss_souls::chest::entry_name(bs.tag);
                    let fins: Vec<Fx> = go(&mut m, &Sc { flow: stem.to_string(), entry: entry.clone(), set: Vec::new(), own: Vec::new() }).unwrap();
                    ends_well(&fins, bs.flag, &format!("{loc} {stem} {entry}"));
                    eprintln!("{loc}: {stem} {entry} simulated, {} outcomes, each sets only {}", fins.len(), bs.flag);
                }
            }
            eprintln!("{loc}: {} credits exactly {}", c.name(), bs.flag);
        }
        let deku: &Bs = soul(NPC_SOUL);
        let runs: usize = simulated(&d, &mut m, &flows, &npc, NPC_SOUL, Cr::Npc);
        assert!(runs > 0, "{npc} does not credit {}", deku.flag);
        eprintln!("{npc}: NPC with its own events simulated from {runs} start(s), credits exactly {}", deku.flag);
        let read = |rf: &mut Rom, path: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(romfs.join(path)).unwrap()).unwrap() };
        let langs: Vec<String> = crate::hints::languages(&mut rf).unwrap();
        assert!(!langs.is_empty());
        for lang in &langs {
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&read(&mut rf, lang)).unwrap();
            let names: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
            for item in ["Keese Soul", "Wolfos Soul", "Freezard Soul", NPC_SOUL] {
                let n: String = crate::boss_souls::tbox::name(soul(item).tag);
                let said: String = crate::msbt::to_markup(&names.text(&format!("{n}_GetMessage")).unwrap_or_else(|e| panic!("{lang} {n}: {e}")));
                assert_eq!(said, soul(item).text, "{lang} {n}");
                assert_eq!(crate::msbt::to_markup(&names.text(&format!("{n}_Name")).unwrap()), soul(item).shown(), "{lang} {n}");
            }
            for item in ["Lizalfos Soul", "Stalfos Soul"] {
                let pack: String = crate::dungeon_packs::of(&d, item).unwrap().name();
                assert_eq!(crate::msbt::to_markup(&names.text(&format!("{pack}_GetMessage")).unwrap_or_else(|e| panic!("{lang} {pack}: {e}"))), soul(item).text, "{lang} {pack}");
                let shown: String = crate::msbt::to_markup(&names.text(&format!("{pack}_Name")).unwrap());
                assert!(shown.contains(&soul(item).shown()), "{lang} {shown}");
            }
        }
        eprintln!("{} language archives carry the soul texts", langs.len());
        crate::boss_souls::verify::check(&g.seed_file, &r, &b.root).unwrap();
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none(), "flow-loads: an edited event calls a flow its row does not load");
        let list: By = By::parse(&read(&mut rf, crate::chest_slot::LIST)).unwrap();
        let vanilla: By = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let bools = |y: &By| -> Vec<Nd> { y.root.get("Data").and_then(|d| d.get("Bool")).and_then(Nd::as_arr).unwrap().to_vec() };
        let (new, old): (Vec<Nd>, Vec<Nd>) = (bools(&list), bools(&vanilla));
        for f in crate::enemy_souls::souls::flags(true) {
            assert_eq!(new.iter().filter(|n| **n == crate::ap::saved::row(&f)).count(), 1, "{f}");
            assert!(!old.contains(&crate::ap::saved::row(&f)), "{f}");
        }
        assert!(!new.iter().any(|n| crate::boss_souls::flags(crate::boss_souls::Mode::All).iter().any(|f| *n == crate::ap::saved::row(f))), "boss soul flags stay out with boss souls off");
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn boss_souls_and_enemy_souls_together_keep_48_flag_rows_in_one_list_and_stage_both_chest_entries() {
        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Dt = Dt::load().unwrap();
        let mut s: St = settings();
        crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        let p: Pl = mkplan(&s).unwrap();
        assert!(p.enemy_souls && p.souls.on());
        let pair: [(&str, &str); 2] = [("KF Midos Top Left Chest", "Keese Soul"), ("KF Midos Top Right Chest", "Barinade Soul")];
        let want: Vec<(String, String)> = pair.iter().map(|(l, i)| (l.to_string(), i.to_string())).collect();
        for (l, _) in pair {
            assert_eq!(car_of(&d, l), Some(Cr::Chest), "{l}");
        }
        let g: Gn = plant(&d, &s, &want);
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/enemy_souls_both_kinds");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-both-souls", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Rom = Rom::open(&r).unwrap();
        let read = |rf: &mut Rom, path: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(romfs.join(path)).unwrap()).unwrap() };
        let list: By = By::parse(&read(&mut rf, crate::chest_slot::LIST)).unwrap();
        let vanilla: By = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let bools = |y: &By| -> Vec<Nd> { y.root.get("Data").and_then(|d| d.get("Bool")).and_then(Nd::as_arr).unwrap().to_vec() };
        let (new, old): (Vec<Nd>, Vec<Nd>) = (bools(&list), bools(&vanilla));
        let boss: Vec<String> = crate::boss_souls::flags(crate::boss_souls::Mode::All);
        let enemy: Vec<String> = crate::enemy_souls::souls::flags(true);
        assert_eq!((boss.len(), enemy.len()), (9, 39));
        for f in boss.iter().chain(enemy.iter()) {
            assert_eq!(new.iter().filter(|n| **n == crate::ap::saved::row(f)).count(), 1, "{f}");
            assert!(!old.contains(&crate::ap::saved::row(f)), "{f}");
        }
        let rows: usize = new.iter().filter(|n| boss.iter().chain(enemy.iter()).any(|f| **n == crate::ap::saved::row(f))).count();
        assert_eq!(rows, 48);
        let mut flows: HM<String, Fw> = HM::new();
        for stem in ["Dm_SY_Treasurebox", "Dm_SY_TreasureboxSmall"] {
            let raw: Vec<u8> = read(&mut rf, &format!("Event/EventFlow/{stem}.bfevfl.zs"));
            let f: Fw = Bn::parse(&raw).unwrap().flows.into_iter().find(|f| f.name == stem).unwrap();
            let staged: Vec<&str> = f.entries.iter().map(|e| e.name.as_str()).filter(|n| n.starts_with(crate::boss_souls::chest::ENTRY)).collect();
            for tag in [soul("Keese Soul").tag, crate::boss_souls::of_item("Barinade Soul").unwrap().tag] {
                assert!(staged.contains(&crate::boss_souls::chest::entry_name(tag).as_str()), "{stem} lacks {tag}: {staged:?}");
            }
            flows.insert(stem.to_string(), f);
        }
        let mut m: Sm = mk(&r, flows).unwrap();
        for (stem, tag, flag) in [("Dm_SY_Treasurebox", soul("Keese Soul").tag, soul("Keese Soul").flag), ("Dm_SY_Treasurebox", crate::boss_souls::of_item("Barinade Soul").unwrap().tag, crate::boss_souls::of_item("Barinade Soul").unwrap().flag)] {
            let fins: Vec<Fx> = go(&mut m, &Sc { flow: stem.to_string(), entry: crate::boss_souls::chest::entry_name(tag), set: Vec::new(), own: Vec::new() }).unwrap();
            ends_well(&fins, flag, &format!("{stem} {tag}"));
        }
        crate::boss_souls::verify::check(&g.seed_file, &r, &b.root).unwrap();
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn enemy_souls_each_get_a_figure_chest_content_from_their_enemy_book_page() {
        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let base: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/enemy_souls_tbox");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut rf: Rom = Rom::open(&r).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for b in &crate::enemy_souls::souls::SOULS {
            let one: PB = base.join(b.tag);
            std::fs::create_dir_all(&one).unwrap();
            if let Err(e) = crate::boss_souls::tbox::stage(&mut rf, &one, &std::collections::BTreeSet::from([b.tag])) {
                bad.push(format!("{} {}: {e}", b.tag, b.dict));
            }
        }
        assert!(bad.is_empty(), "{} of 39 figures fail:\n{}", bad.len(), bad.join("\n"));
        let tags: std::collections::BTreeSet<&'static str> = crate::enemy_souls::souls::SOULS.iter().map(|b| b.tag).collect();
        let made: Vec<String> = crate::boss_souls::tbox::stage(&mut rf, &base, &tags).unwrap();
        assert_eq!(made.len(), 39);
        crate::boss_souls::tbox::check(&mut rf, &base, &made).unwrap();
        let req: Vec<String> = crate::required::list(&Dt::load().unwrap());
        for b in &crate::enemy_souls::souls::SOULS {
            let pack: String = crate::soul_model::dict_pack(b.dict);
            assert!(!rf.read(&pack).unwrap().is_empty(), "{pack}");
            assert!(req.contains(&pack), "{pack} is not in the required list");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_souls_off_places_no_soul_and_keeps_the_default_seeds() {
        let d: Dt = Dt::load().unwrap();
        for n in 0..3 {
            let a: Gn = mkseed(&d, &St::default(), &format!("enemy souls off {n}"), &Go::default()).unwrap();
            let mut s: St = St::default();
            s.set(crate::enemy_souls::SETTING, Va::Bool(false)).unwrap();
            let b: Gn = mkseed(&d, &s, &format!("enemy souls off {n}"), &Go::default()).unwrap();
            assert_eq!(a.seed_file.placements, b.seed_file.placements);
            assert_eq!(a.report, b.report);
            assert!(a.seed_file.placements.values().all(|i| !crate::enemy_souls::is_item(i)));
            assert!(crate::boss_souls::tbox::wanted(&d, &a.seed_file).is_empty());
        }
        let s: St = settings();
        let p: Pl = mkplan(&s).unwrap();
        let w: Wd = ww(&d, &p.logic()).unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(&d, &w, &p);
        let it: Iid = w.item("Keese Soul").unwrap();
        let on: usize = pk.free.iter().filter(|l| ok_at(&d, &w, &p, it, **l)).count();
        let lost: usize = pk.free.iter().filter(|l| crate::boss_souls::carrier::lost(&d, &w.locs[**l].name) && ok_at(&d, &w, &p, it, **l)).count();
        assert!(on > 0 && lost == 0, "{on} {lost}");
    }
}
