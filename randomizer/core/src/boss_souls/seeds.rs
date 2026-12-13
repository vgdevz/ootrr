#[cfg(test)]
pub mod tests {
    use std::collections::BTreeMap as BM;

    use crate::boss_souls::carrier::{lost, of, Carrier};
    use crate::boss_souls::{is_item, Mode, NOTE, SETTING};
    use crate::logic_items::ItemId;
    use crate::search::explore;
    use crate::settings::presets::{builtin, Preset};
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::generate::{allowed, generate_data, prepare, GenOpts, Generated, Prep};
    use crate::slice::logic::world_with;
    use crate::slice::support::{plan, Plan};
    use crate::world::{LocId, Placement, World};

    pub fn on(base: &Settings, m: Mode) -> Settings {
        let mut s: Settings = base.clone();
        crate::boss_souls::set(&mut s, m).unwrap();
        if s.text(crate::qol::NAVI).is_ok_and(|v| v == "off") {
            s.set(crate::qol::NAVI, Value::s("dungeons")).unwrap();
        }
        s
    }

    fn placed(d: &Data, s: &Settings, g: &Generated, plando: &[crate::slice::plando::Entry]) -> Prep {
        let seed: &str = &g.seed_file.seed;
        let aged: Settings = crate::start_age::settle(s, seed).unwrap();
        let settled: Option<crate::ganon_trials::Settled> = crate::ganon_trials::settle(&aged, seed).unwrap();
        let s: &Settings = settled.as_ref().map(|t| &t.settings).unwrap_or(&aged);
        let mut pr: Prep = prepare(d, s, seed, plando).unwrap();
        for (loc, item) in &g.seed_file.placements {
            let l: LocId = pr.w.loc(loc).unwrap();
            let it: ItemId = pr.w.item(item).unwrap();
            pr.base.put(l, it);
        }
        pr
    }

    pub fn check(d: &Data, s: &Settings, g: &Generated, full: bool, by: &mut BM<Carrier, usize>) -> bool {
        check_with(d, s, g, &[], full, by)
    }

    fn check_with(d: &Data, s: &Settings, g: &Generated, plando: &[crate::slice::plando::Entry], full: bool, by: &mut BM<Carrier, usize>) -> bool {
        let pr: Prep = placed(d, s, g, plando);
        let (p, w, pl): (&Plan, &World, &Placement) = (&pr.p, &pr.w, &pr.base);
        let gd: &Data = pr.owned.as_ref().unwrap_or(d);
        let souls: Vec<(&str, &str)> = g.seed_file.placements.iter().filter(|(_, i)| is_item(i)).map(|(l, i)| (l.as_str(), i.as_str())).collect();
        assert_eq!(souls.len(), p.souls.bosses().len(), "{souls:?}");
        for b in p.souls.bosses() {
            assert_eq!(souls.iter().filter(|x| x.1 == b.item).count(), 1, "{}", b.item);
        }
        let junk: ItemId = w.item("Rupees (5)").unwrap();
        for (loc, item) in &souls {
            assert!(!lost(d, loc), "{item} at {loc} can be lost");
            let c: Carrier = of(d, loc).unwrap_or_else(|| panic!("{item} at {loc} has no carrier"));
            *by.entry(c).or_default() += 1;
            let l: LocId = w.loc(loc).unwrap();
            assert!(allowed(gd, w, p, w.item(item).unwrap(), l), "{item} at {loc}");
        }
        assert_eq!(g.report.contains(NOTE), p.souls.dungeons());
        assert_eq!(g.report.contains(crate::boss_souls::GANON_NOTE), p.souls.ganon());
        // No Logic opens every rule, so neither the win nor a soul gating its boss can be traced.
        if p.no_logic {
            return false;
        }
        let won: bool = explore(w, pl, &[]).won();
        assert!(won || !full, "the seed cannot be won");
        if !won {
            return false;
        }
        for (loc, item) in &souls {
            let l: LocId = w.loc(loc).unwrap();
            let mut less: Placement = pl.clone();
            less.put(l, junk);
            assert!(explore(w, &less, &[]).loc_access(l), "{item} at {loc} needs itself");
            let b: &crate::boss_souls::Boss = crate::boss_souls::of_item(item).unwrap();
            let boss: LocId = w.loc(if b.table == crate::boss_souls::LOCATIONS { b.event } else { b.name }).unwrap();
            assert!(!explore(w, &less, &[]).loc_access(boss), "{} is reachable without its soul", b.name);
            if b.tag == "Ganon" {
                assert!(!explore(w, &less, &[]).won(), "the seed is won without Ganondorf's soul");
            }
        }
        true
    }

    #[test]
    fn default_settings_with_souls_place_each_soul_once_before_its_boss() {
        let d: Data = Data::load().unwrap();
        let mut by: BM<Carrier, usize> = BM::new();
        for m in [Mode::Dungeons, Mode::Ganon, Mode::All] {
            let s: Settings = on(&Settings::default(), m);
            for n in 0..4 {
                let g: Generated = generate_data(&d, &s, &format!("boss souls {} {n}", m.id()), &GenOpts { spoiler: true, ..GenOpts::default() }).unwrap();
                assert!(check(&d, &s, &g, true, &mut by));
                let sp: &str = g.spoiler.as_deref().unwrap();
                for b in m.bosses() {
                    assert!(sp.contains(b.item), "the spoiler names {}", b.item);
                }
            }
        }
        eprintln!("souls by carrier over 12 default seeds: {by:?}");
    }

