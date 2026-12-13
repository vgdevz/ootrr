#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as BM, HashMap as HM};
    use std::path::{Path as P, PathBuf as PB};

    use crate::bfevfl::{Bf, Flow, Val};
    use crate::byml::{Byml, Node};
    use crate::flow_extra::sim::{broken, edited, edited_with, granted, run, run_from, sim, Scene};
    use crate::flow_locations::{path_of, Choice, Opts, StagedFile};
    use crate::flow_sim::run::{lines, End, Fin, Sim};
    use crate::flow_sim::state::State;
    use crate::placement::hash_of;
    use crate::progressive::{ANALYZED_TABLE, SETTING_TABLE};
    use crate::romfs::Romfs;
    use crate::scrub_prices::msg_id;
    use crate::scrubs_b::{book, edit, jobs, point, stage_banc, stage_flow, stage_rows, Book, Job, Sale, Scrub, FILE, SHOWN};
    use crate::settings::seed::SeedFile;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::edit::Edited;
    use crate::staging::Out;

    const FLOW: &str = "Enemy_Scrub_Business_Common";
    const NEW: &str = "Item_Longshot";
    const SPARE: &str = "HavePlayedEvent.Npc_StepStart_NotStarter_Sub_Base";
    const FLAGS: &str = include_str!("../../../../data/flags.json");

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Event/EventFlow").is_dir() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn vanilla(r: &P) -> Flow {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let raw: Vec<u8> = rf.read_zs(&path_of(FILE)).unwrap();
        let mut b: Bf = Bf::parse(&raw).unwrap();
        b.flows.remove(0)
    }

    fn flag_of(s: &Scrub) -> String {
        if s.flag.is_empty() { SPARE.to_string() } else { s.flag.clone() }
    }

    fn sale(s: &Scrub, item: &str) -> Sale {
        Sale { entry: s.entry(), flag: flag_of(s), actor: item.to_string(), price: s.price, family: None, forms: Vec::new(), msg: msg_id(&s.location), bag: crate::bombchu_bag::Bag::One }
    }

    fn with_sales(r: &P, base: Flow, sales: &[Sale]) -> Flow {
        let mut bf: Bf = Bf::parse(&Romfs::open(r).unwrap().read_zs(&path_of(FILE)).unwrap()).unwrap();
        bf.flows[0] = base;
        edit(&mut bf.flows[0], sales).unwrap();
        let back: Bf = Bf::parse(&bf.write().unwrap()).unwrap();
        assert_eq!(back, bf);
        back.flows.into_iter().next().unwrap()
    }

    fn one(f: Flow) -> HM<String, Flow> {
        let mut m: HM<String, Flow> = HM::new();
        m.insert(FLOW.to_string(), f);
        m
    }

    fn scene(entry: &str, set: &[(&str, &str)], own: &[(&str, i64)]) -> Scene {
        Scene {
            flow: FLOW.to_string(),
            entry: entry.to_string(),
            set: set.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            own: own.iter().map(|(k, n)| (k.to_string(), *n)).collect(),
        }
    }

    fn summary(fins: &[Fin]) -> Vec<String> {
        let mut v: Vec<String> = fins
            .iter()
            .map(|f| {
                let g: Vec<String> = f.m.gr.iter().filter(|(_, n)| **n != 0).map(|(k, n)| format!("{k}x{n}")).collect();
                let w: Vec<String> = f.m.writes.iter().map(|(k, x)| format!("{k}={x}")).collect();
                format!("{:?}|{}|{}|{}", f.end, g.join(","), w.join(","), f.m.reqs.join(","))
            })
            .collect();
        v.sort();
        v.dedup();
        v
    }

    fn death(f: &Fin) -> bool {
        lines(&f.m.log).iter().any(|(_, t)| t.contains("EventTriggerRequestDeath"))
    }

    fn wrote(f: &Fin, k: &str) -> Option<String> {
        f.m.writes.get(k).cloned()
    }

    #[test]
    fn the_spare_flags_are_persistent_bools_that_no_row_and_no_vanilla_flow_names() {
        let b: &Book = book().unwrap();
        assert!(b.scrubs.iter().all(|s| s.flag != SPARE), "SPARE is a book flag");
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Byml = Byml::parse(&rf.read_zs(SETTING_TABLE).unwrap()).unwrap();
        let ids: Vec<String> = t.root.as_arr().unwrap().iter().filter_map(|n| n.get("__RowId").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        let mut flags: Vec<String> = b.scrubs.iter().filter(|s| !s.flag.is_empty()).map(|s| s.flag.clone()).collect();
        assert_eq!(flags.len(), 10);
        flags.push(SPARE.to_string());
        let flows: Vec<String> = rf.list("Event/EventFlow").unwrap().into_iter().filter(|p| p.ends_with(".bfevfl.zs")).collect();
        assert!(flows.len() > 900, "{}", flows.len());
        let mut raws: Vec<Vec<u8>> = Vec::new();
        for p in &flows {
            raws.push(rf.read_zs(p).unwrap());
        }
        for f in &flags {
            let line: &str = FLAGS.lines().find(|l| l.contains(&format!("\"name\":\"{f}\""))).unwrap_or_else(|| panic!("{f} is not in flags.json"));
            assert!(line.contains("\"type\":\"Bool\"") && line.contains("\"reset\":8") && line.contains("\"save\":0"), "{line}");
            let row: &str = f.strip_prefix("HavePlayedEvent.").unwrap();
            assert!(!ids.iter().any(|i| i == row), "{row} has an EventSetting row");
            let needle: &[u8] = f.as_bytes();
            let hits: usize = raws.iter().filter(|x| x.windows(needle.len()).any(|w| w == needle)).count();
            assert_eq!(hits, 0, "{f} is named by {hits} vanilla flows");
        }
        for s in &b.scrubs {
            assert!(!ids.iter().any(|i| *i == s.entry()), "{}", s.entry());
            assert!(ids.contains(&b.template));
        }
    }

    #[test]
    fn no_logic_or_ai_file_of_the_game_names_a_book_flag() {
        let Some(r) = root() else { return };
        let b: &Book = book().unwrap();
        let flags: Vec<String> = b.scrubs.iter().filter(|s| !s.flag.is_empty()).map(|s| s.flag.clone()).collect();
        assert_eq!(flags.len(), 10);
        let mut needles: Vec<String> = Vec::new();
        for f in &flags {
            needles.push(f.clone());
            needles.push(f.strip_prefix("HavePlayedEvent.").unwrap().to_string());
        }
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut files: Vec<String> = rf.list("Logic").unwrap();
        files.extend(rf.list("AI").unwrap());
        assert!(files.len() > 100, "{}", files.len());
        let mut hits: Vec<String> = Vec::new();
        for p in &files {
            let d: Vec<u8> = if p.ends_with(".zs") { rf.read_zs(p).unwrap() } else { rf.read(p).unwrap() };
            for n in &needles {
                let x: &[u8] = n.as_bytes();
                if d.windows(x.len()).any(|w| w == x) {
                    hits.push(format!("{p}: {n}"));
                }
            }
        }
        assert!(hits.is_empty(), "{hits:?}");
    }

    fn base_of(r: &P) -> (Flow, Flow) {
        let v: Flow = vanilla(r);
        let e: Flow = with_sales(r, v.clone(), &[]);
        assert_eq!(e, v);
        let mut bf: Bf = Bf::parse(&Romfs::open(r).unwrap().read_zs(&path_of(FILE)).unwrap()).unwrap();
        crate::scrubs_b::base(&mut bf.flows[0]).unwrap();
        let back: Bf = Bf::parse(&bf.write().unwrap()).unwrap();
        assert_eq!(back, bf);
        let based: Flow = back.flows[0].clone();
        let diff: Vec<usize> = (0..v.events.len()).filter(|i| v.events[*i] != based.events[*i]).collect();
        assert_eq!(diff, vec![155, 171, 172, 327]);
        assert_eq!((based.events.len(), based.entries.len()), (v.events.len(), v.entries.len()));
        (v, based)
    }

    #[test]
    fn the_base_alone_keeps_every_vanilla_entry_the_same() {
        let Some(r) = root() else { return };
        base_of(&r);
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Byml = Byml::parse(&rf.read_zs(SETTING_TABLE).unwrap()).unwrap();
        let started: Vec<String> = t
            .root
            .as_arr()
            .unwrap()
            .iter()
            .filter(|n| n.get("FlowchartFileName").and_then(|v| v.as_str()).is_some_and(|x| x.ends_with("/Enemy_Scrub_Business_Common.evfc")))
            .filter_map(|n| n.get("EntryPointName").and_then(|v| v.as_str()).map(|x| x.to_string()))
            .collect();
        assert!(started.len() >= 10 && !started.iter().any(|x| x == "SimpleShopRoot_Enemy_Scrub_Business_Pouch"));
    }

    const PARTS: usize = 4;

    fn base_plays_like_vanilla(part: usize) {
        let Some(r) = root() else { return };
        let (v, based): (Flow, Flow) = base_of(&r);
        let mut a: Sim = sim(&r, HM::new()).unwrap();
        let mut b: Sim = sim(&r, one(based)).unwrap();
        let own: [(&str, i64); 3] = [("Item_BulletBag_Small", 1), ("Item_BombBag_Small", 1), ("Item_Quiver_Small", 1)];
        let names = v.entries.iter().map(|x| x.name.clone()).filter(|x| x != "SimpleShopRoot_Enemy_Scrub_Business_Pouch");
        for (_, en) in names.enumerate().filter(|(i, _)| i % PARTS == part) {
            for shown in ["Obj_Heart_Piece", "Item_StickBag_Medium", "Item_NutBag_Medium", "Shop_DekuSeedBundle_02"] {
                let st: [(&str, &str); 4] = [
                    ("PlayerStatus.CurrentRupee", "300"),
                    ("Scrub_Business_TempItemName_00", shown),
                    ("Enemy_Scrub_Business_Secret_Success", "true"),
                    ("IsGet.Item_DekuStick", "true"),
                ];
                let sc: Scene = scene(&en, &st, &own);
                let x: Vec<String> = summary(&run(&mut a, &sc).unwrap());
                let y: Vec<String> = summary(&run(&mut b, &sc).unwrap());
                assert_eq!(x, y, "{en} {shown}");
            }
        }
    }

    parts!(
        base_plays_like_vanilla,
        the_base_alone_plays_every_vanilla_entry_the_same_part_1 = 0,
        the_base_alone_plays_every_vanilla_entry_the_same_part_2 = 1,
        the_base_alone_plays_every_vanilla_entry_the_same_part_3 = 2,
        the_base_alone_plays_every_vanilla_entry_the_same_part_4 = 3,
    );

    #[test]
    fn the_base_on_top_of_a_group_a_edit_keeps_the_crater_item() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let a: Flow = edited(&mut rf, "DMC Deku Scrub", NEW).unwrap().remove(FLOW).unwrap();
        let b: &Book = book().unwrap();
        let s: &Scrub = b.by_key("Jabu").unwrap();
        let e: Flow = with_sales(&r, a.clone(), &[sale(s, "Item_HoverBoot")]);
        let mut x: Sim = sim(&r, one(a)).unwrap();
        let mut y: Sim = sim(&r, one(e)).unwrap();
        let sc: Scene = scene("Enemy_Scrub_Business_Heart_02", &[("PlayerStatus.CurrentRupee", "300"), ("Scrub_Business_TempItemName_00", SHOWN)], &[]);
        let va: Vec<Fin> = run(&mut x, &sc).unwrap();
        let vb: Vec<Fin> = run(&mut y, &sc).unwrap();
        assert_eq!(summary(&va), summary(&vb));
        assert!(vb.iter().any(|f| granted(f, NEW) == 1));
        assert!(vb.iter().all(|f| granted(f, "Item_HoverBoot") == 0));
    }

    #[test]
    fn every_scrub_sells_once_sets_its_flag_only_on_a_sale_and_leaves_once_sold() {
        let Some(r) = root() else { return };
        let b: &Book = book().unwrap();
        let v: Flow = vanilla(&r);
        for s in &b.scrubs {
            let f: String = flag_of(s);
            let e: Flow = with_sales(&r, v.clone(), &[sale(s, NEW)]);
            assert_eq!(e.events.len(), v.events.len() + 4, "{}", s.key);
            assert_eq!(e.entries.len(), v.entries.len() + 1, "{}", s.key);
            for (i, x) in v.events.iter().enumerate().filter(|(i, _)| ![155, 171, 172, 327].contains(i)) {
                assert_eq!(&e.events[i], x, "{} {i}", s.key);
            }
            let mut m: Sim = sim(&r, one(e)).unwrap();
            let tag: &str = &s.key;
            let fresh: [(&str, &str); 3] = [("PlayerStatus.CurrentRupee", "300"), ("Scrub_Business_TempItemName_00", SHOWN), (f.as_str(), "false")];
            let sc: Scene = scene(&s.entry(), &fresh, &[]);
            let fins: Vec<Fin> = run(&mut m, &sc).unwrap();
            assert_eq!(broken(&fins), 0, "{tag}");
            let sold: Vec<&Fin> = fins.iter().filter(|x| granted(x, NEW) > 0).collect();
            let kept: Vec<&Fin> = fins.iter().filter(|x| granted(x, NEW) == 0).collect();
            assert!(!sold.is_empty() && !kept.is_empty(), "{tag}");
            let left: String = (300 - s.price).to_string();
            for x in &sold {
                assert_eq!(granted(x, NEW), 1, "{tag}");
                assert_eq!(x.end, End::Done, "{tag}");
                assert_eq!(wrote(x, &f).as_deref(), Some("true"), "{tag}");
                assert_eq!(wrote(x, "PlayerStatus.CurrentRupee"), Some(left.clone()), "{tag}");
                assert!(death(x), "{tag}");
                assert_eq!(x.m.gr.values().filter(|n| **n != 0).count(), 1, "{tag}");
            }
            for x in &kept {
                assert!(wrote(x, &f).is_none() && wrote(x, "PlayerStatus.CurrentRupee").is_none(), "{tag}");
                assert!(x.m.gr.values().all(|n| *n == 0), "{tag}");
            }
            let poor: String = (s.price - 10).to_string();
            let short: Vec<Fin> = run(&mut m, &scene(&s.entry(), &[("PlayerStatus.CurrentRupee", poor.as_str()), ("Scrub_Business_TempItemName_00", SHOWN), (f.as_str(), "false")], &[])).unwrap();
            assert!(short.iter().all(|x| granted(x, NEW) == 0 && wrote(x, &f).is_none()), "{tag}");
            let done: Vec<Fin> = run(&mut m, &scene(&s.entry(), &[("PlayerStatus.CurrentRupee", "300"), ("Scrub_Business_TempItemName_00", SHOWN), (f.as_str(), "true")], &[])).unwrap();
            assert!(!done.is_empty(), "{tag}");
            assert!(done.iter().all(|x| granted(x, NEW) == 0 && wrote(x, &f).is_none() && wrote(x, "PlayerStatus.CurrentRupee").is_none() && death(x)), "{tag}");
            let after: State = sold[0].m.st.clone();
            let again: Vec<Fin> = run_from(&mut m, &sc, after).unwrap();
            assert!(!again.is_empty() && again.iter().all(|x| granted(x, NEW) == 0 && death(x)), "{tag} second talk");
            let raw: Vec<Fin> = run(&mut m, &scene(&s.entry(), &[("PlayerStatus.CurrentRupee", "300"), ("Scrub_Business_TempItemName_00", "Shop_DekuSeedBundle_02"), (f.as_str(), "false")], &[])).unwrap();
            assert!(raw.iter().all(|x| granted(x, NEW) == 0 && wrote(x, &f).is_none()), "{tag} without the Banc string");
        }
    }

    #[test]
    fn a_menu_scrub_and_the_crater_scrub_next_to_it_sell_ammo_only_to_a_bag_owner() {
        use crate::progressive::{NO_BAG, NO_BAG_EXTRA};
        let Some(r) = root() else { return };
        let bombs: &str = "Item_BombBundle_Small";
        let money: &str = "PlayerStatus.CurrentRupee";
        let sold: &str = "DeathMountain_Enemy_Scrub_Business_HeartPiece_01";
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let cs: [Choice; 1] = [Choice { location: "DMC Deku Scrub".to_string(), item: bombs.to_string() }];
        let crater: Flow = edited_with(&mut rf, &cs, &Opts { untested: true, ..Opts::default() }).unwrap().remove(FLOW).unwrap();
        let b: &Book = book().unwrap();
        let s: &Scrub = b.by_key("Jabu").unwrap();
        // The menu scrub moves the crater scrub's item into his row, which takes the check last.
        let mut e: Flow = with_sales(&r, crater, &[sale(s, bombs)]);
        assert!(crate::scrubs_b::flow::guard_shared(&mut e, crate::bombchu_bag::Bag::One).unwrap());
        let once: Flow = e.clone();
        assert!(!crate::scrubs_b::flow::guard_shared(&mut e, crate::bombchu_bag::Bag::One).unwrap());
        assert_eq!(e, once);
        let mut m: Sim = sim(&r, one(e)).unwrap();
        for (entry, flag, price) in [(s.entry(), flag_of(s), i64::from(s.price)), ("Enemy_Scrub_Business_Heart_02".to_string(), sold.to_string(), 100)] {
            for own in [&[][..], &[("Item_BombBag_Small", 1)][..]] {
                let sc: Scene = scene(&entry, &[(money, "300"), ("Scrub_Business_TempItemName_00", SHOWN), (flag.as_str(), "false")], own);
                let fins: Vec<Fin> = run(&mut m, &sc).unwrap();
                let (bought, refused): (Vec<&Fin>, Vec<&Fin>) = fins.iter().partition(|x| wrote(x, &flag).as_deref() == Some("true"));
                assert!(!bought.is_empty() && !refused.is_empty(), "{entry} {own:?}");
                let (want, not, extra): (&str, &str, i64) = if own.is_empty() { (NO_BAG, bombs, i64::from(NO_BAG_EXTRA)) } else { (bombs, NO_BAG, 0) };
                for x in &bought {
                    assert_eq!((granted(x, want), granted(x, not)), (1, 0), "{entry} {own:?}");
                    assert_eq!(wrote(x, money), Some((300 - price + extra).to_string()), "{entry} {own:?}");
                }
                for x in &refused {
                    assert!(x.m.gr.values().all(|n| *n == 0) && wrote(x, money).is_none(), "{entry} {own:?}");
                }
            }
        }
    }

    #[test]
    fn all_ten_entries_fit_in_one_flow_and_each_gives_only_its_own_item() {
        let Some(r) = root() else { return };
        let b: &Book = book().unwrap();
        let v: Flow = vanilla(&r);
        let items: [&str; 10] = ["Item_Longshot", "Item_HoverBoot", "Item_GlassTruth", "Item_Hookshot", "Item_Boomerang", "Item_Hammer", "Item_Bottle", "Item_DinFire", "Item_MirrorShield", "Item_IronBoot"];
        let sales: Vec<Sale> = b.scrubs.iter().zip(items).enumerate().map(|(i, (s, it))| Sale { entry: s.entry(), flag: if i % 2 == 0 { SPARE.to_string() } else { "HavePlayedEvent.Enemy_Scrub_Business_DekuStick_01".to_string() }, actor: it.to_string(), price: s.price, family: None, forms: Vec::new(), msg: msg_id(&s.location), bag: crate::bombchu_bag::Bag::One }).collect();
        let e: Flow = with_sales(&r, v.clone(), &sales);
        assert_eq!(e.events.len(), v.events.len() + 40);
        assert_eq!(e.entries.len(), v.entries.len() + 10);
        let mut m: Sim = sim(&r, one(e)).unwrap();
        for (s, it) in sales.iter().zip(items) {
            let fins: Vec<Fin> = run(&mut m, &scene(&s.entry, &[("PlayerStatus.CurrentRupee", "300"), ("Scrub_Business_TempItemName_00", SHOWN)], &[])).unwrap();
            for x in &fins {
                for o in items.iter().filter(|o| **o != it) {
                    assert_eq!(granted(x, o), 0, "{} {o}", s.entry);
                }
            }
            assert!(fins.iter().any(|x| granted(x, it) == 1 && wrote(x, &s.flag).as_deref() == Some("true")), "{}", s.entry);
        }
    }

    fn gone(f: &str) -> Node {
        crate::pot_slice::twin::place::presence(f, true, true)
    }

    fn flowers(acts: &[Node], h: u64) -> Vec<usize> {
        (0..acts.len())
            .filter(|i| {
                acts[*i].get("Gyaml").and_then(|g| g.as_str()) == Some("Enemy_Scrub_Business_Leaf")
                    && acts[*i].get("Links").and_then(|l| l.as_arr()).is_some_and(|l| l.iter().any(|r| matches!(r.get("Dst"), Some(Node::U64(d)) if *d == h)))
            })
            .collect()
    }

    #[test]
    fn every_placement_is_found_in_the_dump_and_points_at_its_new_row() {
        let Some(r) = root() else { return };
        let b: &Book = book().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut seen: Vec<u64> = Vec::new();
        for s in &b.scrubs {
            for sp in &s.spots {
                let mut y: Byml = Byml::parse(&rf.read_zs(&sp.file).unwrap()).unwrap();
                let before: Byml = y.clone();
                assert!(point(&mut y, sp, &s.entry(), &s.flag).unwrap(), "{} {}", s.key, sp.hash);
                let back: Byml = Byml::parse(&y.write().unwrap()).unwrap();
                assert_eq!(back.root, y.root);
                let all = |z: &Byml| z.root.get("Actors").unwrap().as_arr().unwrap().to_vec();
                let (x, z): (Vec<Node>, Vec<Node>) = (all(&before), all(&back));
                assert_eq!(x.len(), z.len());
                let fl: Vec<usize> = flowers(&x, sp.hash);
                assert_eq!(fl.len(), 1, "{} {}", s.key, sp.hash);
                let want: Node = gone(&s.flag);
                for (i, (p, q)) in x.iter().zip(z.iter()).enumerate() {
                    if hash_of(p) == Some(sp.hash) {
                        let d: &Node = q.get("Dynamic").unwrap();
                        assert_eq!(d.get("TalkEventName").and_then(|v| v.as_str()), Some(s.entry().as_str()));
                        assert_eq!(d.get("ScrubBusiness_ShopItemActorName0").and_then(|v| v.as_str()), Some(SHOWN));
                        let hit: Option<&str> = d.get("AttackedEventName").and_then(|v| v.as_str());
                        let en: String = s.entry();
                        assert_eq!(hit, if sp.attacked.is_empty() { None } else { Some(en.as_str()) });
                        assert!(p.get("Presence").is_none(), "{} {}", s.key, sp.hash);
                        assert_eq!(q.get("Presence"), Some(&want), "{} {}", s.key, sp.hash);
                        let mut pp: Node = p.clone();
                        let mut qq: Node = q.clone();
                        pp.remove("Dynamic");
                        qq.remove("Dynamic");
                        qq.remove("Presence");
                        assert_eq!(pp, qq, "{} {}", s.key, sp.hash);
                    } else if i == fl[0] {
                        assert!(p.get("Presence").is_none(), "{} {}", s.key, sp.hash);
                        assert_eq!(q.get("Presence"), Some(&want), "flower of {} {}", s.key, sp.hash);
                        let mut qq: Node = q.clone();
                        qq.remove("Presence");
                        assert_eq!(p, &qq, "flower of {} {}", s.key, sp.hash);
                    } else {
                        assert_eq!(p, q);
                    }
                }
                seen.push(sp.hash);
            }
        }
        assert_eq!(seen.len(), 12);
        assert!(seen.contains(&0xd0d58ca58fcf3884) && seen.contains(&0x9dffd9ecae3594ac), "{seen:?}");
        let rear: &Scrub = b.by_location("LW Deku Scrub Grotto Rear").unwrap();
        assert_eq!(rear.spots.len(), 2);
        assert!(rear.spots.iter().all(|sp| seen.contains(&sp.hash)));
        let pot: &Scrub = b.by_location("LW Theater Business Scrub Potion").unwrap();
        let ph: Vec<u64> = pot.spots.iter().map(|sp| sp.hash).collect();
        assert!(ph.contains(&0xd0d58ca58fcf3884) && ph.contains(&0x9dffd9ecae3594ac), "{ph:?}");
    }

    fn built_presences(rf: &mut Romfs, out: &P, l: &str) -> Vec<(u64, Option<Node>, Option<Node>)> {
        let sc: &Scrub = b_of(l);
        let mut v: Vec<(u64, Option<Node>, Option<Node>)> = Vec::new();
        for sp in &sc.spots {
            let bp: PB = sp.file.split('/').fold(out.to_path_buf(), |a, x| a.join(x));
            let y: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(&bp).unwrap_or_else(|e| panic!("{l} {}: {e}", bp.display()))).unwrap()).unwrap();
            let acts: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
            let hit: Vec<&Node> = acts.iter().filter(|a| hash_of(a) == Some(sp.hash)).collect();
            assert_eq!(hit.len(), 1, "{l} {}", sp.hash);
            let fl: Vec<usize> = flowers(acts, sp.hash);
            assert_eq!(fl.len(), 1, "{l} {}", sp.hash);
            v.push((sp.hash, hit[0].get("Presence").cloned(), acts[fl[0]].get("Presence").cloned()));
        }
        v
    }

    fn seed(m: &[(&str, &str)]) -> SeedFile {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        let p: BM<String, String> = m.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        SeedFile::new("t", &s, &d.scan.game, p).unwrap()
    }

    #[test]
    fn the_vanilla_item_placed_back_makes_no_job_and_other_items_do() {
        let d: Data = Data::load().unwrap();
        assert!(jobs(&d, &seed(&[("LW Deku Scrub Grotto Rear", "Deku Seeds (30)"), ("Jabu Jabus Belly Deku Scrub", "Deku Nuts (5)")])).unwrap().is_empty());
        let j: Vec<Job> = jobs(&d, &seed(&[("LW Deku Scrub Grotto Rear", "Hover Boots"), ("Jabu Jabus Belly Deku Scrub", "Deku Nuts (5)"), ("HF Paradox Deku Scrub Grotto", "Lens of Truth")])).unwrap();
        assert_eq!(j.len(), 1);
        assert_eq!((j[0].sale.entry.as_str(), j[0].sale.actor.as_str(), j[0].sale.price), ("OOTRR_Scrub_LwGrottoRear", "Item_HoverBoot", 30));
        assert_eq!(j[0].sale.flag, "HavePlayedEvent.Enemy_Scrub_Business_DekuStick_01");
        // A menu scrub sells any item with a remake actor, and an upgrade the tier the reach order
        // fixes for its sale (crate::slice::tier_order). An item the remake has no actor for has
        // nothing to sell.
        let j: Vec<Job> = jobs(&d, &seed(&[("Jabu Jabus Belly Deku Scrub", "Rupees (50)")])).unwrap();
        assert_eq!((j.len(), j[0].item.as_str()), (1, "Rupees (50)"));
        let j: Vec<Job> = jobs(&d, &seed(&[("Jabu Jabus Belly Deku Scrub", "Progressive Hookshot")])).unwrap();
        assert_eq!(j.len(), 1);
        assert!(["Item_Hookshot", "Item_Longshot"].contains(&j[0].sale.actor.as_str()), "{}", j[0].sale.actor);
        assert!(jobs(&d, &seed(&[("Jabu Jabus Belly Deku Scrub", "Ice Trap")])).is_err());
    }

    #[test]
    fn staging_writes_the_flow_the_banc_files_and_both_tables_and_merges_into_earlier_output() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let b: &Book = book().unwrap();
        let j: Vec<Job> = jobs(&d, &seed(&[("LW Deku Scrub Grotto Rear", "Hover Boots"), ("Jabu Jabus Belly Deku Scrub", "Lens of Truth")])).unwrap();
        assert_eq!(j.len(), 2);
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut none: Vec<StagedFile> = Vec::new();
        stage_flow(&mut rf, &[], &mut none).unwrap();
        assert!(none.is_empty());
        let mut files: Vec<StagedFile> = Vec::new();
        stage_flow(&mut rf, &j, &mut files).unwrap();
        assert_eq!(files.len(), 1);
        let f: Flow = Bf::parse(&rf.zs.decompress(&files[0].z).unwrap()).unwrap().flows.remove(0);
        for x in &j {
            let en = f.entries.iter().find(|e| e.name == x.sale.entry).unwrap();
            let p = f.events[usize::from(en.subs[0])].kind.params().unwrap();
            assert_eq!(p.get("SaleActor"), Some(&Val::Str(x.sale.actor.clone())));
        }
        let mut edits: Vec<Edited> = Vec::new();
        assert_eq!(stage_banc(&mut rf, &j, &mut edits).unwrap(), 3);
        assert_eq!(edits.len(), 3);
        let mut outs: Vec<Out> = Vec::new();
        assert_eq!(stage_rows(&mut rf, &j, &mut outs, false).unwrap(), 0);
        assert_eq!(stage_rows(&mut rf, &j, &mut outs, true).unwrap(), 2);
        for o in &outs {
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let rows: &[Node] = y.root.as_arr().unwrap();
            let t: &Node = rows.iter().find(|n| n.get("__RowId").and_then(|v| v.as_str()) == Some(b.template.as_str())).unwrap();
            for x in &j {
                let n: &Node = rows.iter().find(|n| n.get("__RowId").and_then(|v| v.as_str()) == Some(x.sale.entry.as_str())).unwrap();
                let mut want: Node = t.clone();
                want.set("__RowId", Node::Str(x.sale.entry.clone()));
                if o.path == SETTING_TABLE {
                    want.set("EntryPointName", Node::Str(x.sale.entry.clone()));
                }
                assert_eq!(n, &want, "{} {}", o.path, x.sale.entry);
            }
        }
        let used: std::collections::BTreeSet<(String, crate::progressive::Size)> = [("Hookshot".to_string(), crate::progressive::Size::Small)].into_iter().collect();
        let mut up: Vec<Out> = crate::progressive::stage(&mut rf, &used, None, &[], &[], false, crate::bombchu_bag::Bag::One).unwrap();
        assert_eq!(stage_rows(&mut rf, &j, &mut up, false).unwrap(), 2);
        let y: Byml = Byml::parse(&rf.zs.decompress(&up.iter().find(|o| o.path == SETTING_TABLE).unwrap().z).unwrap()).unwrap();
        let ids: Vec<&str> = y.root.as_arr().unwrap().iter().filter_map(|n| n.get("__RowId").and_then(|v| v.as_str())).collect();
        assert!(ids.contains(&"OOTRR_Prog_Hookshot_Small") && ids.contains(&"OOTRR_Scrub_Jabu") && ids.contains(&"OOTRR_Scrub_LwGrottoRear"));
        assert!(up.iter().any(|o| o.path == ANALYZED_TABLE));
    }

    #[test]
    fn a_built_mod_with_all_ten_menu_scrubs_sells_at_each_and_passes_flow_loads() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let b: &Book = book().unwrap();
        let picks: [(&str, &str); 10] = [
            ("LW Deku Scrub Grotto Rear", "Rupees (20)"),
            ("Jabu Jabus Belly Deku Scrub", "Rupees (5)"),
            ("Dodongos Cavern Business Scrub", "Rupees (50)"),
            ("Bottom of the Well Business Scrub", "Rupees (20)"),
            ("Shadow Temple Business Scrub", "Rupees (5)"),
            ("HF Grotto South of LLR Wall Business Scrub Seeds", "Rupees (50)"),
            ("HF Grotto South of LLR Wall Business Scrub Nuts", "Rupees (20)"),
            ("HF Grotto South of LLR Wall Business Scrub Bombs", "Rupees (5)"),
            ("LW Theater Business Scrub Potion", "Hover Boots"),
            ("LW Theater Business Scrub Bug", "Piece of Heart"),
        ];
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::scrubs_a::SETTING, Value::Bool(true)).unwrap();
        let o: crate::slice::GenOpts = crate::slice::GenOpts {
            plando: picks.iter().map(|(l, i)| crate::slice::plando::Entry { location: l.to_string(), item: i.to_string() }).collect(),
            ..Default::default()
        };
        let sf: SeedFile = crate::slice::generate::generate_data(&d, &s, "sb all ten", &o).unwrap().seed_file;
        for (l, i) in picks {
            assert_eq!(sf.placements[l], i, "{l}");
            assert_ne!(d.vanilla_of(l), Some(i), "{l}");
        }
        let load: PB = std::env::temp_dir().join(format!("sb3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let out: PB = crate::slice::edit::build(&sf, &r, &load, "sb").unwrap().root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let fp: PB = path_of(FILE).split('/').fold(out.clone(), |a, x| a.join(x));
        let f: Flow = Bf::parse(&rf.zs.decompress(&std::fs::read(&fp).unwrap()).unwrap()).unwrap().flows.remove(0);
        let mut n: usize = 0;
        for (l, _) in picks {
            let sc: &Scrub = b.by_location(l).unwrap();
            let en: String = sc.entry();
            assert!(f.entries.iter().any(|e| e.name == en), "{l}: {en} is not in the built flow");
            assert!(!sc.spots.is_empty(), "{l}");
            for sp in &sc.spots {
                let bp: PB = sp.file.split('/').fold(out.clone(), |a, x| a.join(x));
                let y: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(&bp).unwrap()).unwrap()).unwrap();
                let hit: Vec<&Node> = y.root.get("Actors").unwrap().as_arr().unwrap().iter().filter(|a| hash_of(a) == Some(sp.hash)).collect();
                assert_eq!(hit.len(), 1, "{l} {}", sp.hash);
                let dy: &Node = hit[0].get("Dynamic").unwrap();
                assert_eq!(dy.get("TalkEventName").and_then(|v| v.as_str()), Some(en.as_str()), "{l} {}", sp.hash);
                n += 1;
            }
        }
        assert!(n >= 10, "{n}");
        let js: Vec<Job> = jobs(&d, &sf).unwrap();
        assert_eq!(js.len(), 10);
        let mut m: usize = 0;
        for (l, _) in picks {
            let j: &Job = js.iter().find(|j| j.scrub.location == l).unwrap_or_else(|| panic!("{l} has no job"));
            assert!(!j.sale.flag.is_empty(), "{l}");
            let want: Node = gone(&j.sale.flag);
            for (h, sp, fl) in built_presences(&mut rf, &out, l) {
                assert_eq!(sp.as_ref(), Some(&want), "{l} {h} scrub");
                assert_eq!(fl.as_ref(), Some(&want), "{l} {h} flower");
                m += 1;
            }
        }
        assert_eq!(m, 12);
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out).unwrap().is_none(), "flow-loads failed on the all ten scrubs build");
        let _ = std::fs::remove_dir_all(&load);
    }

    const MENU: [(&str, &str); 10] = [
        ("LW Deku Scrub Grotto Rear", "Rupees (20)"),
        ("Jabu Jabus Belly Deku Scrub", "Rupees (5)"),
        ("Dodongos Cavern Business Scrub", "Rupees (50)"),
        ("Bottom of the Well Business Scrub", "Rupees (20)"),
        ("Shadow Temple Business Scrub", "Rupees (5)"),
        ("HF Grotto South of LLR Wall Business Scrub Seeds", "Rupees (50)"),
        ("HF Grotto South of LLR Wall Business Scrub Nuts", "Rupees (20)"),
        ("HF Grotto South of LLR Wall Business Scrub Bombs", "Rupees (5)"),
        ("LW Theater Business Scrub Potion", "Hover Boots"),
        ("LW Theater Business Scrub Bug", "Piece of Heart"),
    ];

    #[test]
    fn each_menu_job_says_the_text_id_of_its_own_location_and_no_single_sale_id() {
        let d: Data = Data::load().unwrap();
        let j: Vec<Job> = jobs(&d, &seed(&MENU)).unwrap();
        assert_eq!(j.len(), 10);
        for x in &j {
            assert_eq!(x.sale.msg, msg_id(&x.scrub.location), "{}", x.scrub.location);
        }
        let ids: std::collections::BTreeSet<String> = j.iter().map(|x| x.sale.msg.clone()).collect();
        assert_eq!(ids.len(), 10);
        let single: Vec<String> = d.flow.locs.iter().filter(|l| l.cat == "scrub_sale").map(|l| msg_id(&l.name)).collect();
        assert!(!single.is_empty());
        for m in &single {
            assert!(!ids.contains(m), "{m}");
        }
    }

    #[test]
    fn a_built_mod_with_shuffle_scrubs_all_and_hint_text_has_a_line_per_menu_sale_and_passes_flow_loads() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(crate::scrubs_a::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::scrub_prices::HINT, Value::Bool(true)).unwrap();
        let picks: Vec<(&str, &str)> = MENU.iter().map(|(l, i)| (*l, if *l == "LW Theater Business Scrub Bug" { "Boomerang" } else { *i })).collect();
        let o: crate::slice::GenOpts = crate::slice::GenOpts {
            plando: picks.iter().map(|(l, i)| crate::slice::plando::Entry { location: l.to_string(), item: i.to_string() }).collect(),
            ..Default::default()
        };
        let sf: SeedFile = crate::slice::generate::generate_data(&d, &s, "sb text", &o).unwrap().seed_file;
        let load: PB = std::env::temp_dir().join(format!("sbt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let out: PB = crate::slice::edit::build(&sf, &r, &load, "sb").unwrap().root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let fp: PB = path_of(FILE).split('/').fold(out.clone(), |a, x| a.join(x));
        let f: Flow = Bf::parse(&rf.zs.decompress(&std::fs::read(&fp).unwrap()).unwrap()).unwrap().flows.remove(0);
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        let en: &String = langs.iter().find(|l| crate::dungeon_text::is_english(l)).unwrap();
        let lp: PB = en.split('/').fold(out.clone(), |a, x| a.join(x));
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.zs.decompress(&std::fs::read(&lp).unwrap()).unwrap()).unwrap();
        let m: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, "EventFlowMsg/Enemy_Event.msbt").unwrap().data).unwrap();
        let names: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
        let hover: String = crate::msbt::to_markup(&names.text("Armor_Adult_HoverBoot_Name").unwrap());
        assert!(!hover.is_empty());
        let boom: String = crate::msbt::to_markup(&names.text("Item_Boomerang_Name").unwrap());
        let mut n: usize = 0;
        for (l, _) in picks.iter().copied() {
            let sc: &Scrub = b_of(l);
            let en_row: &crate::bfevfl::Entry = f.entries.iter().find(|e| e.name == sc.entry()).unwrap_or_else(|| panic!("{l} has no row"));
            let c: &crate::bfevfl::Cont = f.events[usize::from(en_row.subs[0])].kind.params().unwrap();
            let Some(Val::Str(msg)) = c.get("SaleMsg") else { panic!("{l} passes no SaleMsg") };
            let lab: &str = msg.strip_prefix("EventFlowMsg/Enemy_Event:").unwrap_or_else(|| panic!("{msg}"));
            let t: String = crate::msbt::to_markup(&m.text(lab).unwrap_or_else(|_| panic!("{l}: {lab} is not in the built English text")));
            assert!(t.contains(crate::scrub_prices::PRICE_TAG), "{l} {t}");
            if l == "LW Theater Business Scrub Bug" {
                assert!(t.contains(&boom) && !t.contains("Mystery Item"), "{l} {t}");
            }
            if l == "LW Theater Business Scrub Potion" {
                assert!(t.contains(&hover) && !t.contains("Mystery Item"), "{l} {t}");
            }
            n += 1;
        }
        assert_eq!(n, MENU.len());
        assert_eq!(sf.placements["LW Theater Business Scrub Bug"], "Boomerang");
        assert_eq!(sf.placements["LW Theater Business Scrub Potion"], "Hover Boots");
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out).unwrap().is_none(), "flow-loads failed on the shuffle scrubs all build");
        let _ = std::fs::remove_dir_all(&load);
    }

    fn b_of(l: &str) -> &'static Scrub {
        book().unwrap().by_location(l).unwrap()
    }

    #[test]
    fn a_built_mod_with_the_nuts_scrub_at_its_vanilla_item_leaves_it_and_its_flower_without_a_presence() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let nuts: &str = "HF Grotto South of LLR Wall Business Scrub Nuts";
        assert_eq!(d.vanilla_of(nuts), Some("Deku Nuts (5)"));
        let picks: Vec<(&str, &str)> = MENU.iter().map(|(l, i)| (*l, if *l == nuts { "Deku Nuts (5)" } else { *i })).collect();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(crate::scrubs_a::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        let o: crate::slice::GenOpts = crate::slice::GenOpts {
            plando: picks.iter().map(|(l, i)| crate::slice::plando::Entry { location: l.to_string(), item: i.to_string() }).collect(),
            ..Default::default()
        };
        let sf: SeedFile = crate::slice::generate::generate_data(&d, &s, "sb nuts", &o).unwrap().seed_file;
        assert_eq!(sf.placements[nuts], "Deku Nuts (5)");
        let js: Vec<Job> = jobs(&d, &sf).unwrap();
        assert_eq!(js.len(), 9);
        assert!(!js.iter().any(|j| j.scrub.location == nuts));
        let load: PB = std::env::temp_dir().join(format!("sbn_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let out: PB = crate::slice::edit::build(&sf, &r, &load, "sb").unwrap().root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut m: usize = 0;
        for (l, _) in picks.iter().copied() {
            let got: Vec<(u64, Option<Node>, Option<Node>)> = built_presences(&mut rf, &out, l);
            if l == nuts {
                for (h, sp, fl) in got {
                    assert!(sp.is_none(), "{l} {h} scrub {sp:?}");
                    assert!(fl.is_none(), "{l} {h} flower {fl:?}");
                }
            } else {
                let j: &Job = js.iter().find(|j| j.scrub.location == l).unwrap_or_else(|| panic!("{l} has no job"));
                let want: Node = gone(&j.sale.flag);
                for (h, sp, fl) in got {
                    assert_eq!(sp.as_ref(), Some(&want), "{l} {h} scrub");
                    assert_eq!(fl.as_ref(), Some(&want), "{l} {h} flower");
                    m += 1;
                }
            }
        }
        assert_eq!(m, 11);
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out).unwrap().is_none(), "flow-loads failed on the nuts vanilla build");
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn a_seed_with_no_menu_scrub_job_stages_no_scrub_flow() {
        let d: Data = Data::load().unwrap();
        let j: Vec<Job> = jobs(&d, &seed(&[("LW Deku Scrub Grotto Rear", "Deku Seeds (30)"), ("Jabu Jabus Belly Deku Scrub", "Deku Nuts (5)")])).unwrap();
        assert!(j.is_empty());
        let mut rf: Romfs = Romfs::bare(P::new("."));
        let mut files: Vec<StagedFile> = Vec::new();
        stage_flow(&mut rf, &j, &mut files).unwrap();
        assert!(files.is_empty());
    }
}
