use crate::ainb::{audit, Ainb};
use crate::error::{Error, Res};
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const NODE: &str = "SelectorBSAKokkoInterruptAction";
pub const KEY: &str = "StartSpecialAttackCount";
pub const VANILLA: i32 = 4;
pub const FIRST_HIT: i32 = 1;
pub const DIR: &str = "Pack/Actor/";
pub const PREFIX: &str = "Animal_Cucco";
pub const SUPER: &str = "Animal_SuperCucco";
pub const GRAPHS: &str = ".interruptseq.root.ainb";
pub const NOTE: &str = "Hit any Cucco even once and the whole flock comes after you, instead of after a few hits. This covers every Cucco, Anju's and Talon's included.";

pub fn covered(pack: &str) -> bool {
    let Some(name) = pack.strip_prefix(DIR).and_then(|p| p.strip_suffix(".pack.zs")) else {
        return false;
    };
    name.starts_with(PREFIX) || name == SUPER
}

pub fn patch_graph(raw: &[u8], to: i32) -> Res<Option<Vec<u8>>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut hit: bool = false;
    for i in a.find_els(NODE) {
        let Some(g) = a.find_in(i, 0, KEY) else {
            return Err(Error::Format("cucco revenge: the Cucco hit node has no hit count input"));
        };
        if a.in_s32(i, KEY) != Some(to) {
            a.set_in_val(0, g, &to.to_le_bytes())?;
            hit = true;
        }
    }
    if !hit {
        return Ok(None);
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if !audit(&back).is_empty() || back.find_els(NODE).iter().any(|i| back.in_s32(*i, KEY) != Some(to)) {
        return Err(Error::Format("cucco revenge: the patched graph does not read back"));
    }
    Ok(Some(out))
}

pub fn patch_entries(es: &mut [Entry], to: i32) -> Res<usize> {
    let mut n: usize = 0;
    for e in es.iter_mut().filter(|e| e.name.ends_with(GRAPHS) && e.data.windows(NODE.len()).any(|w| w == NODE.as_bytes())) {
        if let Some(d) = patch_graph(&e.data, to)? {
            e.data = d;
            n += 1;
        }
    }
    Ok(n)
}