    #[test]
    fn souls_generate_with_the_dungeon_entrances_shuffled() {
        let d: Data = Data::load().unwrap();
        let mut by: BM<Carrier, usize> = BM::new();
        let mut failed: Vec<String> = Vec::new();
        let mut total: usize = 0;
        for m in [Mode::Dungeons, Mode::All] {
            let mut s: Settings = on(&Settings::default(), m);
            s.set(crate::entr::mode::SETTING, Value::s("dungeons")).unwrap();
            for n in 0..3 {
                total += 1;
                match generate_data(&d, &s, &format!("souls entrances {} {n}", m.id()), &GenOpts::default()) {
                    Ok(g) => {
                        assert!(!g.seed_file.entrances.is_empty(), "no entrance moved");
                        check(&d, &s, &g, false, &mut by);
                    }
                    Err(e) => failed.push(format!("{} {n}: {e}", m.id())),
                }
            }
        }
        eprintln!("souls with shuffled entrances: {} of {total} seeds failed", failed.len());
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn every_builtin_preset_generates_with_souls_on_with_and_without_chests() {
        let d: Data = Data::load().unwrap();
        let ps: Vec<Preset> = builtin().unwrap();
        assert!(!ps.is_empty());
        let mut done: usize = 0;
        let mut traced: usize = 0;
        let mut refused: usize = 0;
        let mut by: BM<Carrier, usize> = BM::new();
        for p in &ps {
            let base: Settings = p.apply(&Settings::default()).unwrap();
            for chests in [None, Some("off")] {
                let mut s: Settings = on(&base, Mode::All);
                if let Some(c) = chests {
                    s.set("shuffle_chests", Value::s(c)).unwrap();
                }
                if let Err(e) = plan(&s) {
                    eprintln!("{} chests {chests:?}: the preset itself is refused, {e}", p.id);
                    assert!(chests.is_some(), "{}", p.id);
                    let mut bare: Settings = base.clone();
                    bare.set("shuffle_chests", Value::s("off")).unwrap();
                    assert_eq!(plan(&bare).err().map(|x| x.to_string()), Some(e.to_string()), "{}", p.id);
                    continue;
                }
                for n in 0..2 {
                    let g: Generated = match generate_data(&d, &s, &format!("souls {} {chests:?} {n}", p.id), &GenOpts::default()) {
                        Ok(g) => g,
                        Err(e) if chests.is_some() && e.to_string().contains(crate::boss_souls::pool::SHORT) => {
                            eprintln!("{} chests {chests:?}: refused cleanly, {e}", p.id);
                            refused += 1;
                            break;
                        }
                        Err(e) => panic!("{} chests {chests:?} {n}: {e}", p.id),
                    };
                    let deep: bool = check(&d, &s, &g, false, &mut by);
                    traced += deep as usize;
                    eprintln!("{} chests {chests:?} seed {n}: {}", p.id, if deep { "each soul reachable without itself, each boss out of reach without its soul" } else { "this test cannot rebuild the preset's world, the generator's own logic check covers it" });
                }
                done += 1;
            }
        }
        eprintln!("{done} preset runs with souls, {refused} of them refused cleanly for want of junk with chests off, {traced} seeds traced in full, souls by carrier {by:?}");
        assert!(done >= ps.len(), "{done} of {}", 2 * ps.len());
        assert!(refused < ps.len(), "every preset refuses the souls with chests off");
        assert!(by.keys().filter(|c| **c != Carrier::Chest).count() >= 2, "souls also land outside chests: {by:?}");
    }

    #[test]
    fn with_chests_off_the_souls_land_at_other_carriers() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = on(&Settings::default(), Mode::All);
        s.set("shuffle_chests", Value::s("off")).unwrap();
        let e: String = generate_data(&d, &s, "souls no chests no junk", &GenOpts::default()).unwrap_err().to_string();
        assert!(e.contains(crate::boss_souls::pool::SHORT), "{e}");
        s.set("shuffle_freestanding_items", Value::s("all")).unwrap();
        let mut by: BM<Carrier, usize> = BM::new();
        for n in 0..3 {
            let g: Generated = generate_data(&d, &s, &format!("souls no chests {n}"), &GenOpts::default()).unwrap_or_else(|e| panic!("seed {n}: {e}"));
            assert!(check(&d, &s, &g, true, &mut by));
        }
        eprintln!("chests off, souls by carrier: {by:?}");
        assert!(!by.contains_key(&Carrier::Chest));
    }

