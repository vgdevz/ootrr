#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;

    use crate::enemy_souls::souls::SOULS as SL;
    use crate::hints::{candidates, item_text, mix::valuable};
    use crate::settings::seed::SeedFile as SF;
    use crate::settings::{Settings as S, Value as V};
    use crate::slice::data::Data as D;
    use crate::slice::generate::{generate_data as gd, GenOpts as GO, Generated as Gn};

    fn on(souls: bool) -> S {
        let mut s: S = S::default();
        s.set("shuffle_chests", V::s("all")).unwrap();
        s.set(crate::enemy_souls::SETTING, V::Bool(souls)).unwrap();
        s.set(crate::qol::NAVI, V::s("dungeons")).unwrap();
        s
    }

    fn make(d: &D, souls: bool, name: &str) -> Gn {
        gd(d, &on(souls), name, &GO { spoiler: true, ..GO::default() }).unwrap()
    }

    #[test]
    fn the_spoiler_and_the_report_of_a_seed_with_souls_show_all_39_and_the_playthrough_lists_only_needed_ones() {
        let d: D = D::load().unwrap();
        let mut needed: usize = 0;
        for n in 0..3 {
            let g: Gn = make(&d, true, &format!("souls spoiler {n}"));
            let t: String = g.spoiler.clone().unwrap();
            let (list, play): (&str, &str) = t.split_once("Playthrough, ").unwrap();
            for b in &SL {
                let lines: usize = list.lines().filter(|l| l.contains(&format!(": {} (vanilla ", b.item))).count();
                assert_eq!(lines, 1, "{n}: {} in the placement list", b.item);
            }
            assert!(g.report.contains("39 enemy souls"), "{}", g.report);
            let (w, place): (crate::world::World, crate::world::Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
            let sp: crate::spoiler::Spoiler = crate::spoiler::playthrough(&w, &place).unwrap();
            let req: BS<usize> = sp.required.iter().copied().collect();
            let mut shown: BS<&str> = BS::new();
            for (l, i) in sp.spheres.iter().flatten() {
                let name: &str = &w.items.names[*i];
                if crate::enemy_souls::is_item(name) {
                    assert!(req.contains(l), "{n}: {name} is in the playthrough but not required");
                    shown.insert(name);
                }
            }
            for s in &shown {
                assert!(play.contains(&format!(": {s}\n")), "{n}: {s} is needed but not listed");
            }
            for b in &SL {
                if !shown.contains(b.item) {
                    assert!(!play.contains(&format!(": {}\n", b.item)), "{n}: {} is listed and not needed", b.item);
                }
            }
            needed += shown.len();
            println!("SPOILER seed {n}: 39 souls placed, {} of them in the playthrough", shown.len());
        }
        println!("SPOILER souls needed across 3 seeds: {needed}");
    }

    #[test]
    fn the_spoiler_and_report_of_a_seed_without_souls_name_none() {
        let d: D = D::load().unwrap();
        let g: Gn = make(&d, false, "souls spoiler off");
        let t: String = g.spoiler.unwrap();
        assert!(SL.iter().all(|b| !t.contains(b.item) && !g.report.contains(b.item)));
        assert!(!g.report.contains("enemy souls"));
        let plain: Gn = gd(&d, &{ let mut s: S = S::default(); s.set("shuffle_chests", V::s("all")).unwrap(); s.set(crate::qol::NAVI, V::s("dungeons")).unwrap(); s }, "souls spoiler off", &GO { spoiler: true, ..GO::default() }).unwrap();
        assert_eq!(plain.spoiler.unwrap(), t);
        assert_eq!(plain.report, g.report);
    }

    #[test]
    fn a_hint_names_an_enemy_soul_and_spells_it_as_the_player_sees_it() {
        let d: D = D::load().unwrap();
        let g: Gn = make(&d, true, "souls hints");
        let seed: SF = SF::parse(&g.seed_file.to_text()).unwrap();
        let said: Vec<String> = candidates(&d, &seed).into_iter().map(|h| h.item).collect();
        let n: usize = SL.iter().filter(|b| said.contains(&format!("the {}", b.shown()))).count();
        println!("HINTS {n} of 39 souls are hint candidates, {} candidates in all", said.len());
        assert!(n >= 30, "{n}");
        assert!(said.iter().any(|t| t == "the Keese Soul") || said.iter().any(|t| t.ends_with(" Soul")));
        assert_eq!(item_text("Lizalfos Soul"), "the Lizalfos Soul");
        assert_eq!(item_text("Keese Soul"), "the Keese Soul");
        assert_eq!(item_text("Queen Gohma Soul"), "the Queen Gohma Soul");
        for b in &SL {
            assert!(valuable(&d, b.item, "the Gerudo Fortress"), "{}", b.item);
        }
        let off: Gn = make(&d, false, "souls hints");
        let seed: SF = SF::parse(&off.seed_file.to_text()).unwrap();
        assert!(candidates(&d, &seed).iter().all(|h| !SL.iter().any(|b| h.item == format!("the {}", b.shown()))));
        let on_seed: SF = SF::parse(&g.seed_file.to_text()).unwrap();
        let stones: Vec<crate::hints::Said> = crate::hints::pick(&d, &on_seed, crate::hints::STONES).unwrap();
        assert_eq!(stones.len(), crate::hints::STONES);
        let soul_stones: usize = stones.iter().filter(|s| matches!(s, crate::hints::Said::Item(h) if SL.iter().any(|b| h.item == format!("the {}", b.shown())))).count();
        assert!(soul_stones >= crate::hints::mix::SOULS, "expected dedicated enemy soul hints, got {soul_stones}");
    }
}