pub fn packs(rf: &Romfs) -> Res<Vec<String>> {
    let mut out: Vec<String> = rf.list(DIR.trim_end_matches('/'))?.into_iter().filter(|p| covered(p)).collect();
    out.sort();
    Ok(out)
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    for f in packs(rf)? {
        let z: Vec<u8> = match have(&f) {
            Some(b) => b,
            None => rf.read(&f)?,
        };
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        if patch_entries(&mut es, FIRST_HIT)? == 0 {
            continue;
        }
        let out: Vec<u8> = sarc::write(&es)?;
        outs.push(Out { path: f, old: raw.len(), new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? });
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        Romfs::open(&p).ok()
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn hit_graphs(es: &[Entry]) -> Vec<(String, Vec<u8>)> {
        es.iter().filter(|e| e.name.ends_with(GRAPHS) && e.data.windows(NODE.len()).any(|w| w == NODE.as_bytes())).map(|e| (e.name.clone(), e.data.clone())).collect()
    }

    fn staged(rf: &mut Romfs, outs: &[Out], p: &str) -> Option<Vec<Entry>> {
        let raw: Vec<u8> = match outs.iter().find(|x| x.path == p) {
            Some(x) => rf.zs.decompress(&x.z).ok()?,
            None => rf.read_zs(p).ok()?,
        };
        sarc::parse(&raw).ok()
    }

    #[test]
    fn no_cucco_kind_is_left_out() {
        for k in ["Animal_Cucco", "Animal_Cucco_CatchCucco", "Animal_Cucco_FindOutCucco", "Animal_Cucco_GerudoValley", "Animal_Cucco_HrlCity", "Animal_Cucco_KakarikoVillage_Adult", "Animal_Cucco_SavePosition", "Animal_SuperCucco"] {
            assert!(covered(&format!("{DIR}{k}.pack.zs")), "{k}");
        }
        for p in ["Pack/Actor/Animal_FlockCucco.pack.zs", "Pack/Actor/Item_PocketCucco.pack.zs", "Pack/Actor/Enemy_Guay.pack.zs", "Pack/Actor/Animal_Cucco.txt"] {
            assert!(!covered(p), "{p}");
        }
    }

    #[test]
    fn a_bad_graph_is_refused() {
        assert!(patch_graph(b"not a graph", FIRST_HIT).is_err());
    }

    #[test]
    fn the_game_graphs_change_one_number_and_nothing_else() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Animal_Cucco.pack.zs").unwrap()).unwrap();
        let g: &Entry = sarc::get(&es, "AI/Kokko.interruptseq.root.ainb").unwrap();
        let old: Ainb = Ainb::parse(&g.data).unwrap();
        let node: usize = old.find_els(NODE)[0];
        assert_eq!(old.in_s32(node, KEY), Some(VANILLA));
        let out: Vec<u8> = patch_graph(&g.data, FIRST_HIT).unwrap().unwrap();
        assert_eq!(out.len(), g.data.len());
        let new: Ainb = Ainb::parse(&out).unwrap();
        assert_eq!(new.in_s32(node, KEY), Some(FIRST_HIT));
        let (a, b): (String, String) = (show(&old), show(&new));
        let diff: Vec<(&str, &str)> = a.lines().zip(b.lines()).filter(|(x, y)| x != y).collect();
        assert_eq!(diff.len(), 1, "{diff:?}");
        assert!(diff[0].0.contains(KEY) && diff[0].0.contains("= 4") && diff[0].1.contains("= 1"));
        assert_eq!(a.lines().count(), b.lines().count());
        assert!(patch_graph(&out, FIRST_HIT).unwrap().is_none(), "a patched graph is not patched twice");
    }

    #[test]
    fn every_cucco_pack_is_patched_and_only_the_hit_number_changes() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let list: Vec<String> = packs(&rf).unwrap();
        assert_eq!(list.len(), 8, "{list:?}");
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), list.len());
        let mut graphs: usize = 0;
        for x in &outs {
            assert!(covered(&x.path) && x.new == x.old, "{}", x.path);
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            assert_eq!(was.len(), now.len());
            for (w, n) in was.iter().zip(&now) {
                assert_eq!(w.name, n.name);
                if w.data != n.data {
                    graphs += 1;
                    assert!(n.name.ends_with(GRAPHS));
                    let a: Ainb = Ainb::parse(&n.data).unwrap();
                    assert!(a.find_els(NODE).iter().all(|i| a.in_s32(*i, KEY) == Some(FIRST_HIT)));
                }
            }
        }
        assert_eq!(graphs, 14, "8 copies of the Kokko graph, 5 of the lifted-Cucco graph, the SuperCucco's own");
        for q in ["Animal_Cucco_CatchCucco", "Animal_Cucco_FindOutCucco", "Animal_SuperCucco"] {
            assert!(outs.iter().any(|x| x.path == format!("{DIR}{q}.pack.zs")), "{q} takes revenge too");
        }
    }

    fn no_vanilla_hit_count(k: usize) {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        let all: Vec<String> = rf.list("Pack").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")).collect();
        for f in all.iter().enumerate().filter(|(i, _)| i % 4 == k).map(|(_, f)| f) {
            let Some(es) = staged(&mut rf, &outs, f) else {
                continue;
            };
            for (n, d) in hit_graphs(&es) {
                assert!(covered(f), "{f} holds the Cucco hit node in {n} and is not covered");
                let a: Ainb = Ainb::parse(&d).unwrap();
                assert!(a.find_els(NODE).iter().all(|i| a.in_s32(*i, KEY) == Some(FIRST_HIT)), "{f} {n}");
            }
        }
    }

    parts!(
        no_vanilla_hit_count,
        no_pack_in_the_game_keeps_a_vanilla_cucco_hit_count_part_1 = 1,
        no_pack_in_the_game_keeps_a_vanilla_cucco_hit_count_part_2 = 2,
        no_pack_in_the_game_keeps_a_vanilla_cucco_hit_count_part_3 = 3,
        no_pack_in_the_game_keeps_a_vanilla_cucco_hit_count_part_4 = 0,
    );

    #[test]
    fn every_copy_of_a_cucco_hit_graph_is_the_same_and_every_map_holds_one_version() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        let mut seen: std::collections::BTreeMap<String, Vec<u8>> = std::collections::BTreeMap::new();
        for f in packs(&rf).unwrap() {
            let es: Vec<Entry> = staged(&mut rf, &outs, &f).unwrap();
            for (n, d) in es.into_iter().filter(|e| e.name.ends_with(GRAPHS)).map(|e| (e.name, e.data)) {
                match seen.get(&n) {
                    Some(e) => assert!(*e == d, "{f} holds a different copy of {n}"),
                    None => {
                        seen.insert(n, d);
                    }
                }
            }
        }
        let mut maps: usize = 0;
        for f in rf.list("Banc").unwrap().into_iter().filter(|f| f.ends_with(".bcett.byml.zs")) {
            let y: crate::byml::Byml = rf.read_byml(&f).unwrap();
            let mut kinds: Vec<String> = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]).iter().filter_map(|a| a.get("Gyaml").and_then(|g| g.as_str())).filter(|g| g.starts_with(PREFIX) || *g == SUPER).map(|g| g.to_string()).collect();
            kinds.sort();
            kinds.dedup();
            if kinds.is_empty() {
                continue;
            }
            maps += 1;
            for k in &kinds {
                let p: String = format!("{DIR}{k}.pack.zs");
                assert!(covered(&p), "{f} places {k}, which is not covered");
                let es: Vec<Entry> = staged(&mut rf, &outs, &p).unwrap();
                for (n, d) in es.iter().filter(|e| e.name.ends_with(GRAPHS)).map(|e| (&e.name, &e.data)) {
                    assert!(seen.get(n) == Some(d), "{f} places {kinds:?} with different copies of {n}");
                }
            }
        }
        assert!(maps >= 7, "{maps} maps place cuccos");
    }

    #[test]
    fn the_harder_talon_game_keeps_the_revenge_edit_in_the_find_out_pack() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let o: crate::difficulty::Opts = crate::difficulty::Opts { cucco: true, talon: true, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        let p: &str = crate::difficulty::talon::PACK;
        let es: Vec<Entry> = staged(&mut rf, &outs, p).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(p).unwrap()).unwrap();
        let hits: Vec<(String, Vec<u8>)> = hit_graphs(&es);
        assert_eq!(hits.len(), 2);
        for (n, d) in &hits {
            let a: Ainb = Ainb::parse(d).unwrap();
            assert!(a.find_els(NODE).iter().all(|i| a.in_s32(*i, KEY) == Some(FIRST_HIT)), "{n}");
        }
        let w: &str = crate::difficulty::talon::WANDER;
        assert!(sarc::get(&es, w).map(|e| &e.data) != sarc::get(&was, w).map(|e| &e.data), "the harder game's wander edit is there too");
        assert_eq!(outs.iter().filter(|x| x.path == p).count(), 1);
    }
}