    #[test]
    fn souls_silver_rupees_and_adult_trade_shuffle_share_the_pool() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = on(&Settings::default(), Mode::Dungeons);
        s.set(crate::slice::silver::SETTING, Value::Bool(true)).unwrap();
        s.set("adult_trade_shuffle", Value::Bool(true)).unwrap();
        let mut by: BM<Carrier, usize> = BM::new();
        for n in 0..2 {
            let g: Generated = generate_data(&d, &s, &format!("souls silver trade {n}"), &GenOpts::default()).unwrap_or_else(|e| panic!("seed {n}: {e}"));
            check(&d, &s, &g, false, &mut by);
            let silver: usize = g.seed_file.placements.values().filter(|i| crate::slice::silver::is_item(i)).count();
            assert_eq!(silver, 25, "seed {n}");
            let acts: BM<String, String> = crate::slice::chest_targets::actors_for(&d, &g.seed_file).unwrap_or_else(|e| panic!("seed {n}: {e}"));
            assert!(!acts.is_empty());
        }
    }

    #[test]
    fn every_chest_setting_generates_with_souls() {
        let d: Data = Data::load().unwrap();
        for (chests, keys) in [("all", "dungeon"), ("all", "keysanity"), ("dungeons", "dungeon"), ("overworld", "vanilla"), ("off", "dungeon")] {
            let mut s: Settings = on(&Settings::default(), Mode::All);
            s.set("shuffle_chests", Value::s(chests)).unwrap();
            if chests == "off" {
                s.set("shuffle_freestanding_items", Value::s("all")).unwrap();
            }
            s.set("shuffle_smallkeys", Value::s(keys)).unwrap();
            let g: Generated = generate_data(&d, &s, &format!("souls spare {chests} {keys}"), &GenOpts::default()).unwrap_or_else(|e| panic!("{chests} {keys}: {e}"));
            let mut by: BM<Carrier, usize> = BM::new();
            check(&d, &s, &g, false, &mut by);
            crate::slice::chest_targets::actors_for(&d, &g.seed_file).unwrap_or_else(|e| panic!("{chests} {keys}: {e}"));
        }
    }

    #[test]
    fn off_keeps_the_default_seeds() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let a: Generated = generate_data(&d, &Settings::default(), &format!("souls off {n}"), &GenOpts::default()).unwrap();
            let mut s: Settings = Settings::default();
            s.set(SETTING, Value::s("off")).unwrap();
            let b: Generated = generate_data(&d, &s, &format!("souls off {n}"), &GenOpts::default()).unwrap();
            assert_eq!(a.seed_file.placements, b.seed_file.placements);
            assert_eq!(a.report, b.report);
            assert!(a.seed_file.placements.values().all(|i| !is_item(i)));
        }
    }

    pub const PLANDO: [(&str, &str, Carrier); 5] = [
        ("KF Midos Top Left Chest", "Queen Gohma Soul", Carrier::Chest),
        ("Kak Man on Roof", "Twinrova Soul", Carrier::Gift),
        ("Kak Impas House Freestanding PoH", "Barinade Soul", Carrier::Ground),
        ("KF Shop Right Side Top Right", "Phantom Ganon Soul", Carrier::Shop),
        ("Market GS Guard House", "Volvagia Soul", Carrier::Skull),
    ];

    pub fn plando_settings() -> Settings {
        let mut s: Settings = on(&Settings::default(), Mode::All);
        s.set(crate::slice::skulls::SETTING, Value::s(crate::slice::skulls::ALL)).unwrap();
        s.set("shuffle_shops", Value::s("deals_4")).unwrap();
        s
    }

    fn plando_entries() -> Vec<crate::slice::plando::Entry> {
        PLANDO.iter().map(|(l, i, _)| crate::slice::plando::parse(&format!("{l}={i}")).unwrap()).collect()
    }

    pub fn plando_seed(d: &Data) -> Generated {
        let s: Settings = plando_settings();
        generate_data(d, &s, "souls plando", &GenOpts { plando: plando_entries(), ..GenOpts::default() }).unwrap()
    }

    #[test]
    fn a_plando_puts_one_soul_at_each_carrier_family_and_is_refused_where_a_soul_can_be_lost() {
        let d: Data = Data::load().unwrap();
        let s: Settings = plando_settings();
        let g: Generated = plando_seed(&d);
        for (l, i, c) in PLANDO {
            assert_eq!(of(&d, l), Some(c), "{l}");
            assert_eq!(g.seed_file.placements[l], i);
        }
        let w: std::collections::BTreeSet<&'static str> = crate::boss_souls::tbox::wanted(&d, &g.seed_file);
        assert!(w.contains("Gohma") && w.contains("Twinrova"), "{w:?}");
        assert!(["Barinade", "Phantom", "Volvagia"].iter().all(|t| !w.contains(t)), "{w:?}");
        let off: Generated = generate_data(&d, &Settings::default(), "souls off", &GenOpts::default()).unwrap();
        assert!(crate::boss_souls::tbox::wanted(&d, &off.seed_file).is_empty());
        let mut by: BM<Carrier, usize> = BM::new();
        assert!(check_with(&d, &s, &g, &plando_entries(), true, &mut by));
        let mut pots: Settings = s.clone();
        pots.set("shuffle_pots", Value::s("all")).unwrap();
        let p: Plan = plan(&pots).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(&d, &w, &p);
        let pot: &str = pk.free.iter().map(|l| w.locs[*l].name.as_str()).find(|n| lost(&d, n)).unwrap();
        let bad: Vec<crate::slice::plando::Entry> = vec![crate::slice::plando::parse(&format!("{pot}=Queen Gohma Soul")).unwrap()];
        assert!(generate_data(&d, &pots, "souls plando pot", &GenOpts { plando: bad, ..GenOpts::default() }).is_err(), "{pot}");
        let song: Vec<crate::slice::plando::Entry> = vec![crate::slice::plando::parse("Song from Saria=Queen Gohma Soul").unwrap()];
        assert!(generate_data(&d, &s, "souls plando song", &GenOpts { plando: song, ..GenOpts::default() }).is_err());
    }

    fn text_of(c: &Option<crate::bfevfl::Cont>, k: &str) -> Option<String> {
        c.as_ref()?.items.iter().find(|(x, _)| x == k).and_then(|(_, v)| match v {
            crate::bfevfl::Val::Str(s) => Some(s.clone()),
            _ => None,
        })
    }

    pub fn writes(f: &crate::bfevfl::Flow, from: u16, set: &[(&str, &str)], owned: &[&str]) -> Vec<String> {
        use crate::bfevfl::Kind as Ev;
        let mut out: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut seen: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
        let mut todo: Vec<u16> = vec![from];
        while let Some(at) = todo.pop() {
            if at == crate::bfevfl::flow::NONE || usize::from(at) >= f.events.len() || !seen.insert(at) {
                continue;
            }
            let e: &crate::bfevfl::Event = &f.events[usize::from(at)];
            match &e.kind {
                Ev::Action { next, params, actor, act } => {
                    let a: &crate::bfevfl::Actor = &f.actors[usize::from(*actor)];
                    if a.actions[usize::from(*act)] == crate::dungeon_credit::SET {
                        out.insert(text_of(params, "GameDataName").unwrap_or_default());
                    }
                    todo.push(*next);
                }
                Ev::Sub { next, .. } | Ev::Join { next } => todo.push(*next),
                Ev::Fork { join, forks } => todo.extend(std::iter::once(*join).chain(forks.iter().copied())),
                Ev::Switch { cases, params, .. } => {
                    let known: Option<bool> = match (text_of(params, "GameDataName"), text_of(params, "Value"), text_of(params, "Actor")) {
                        (Some(n), Some(v), _) if n == crate::dungeon_packs::PICKED || n == crate::dungeon_packs::ON_SALE => Some(set.iter().any(|(k, x)| *k == n && *x == v)),
                        (_, _, Some(a)) if a.starts_with(crate::slice::key_spots::DUNGEON_PREFIX) => Some(owned.contains(&a.as_str())),
                        _ => None,
                    };
                    match known {
                        Some(hit) => {
                            let want: u32 = if hit { 0 } else { 1 };
                            todo.extend(cases.iter().filter(|c| c.val == want).map(|c| c.ev));
                        }
                        None => todo.extend(cases.iter().map(|c| c.ev)),
                    }
                }
                Ev::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                Ev::Label { .. } => {}
            }
        }
        out.into_iter().collect()
    }

    pub fn talks(f: &crate::bfevfl::Flow, from: u16) -> Vec<String> {
        use crate::bfevfl::Kind as Ev;
        let mut out: Vec<String> = Vec::new();
        let mut seen: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
        let mut todo: Vec<u16> = vec![from];
        while let Some(at) = todo.pop() {
            if at == crate::bfevfl::flow::NONE || usize::from(at) >= f.events.len() || !seen.insert(at) {
                continue;
            }
            match &f.events[usize::from(at)].kind {
                Ev::Action { next, params, .. } => {
                    out.extend(text_of(params, "MessageId"));
                    todo.push(*next);
                }
                Ev::Sub { next, .. } | Ev::Join { next } => todo.push(*next),
                Ev::Switch { cases, .. } | Ev::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                Ev::Fork { join, forks } => {
                    todo.extend(forks.iter().copied());
                    todo.push(*join);
                }
                Ev::Label { .. } => {}
            }
        }
        out
    }

    pub fn souls_in(w: &[String]) -> Vec<String> {
        w.iter().filter(|n| n.starts_with("Ootrr_BossSoul_") || n.starts_with(crate::enemy_souls::souls::FLAG_PREFIX)).cloned().collect()
    }

    pub fn credits_at(d: &Data, r: &std::path::Path, romfs: &std::path::Path, loc: &str, item: &str, c: Carrier) {
        use crate::bfevfl::{Bf, Flow};
        use crate::byml::{Byml, Node};
        use crate::romfs::Romfs;

        let mut rf: Romfs = Romfs::open(r).unwrap();
        let read = |rf: &mut Romfs, path: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(romfs.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap() };
        let flow = |rf: &mut Romfs, stem: &str| -> Flow {
            let bf: Bf = Bf::parse(&read(rf, &format!("Event/EventFlow/{stem}.bfevfl.zs"))).unwrap();
            bf.flows.iter().find(|f| f.name == stem).cloned().unwrap_or_else(|| bf.flows[0].clone())
        };
        let bs: &crate::boss_souls::Boss = crate::boss_souls::of_item(item).unwrap();
        let want: Vec<String> = vec![bs.flag.to_string()];
        match c {
            Carrier::Chest => {
                for stem in ["Dm_SY_Treasurebox", "Dm_SY_TreasureboxSmall"] {
                    let f: Flow = flow(&mut rf, stem);
                    let e: &crate::bfevfl::Entry = f.entries.iter().find(|e| e.name == crate::boss_souls::chest::entry_name(bs.tag)).unwrap();
                    assert_eq!(souls_in(&writes(&f, e.main, &[], &[])), want, "{loc} {stem}");
                    let given: Vec<Option<String>> = e
                        .subs
                        .iter()
                        .filter_map(|i| match &f.events[usize::from(*i)].kind {
                            crate::bfevfl::Kind::Sub { params, .. } => Some(text_of(params, "ContentName")),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(given, vec![Some(crate::boss_souls::tbox::name(bs.tag))], "{loc} {stem}");
                    assert!(talks(&f, e.main).is_empty(), "{loc} {stem}: the figure's get window is the only text");
                    let crate::bfevfl::Kind::Sub { next, .. } = &f.events[usize::from(e.subs[0])].kind else { panic!("{loc} {stem}") };
                    assert_eq!(*next, crate::bfevfl::flow::NONE, "{loc} {stem} ends on the game's own Success_ call, as the game's Success entry does");
                }
                let cl: &crate::catalog::Loc = d.cat.by_name(loc).unwrap();
                for x in &cl.refs {
                    for file in &x.files {
                        let y: Byml = Byml::parse(&read(&mut rf, file)).unwrap();
                        let none: Vec<Node> = Vec::new();
                        let acts: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&none);
                        let a: &Node = acts.iter().find(|a| crate::placement::hash_of(a) == Some(x.hash)).unwrap_or_else(|| panic!("{loc} {file}"));
                        let drop: Option<&str> = a.get("Dynamic").and_then(|d| d.get(crate::dungeon_credit::DROP)).and_then(|v| v.as_str());
                        assert_eq!(drop, Some(crate::boss_souls::tbox::name(bs.tag).as_str()), "{loc} {file}");
                    }
                }
            }
            Carrier::Gift => {
                let l: &crate::flow_locations::Loc = d.flow.by_name(loc).unwrap();
                let mut seen: usize = 0;
                for e in l.edits.iter().filter(|e| e.role == "grant") {
                    let f: Flow = flow(&mut rf, e.file.trim_end_matches(".bfevfl"));
                    let at: &crate::bfevfl::Event = &f.events[e.index];
                    assert_eq!(at.name, e.event);
                    let crate::bfevfl::Kind::Sub { next, params, .. } = &at.kind else { panic!("{loc}: the grant is no call") };
                    let shown: Option<String> = text_of(params, "ActorName");
                    assert_eq!(shown, Some(crate::boss_souls::tbox::content(bs.tag)), "{loc} shows the soul as its figure");
                    assert_eq!(souls_in(&writes(&f, *next, &[], &[])), want, "{loc}");
                    assert!(talks(&f, *next).iter().all(|m| !m.contains("OOTRR_Soul_")), "{loc}: the soul's line is said once, by the get window");
                    seen += 1;
                }
                assert!(seen > 0, "{loc}");
            }
            Carrier::Ground => {
                let pack: String = crate::dungeon_packs::of(&d, item).unwrap().name();
                assert_eq!(pack, format!("Obj_Soul_{}", bs.tag));
                assert!(romfs.join(format!("Pack/Actor/{pack}.pack.zs")).is_file(), "{pack} is built");
                let cl: &crate::catalog::Loc = d.cat.by_name(loc).unwrap();
                for x in &cl.refs {
                    for file in &x.files {
                        let y: Byml = Byml::parse(&read(&mut rf, file)).unwrap();
                        let none: Vec<Node> = Vec::new();
                        let acts: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&none);
                        let a: &Node = acts.iter().find(|a| crate::placement::hash_of(a) == Some(x.hash)).unwrap_or_else(|| panic!("{loc} {file}"));
                        assert_eq!(a.get("Gyaml").and_then(|v| v.as_str()), Some(pack.as_str()), "{loc} {file}");
                    }
                }
                for (stem, i, _) in crate::dungeon_packs::GETS {
                    let f: Flow = flow(&mut rf, stem);
                    let crate::bfevfl::Kind::Action { next, .. } = &f.events[i].kind else { panic!("{stem}") };
                    assert_eq!(souls_in(&writes(&f, *next, &[(crate::dungeon_packs::PICKED, pack.as_str())], &[])), want, "{stem}");
                    assert!(souls_in(&writes(&f, *next, &[(crate::dungeon_packs::PICKED, "Obj_Rupee_Green")], &[])).is_empty(), "{stem}");
                }
            }
            Carrier::Shop => {
                let pack: String = crate::dungeon_packs::of(&d, item).unwrap().name();
                let f: Flow = flow(&mut rf, "DisplayShop");
                let asks: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, crate::bfevfl::Kind::Switch { params, .. } if text_of(params, "Value").as_deref() == Some(pack.as_str()))).collect();
                assert_eq!(asks.len(), crate::dungeon_packs::SHOP_GRANTS, "{loc}");
                for a in asks {
                    assert_eq!(souls_in(&writes(&f, a as u16, &[(crate::dungeon_packs::ON_SALE, pack.as_str())], &[])), want, "{loc}");
                }
                let stem: String = format!("{}{pack}_", crate::shelf::PREFIX);
                let shelves: Vec<String> = std::fs::read_dir(romfs.join("Pack/Actor"))
                    .unwrap()
                    .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".pack.zs").map(str::to_string))
                    .filter(|n| n.starts_with(&stem))
                    .collect();
                assert!(!shelves.is_empty(), "{loc}: the soul stands on a built shelf actor");
                let rst: crate::rsizetable::Rst = crate::rsizetable::Rst::parse(&rf.zs.decompress(&std::fs::read(romfs.join(crate::rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
                for n in shelves {
                    let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&read(&mut rf, &format!("Pack/Actor/{n}.pack.zs"))).unwrap();
                    let file: String = crate::boss_souls::tbox::anim_file(&n);
                    let list: &crate::sarc::Entry = crate::sarc::get(&es, &file).unwrap_or_else(|| panic!("{n} has no animation list file"));
                    let text: String = String::from_utf8_lossy(&list.data).to_string();
                    assert!(text.contains(&crate::soul_model::figure_anim(bs.tag)), "{n} names the figure clip file");
                    assert!(!text.contains(&crate::soul_model::ground_anim(bs.tag)), "{n} does not name the ground clip file");
                    let size: u32 = rst.get(&file).unwrap_or_else(|| panic!("{file} has no size entry"));
                    assert!(size as usize >= list.data.len(), "{file} {size}");
                }
            }
            Carrier::Skull => {
                let p: crate::slice::key_spots::Pick = crate::slice::key_spots::dungeon_pick(&d, item).unwrap();
                let f: Flow = flow(&mut rf, "GetPouchContent");
                let e: &crate::bfevfl::Entry = f.entries.iter().find(|e| e.name == "OOTRRKeySweep").unwrap();
                let kit: String = crate::pickup_pack::kit::name_of(&p.pack);
                assert_eq!(souls_in(&writes(&f, e.main, &[], &[kit.as_str()])), want, "{loc}");
                assert!(souls_in(&writes(&f, e.main, &[], &[])).is_empty(), "{loc}");
                let cl: &crate::catalog::Loc = d.cat.by_name(loc).unwrap();
                let mut hit: usize = 0;
                for x in &cl.refs {
                    for file in &x.files {
                        let raw: Vec<u8> = read(&mut rf, file);
                        hit += raw.windows(p.hang().len()).any(|w| w == p.hang().as_bytes()) as usize;
                    }
                }
                assert!(hit > 0, "{loc} drops {}", p.hang());
            }
            k => panic!("{} is not in the plando", k.name()),
        }
    }

    #[test]
    fn a_built_plando_mod_credits_each_carrier_family_with_exactly_its_own_soul() {
        use std::path::PathBuf as PB;

        use crate::bfevfl::{Bf, Flow};
        use crate::byml::Byml;
        use crate::romfs::Romfs;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let g: Generated = plando_seed(&d);
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_anywhere_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-anywhere", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let read = |rf: &mut Romfs, path: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(romfs.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap() };
        let flow = |rf: &mut Romfs, stem: &str| -> Flow {
            let bf: Bf = Bf::parse(&read(rf, &format!("Event/EventFlow/{stem}.bfevfl.zs"))).unwrap();
            bf.flows.iter().find(|f| f.name == stem).cloned().unwrap_or_else(|| bf.flows[0].clone())
        };
        let mut done: Vec<Carrier> = Vec::new();
        for (loc, item, c) in PLANDO {
            crate::boss_souls::seeds::tests::credits_at(&d, &r, &romfs, loc, item, c);
            let bs: &crate::boss_souls::Boss = crate::boss_souls::of_item(item).unwrap();
            done.push(c);
            eprintln!("{loc}: {} credits exactly {}", c.name(), bs.flag);
        }
        assert_eq!(done.len(), PLANDO.len());
        for l in crate::hints::languages(&mut rf).unwrap() {
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&read(&mut rf, &l)).unwrap();
            let names: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
            for item in ["Barinade Soul", "Phantom Ganon Soul"] {
                let pack: String = crate::dungeon_packs::of(&d, item).unwrap().name();
                for sfx in ["_Name", "_GetMessage", "_GetCaption"] {
                    assert!(names.raw(&format!("{pack}{sfx}")).is_some(), "{l} {pack}{sfx}");
                }
            }
            for t in ["Gohma", "Twinrova"] {
                let n: String = crate::boss_souls::tbox::name(t);
                for sfx in ["_Name", "_GetMessage", "_GetCaption"] {
                    assert!(names.raw(&format!("{n}{sfx}")).is_some(), "{l} {n}{sfx}");
                }
                let said: String = crate::msbt::to_markup(&names.text(&format!("{n}_GetMessage")).unwrap());
                assert_eq!(said, crate::boss_souls::of_tag(t).unwrap().text, "{l} {n}");
                assert!(!said.to_lowercase().contains("rupee"), "{l} {n}");
            }
        }
        crate::boss_souls::verify::check(&g.seed_file, &r, &b.root).unwrap();
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none(), "an edited event calls a flow its row does not load");
        let figures: Vec<String> = ["Gohma", "Twinrova"].iter().map(|t| crate::boss_souls::tbox::name(t)).collect();
        crate::boss_souls::tbox::check(&mut rf, &romfs, &figures).unwrap();
        assert!(!romfs.join(crate::pickup_pack::pack_of(crate::boss_souls::chest::CONTENT)).exists(), "the vanilla green rupee chest content stays as it is");
        for t in crate::slice::silver_box::TABLES {
            let built: Byml = Byml::parse(&read(&mut rf, t)).unwrap();
            let vanilla: Byml = rf.read_byml(t).unwrap();
            assert_eq!(crate::pickup_pack::rows::find(&built, crate::boss_souls::chest::CONTENT), crate::pickup_pack::rows::find(&vanilla, crate::boss_souls::chest::CONTENT), "{t}");
        }
        let ganon: Flow = flow(&mut rf, crate::boss_souls::ganon_door::FLOW);
        assert_eq!(ganon.events.iter().filter(|e| e.name == "OOTRRSoulDoor" || e.name == "OOTRRSoulDoorFade").count(), 2, "Ganondorf's door is gated twice, once each");
        assert!(crate::dungeon_credit::sound(&ganon).is_empty());
        let barinade: Flow = flow(&mut rf, crate::boss_souls::door::FLOW);
        assert_eq!(barinade.events.iter().filter(|e| e.name == crate::boss_souls::door::GATE).count(), 1, "Barinade's door is gated once");
        assert!(crate::dungeon_credit::sound(&barinade).is_empty());
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn a_built_mod_credits_story_chests_and_npcs_with_their_own_events() {
        use std::path::PathBuf as PB;

        use crate::bfevfl::{Bf, Flow};
        use crate::romfs::Romfs;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: Settings = plando_settings();
        s.set("shuffle_cows", Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let it: ItemId = w.item("Bongo Bongo Soul").unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(&d, &w, &p);
        let npc: String = pk.free.iter().map(|l| w.locs[*l].name.clone()).find(|n| of(&d, n) == Some(Carrier::Npc) && allowed(&d, &w, &p, it, w.loc(n).unwrap())).unwrap();
        let story: &str = "Ice Cavern Iron Boots Chest";
        assert_eq!(of(&d, story), Some(Carrier::StoryChest));
        let es: Vec<crate::slice::plando::Entry> = [format!("{story}=Morpha Soul"), format!("{npc}=Bongo Bongo Soul")].iter().map(|x| crate::slice::plando::parse(x).unwrap()).collect();
        let g: Generated = generate_data(&d, &s, "souls plando npc", &GenOpts { plando: es, ..GenOpts::default() }).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_anywhere_npc");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-npc", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut flows: Vec<Flow> = Vec::new();
        for e in std::fs::read_dir(romfs.join("Event/EventFlow")).unwrap() {
            let path: PB = e.unwrap().path();
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&path).unwrap()).unwrap();
            flows.extend(Bf::parse(&raw).unwrap().flows);
        }
        let morpha: &crate::boss_souls::Boss = crate::boss_souls::of_item("Morpha Soul").unwrap();
        let wraps: Vec<(String, Vec<String>, Vec<String>)> = flows.iter().flat_map(|f| f.entries.iter().filter(|e| e.name.starts_with("KeyCredit_")).map(move |e| (e.name.clone(), souls_in(&writes(f, e.main, &[], &[])), talks(f, e.main)))).collect();
        assert!(wraps.iter().any(|(_, w, t)| *w == vec![morpha.flag.to_string()] && t.is_empty()), "{story}: {wraps:?}");
        assert!(wraps.iter().all(|(_, w, _)| w.len() <= 1));
        let bongo: &crate::boss_souls::Boss = crate::boss_souls::of_item("Bongo Bongo Soul").unwrap();
        let l: &crate::flow_locations::Loc = d.flow.by_name(&npc).unwrap();
        let mut hit: usize = 0;
        let gate: Option<crate::bfevfl::Val> = crate::flow_extra::cows::flag_of(&npc).map(crate::bfevfl::Val::Str);
        for e in l.edits.iter().filter(|e| e.role == "grant" || e.role == "offer") {
            let stem: &str = e.file.trim_end_matches(".bfevfl");
            for f in flows.iter().filter(|f| f.name == stem || f.events.get(e.index).is_some_and(|x| x.name == e.event)) {
                let found: Option<usize> = match &gate {
                    Some(v) => f.events.iter().position(|x| matches!(x.kind, crate::bfevfl::Kind::Action { .. }) && x.kind.params().and_then(|c| c.get("GameDataName")) == Some(v)),
                    None => f.events.iter().position(|x| x.name == e.event),
                };
                let Some(at) = found else { continue };
                if souls_in(&writes(f, at as u16, &[], &[])) == vec![bongo.flag.to_string()] {
                    hit += 1;
                }
            }
        }
        assert!(hit > 0, "{npc} does not credit {}", bongo.flag);
        eprintln!("{story}: story chest credits exactly {}; {npc}: NPC with its own events credits exactly {}", morpha.flag, bongo.flag);
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn every_cow_sets_its_soul_flag_with_the_get_and_only_then() {
        use std::collections::HashMap as HM;
        use std::path::PathBuf as PB;

        use crate::bfevfl::{Bf, Flow};
        use crate::flow_extra::cows::{flag_of, LOCS, OTHER};
        use crate::flow_extra::sim::{granted, run, sim, Scene};
        use crate::flow_sim::run::{Fin, Sim};
        use crate::romfs::Romfs;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: Settings = on(&Settings::default(), Mode::All);
        s.set("shuffle_cows", Value::Bool(true)).unwrap();
        let mut g: Generated = generate_data(&d, &s, "souls at cows", &GenOpts::default()).unwrap();
        let cows: Vec<&str> = LOCS.iter().chain(OTHER.iter()).copied().collect();
        let souls: Vec<&crate::boss_souls::Boss> = Mode::Dungeons.bosses().iter().collect();
        assert_eq!((cows.len(), souls.len()), (8, 8));
        for (cow, b) in cows.iter().zip(&souls) {
            let from: String = g.seed_file.placements.iter().find(|(_, i)| *i == b.item).map(|(l, _)| l.clone()).unwrap();
            let held: String = g.seed_file.placements[*cow].clone();
            g.seed_file.placements.insert(from, held);
            g.seed_file.placements.insert(cow.to_string(), b.item.to_string());
        }
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_cows");
        let _ = std::fs::remove_dir_all(&load);
        let built: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-cows", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = built.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for (cow, b) in cows.iter().zip(&souls) {
            let class: String = crate::cow_clone::by_location(cow).map(|c| c.class).unwrap_or_else(|| "Animal_Cow".to_string());
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(romfs.join(format!("Event/EventFlow/{class}.bfevfl.zs"))).unwrap()).unwrap();
            let f: Flow = Bf::parse(&raw).unwrap().flows.remove(0);
            let (entry, child): (&str, &str) = match *cow {
                "KF Links House Cow" => ("PushToBottleMilk_LinkHouse", "true"),
                "GV Cow" => ("PushToBottleMilk_LinkHouse0", "true"),
                "GF Cow" => ("PushToBottleMilk_LinkHouse0", "false"),
                _ => (crate::cow_clone::flow::PUSH, "true"),
            };
            let mut m: Sim = sim(&r, HM::from([(class.clone(), f)])).unwrap();
            let content: String = crate::boss_souls::tbox::content(b.tag);
            let once: String = flag_of(cow).unwrap();
            for had in ["false", "true"] {
                let sc: Scene = Scene { flow: class.clone(), entry: entry.to_string(), set: vec![("Sequence_IsChildhood".to_string(), child.to_string()), (once.clone(), had.to_string())], own: Vec::new() };
                let fins: Vec<Fin> = run(&mut m, &sc).unwrap();
                assert_eq!(fins.iter().any(|x| granted(x, &content) == 1), had == "false", "{cow} once flag {had}");
                let bad: usize = fins.iter().filter(|x| (granted(x, &content) == 1) != (x.m.writes.get(b.flag).map(|v| v.as_str()) == Some("true"))).count();
                eprintln!("{cow}: once flag {had}, {} outcomes, {bad} where the soul shown and its flag disagree", fins.len());
                assert_eq!(bad, 0, "{cow} once flag {had}");
            }
        }
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn every_flow_location_category_a_soul_may_go_to_credits_it_in_a_built_mod() {
        use std::path::PathBuf as PB;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: Settings = plando_settings();
        for k in ["shuffle_cows", "shuffle_cows_other", "shuffle_scrubs_a"] {
            s.set(k, Value::Bool(true)).unwrap();
        }
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(&d, &w, &p);
        let late: [&str; 3] = ["Ganondorf Soul", "Twinrova Soul", "Bongo Bongo Soul"];
        let it: ItemId = w.item(late[0]).unwrap();
        let mut by: BM<String, Vec<String>> = BM::new();
        for l in &pk.free {
            let name: &str = &w.locs[*l].name;
            let Some(fl) = d.flow.by_name(name) else { continue };
            if allowed(&d, &w, &p, it, *l) {
                by.entry(fl.cat.clone()).or_default().push(name.to_string());
            }
        }
        eprintln!("flow location categories that take a soul: {:?}", by.iter().map(|(c, v)| (c.as_str(), v.len())).collect::<Vec<(&str, usize)>>());
        assert!(by.len() >= 3, "{by:?}");
        let todo: Vec<(String, Vec<String>)> = by.into_iter().collect();
        // A batch builds one mod with a soul at one spot of each of up to three categories. Batches are independent, so
        // they run on their own threads. A batch with no beatable seed falls back to one category per build.
        let prove = |batch: &[(String, Vec<String>)], id: &str| -> Option<Vec<String>> {
            let mut pick: Vec<usize> = vec![0; batch.len()];
            let mut built: Option<(Generated, Vec<(String, String, String)>)> = None;
            for round in 0..4 {
                let spots: Vec<(String, String, String)> = batch.iter().enumerate().map(|(k, (c, v))| (c.clone(), v[(pick[k] + round) % v.len()].clone(), late[k].to_string())).collect();
                let es: Vec<crate::slice::plando::Entry> = spots.iter().map(|(_, l, i)| crate::slice::plando::parse(&format!("{l}={i}")).unwrap()).collect();
                if let Ok(g) = generate_data(&d, &s, &format!("souls categories {id} {round}"), &GenOpts { plando: es, ..GenOpts::default() }) {
                    built = Some((g, spots));
                    break;
                }
                pick.iter_mut().for_each(|x| *x += 1);
            }
            let (g, spots) = built?;
            let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/boss_souls_categories_{id}"));
            let _ = std::fs::remove_dir_all(&load);
            let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-categories", crate::modpack::Host::Longshot).unwrap_or_else(|e| panic!("{spots:?}: {e}"));
            let have: std::collections::BTreeSet<String> = crate::boss_souls::verify::written(&r, &b.root.join("romfs")).unwrap();
            let mut proved: Vec<String> = Vec::new();
            for (c, l, i) in &spots {
                let flag: &str = crate::boss_souls::of_item(i).unwrap().flag;
                assert!(have.contains(flag), "{c}: {i} at {l} is credited by no flow");
                eprintln!("{c}: {i} at {l} credited");
                proved.push(c.clone());
            }
            let _ = std::fs::remove_dir_all(&load);
            Some(proved)
        };
        let batches: Vec<&[(String, Vec<String>)]> = todo.chunks(late.len()).collect();
        let proved: Vec<String> = std::thread::scope(|sc| {
            let hs: Vec<_> = batches
                .iter()
                .enumerate()
                .map(|(n, batch)| {
                    let prove = &prove;
                    sc.spawn(move || match prove(batch, &n.to_string()) {
                        Some(p) => p,
                        None if batch.len() > 1 => batch
                            .iter()
                            .enumerate()
                            .flat_map(|(k, one)| prove(std::slice::from_ref(one), &format!("{n}_{k}")).unwrap_or_else(|| panic!("no beatable seed with a soul at any {one:?} spot")))
                            .collect(),
                        None => panic!("no beatable seed with a soul at any {:?} spot", batch[0]),
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        eprintln!("{} flow location categories proved in built mods", proved.len());
    }

    #[test]
    fn silver_rupees_and_souls_share_the_saved_flag_list_in_one_build() {
        use std::path::PathBuf as PB;

        use crate::byml::{Byml, Node};
        use crate::romfs::Romfs;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: Settings = on(&Settings::default(), Mode::All);
        s.set(crate::slice::silver::SETTING, Value::Bool(true)).unwrap();
        let g: Generated = generate_data(&d, &s, "souls and silver", &GenOpts::default()).unwrap();
        assert_eq!(g.seed_file.placements.values().filter(|i| crate::slice::silver::is_item(i)).count(), 25);
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_silver");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-silver", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let rows = |raw: &[u8]| -> Vec<Node> { Byml::parse(raw).unwrap().root.get("Data").unwrap().get("Bool").unwrap().as_arr().unwrap().to_vec() };
        let old_raw: Vec<u8> = rf.read_zs(crate::chest_slot::LIST).unwrap();
        let new_raw: Vec<u8> = rf.zs.decompress(&std::fs::read(romfs.join(crate::chest_slot::LIST)).unwrap()).unwrap();
        let (old, new): (Vec<Node>, Vec<Node>) = (rows(&old_raw), rows(&new_raw));
        let hash = |n: &Node| -> u64 {
            match n.get("Hash") {
                Some(Node::U32(h)) => *h as u64,
                Some(Node::U64(h)) => *h,
                _ => 0,
            }
        };
        let added: Vec<u64> = new.iter().map(hash).filter(|h| !old.iter().any(|o| hash(o) == *h)).collect();
        let want: Vec<u64> = crate::boss_souls::flags(Mode::All).iter().map(|f| crate::ap::saved::hash(f) as u64).collect();
        assert_eq!(new.len(), old.len() + want.len(), "only the nine soul rows are added");
        assert_eq!(added.len(), want.len());
        assert!(want.iter().all(|h| added.contains(h)));
        let rst: crate::rsizetable::Rst = crate::rsizetable::Rst::parse(&rf.zs.decompress(&std::fs::read(romfs.join(crate::rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let key: &str = crate::chest_slot::LIST.trim_end_matches(".zs");
        let base: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        eprintln!("flag list: {} rows -> {} rows, {} -> {} bytes, size table {:?} -> {:?}", old.len(), new.len(), old_raw.len(), new_raw.len(), base.get(key), rst.get(key));
        if let Some(n) = rst.get(key) {
            assert!(n as usize >= new_raw.len(), "the size table entry {n} is below the list's {} bytes", new_raw.len());
        }
        crate::boss_souls::verify::check(&g.seed_file, &r, &b.root).unwrap();
        assert!(new_raw.len() > old_raw.len());
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn a_soul_in_a_vanilla_trap_chest_opens_the_chest_when_ice_traps_are_on() {
        use std::path::PathBuf as PB;

        use crate::byml::{Byml, Node};
        use crate::romfs::Romfs;

        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: Settings = on(&Settings::default(), Mode::All);
        s.set(crate::frost::SETTING, Value::Bool(true)).unwrap();
        let loc: &str = crate::slice::trap_chests::NAMES[0];
        let es: Vec<crate::slice::plando::Entry> = vec![crate::slice::plando::parse(&format!("{loc}=Morpha Soul")).unwrap()];
        let g: Generated = generate_data(&d, &s, "soul in vanilla trap chest", &GenOpts { plando: es, ..GenOpts::default() }).unwrap();
        assert_eq!(g.seed_file.placements[loc], "Morpha Soul");
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_trap_chest");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-souls-trap", crate::modpack::Host::Longshot).unwrap();
        crate::boss_souls::verify::check(&g.seed_file, &r, &b.root).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let cl: &crate::catalog::Loc = d.cat.by_name(loc).unwrap();
        for x in &cl.refs {
            for file in &x.files {
                let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(romfs.join(file)).unwrap()).unwrap();
                let y: Byml = Byml::parse(&raw).unwrap();
                let a: &Node = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap().iter().find(|a| crate::placement::hash_of(a) == Some(x.hash)).unwrap();
                assert_eq!(a.get("Gyaml").and_then(Node::as_str), Some(crate::slice::trap_chests::CHEST));
                let dy: &Node = a.get("Dynamic").unwrap();
                assert_eq!(dy.get(crate::dungeon_credit::DROP).and_then(Node::as_str), Some("TBox_Soul_Morpha"));
                assert_eq!(dy.get("GetEventName").and_then(Node::as_str), Some("OOTRR_Soul_Morpha_Small"));
            }
        }
        let _ = std::fs::remove_dir_all(&load);
    }
}
