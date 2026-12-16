use crate::enemy_insanity::give::Plan;
use crate::error::Res;
use crate::romfs::Romfs;
use crate::staging::Out;

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, plan: &Plan) -> Res<()> {
    crate::pot_slice::rows::stage_twins(rf, more, &plan.picks(), &plan.flags())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Byml;
    use crate::chest_slot::LIST;
    use crate::enemy_insanity::give::Spot;
    use crate::pot_slice::scan::resets;

    fn spot(h: u64) -> Spot {
        Spot { loc: "X Enemy 1".to_string(), hash: h, pick: crate::enemy_insanity::give::pick_hash(h), file: "f".to_string(), actor: "Obj_Rupee_Blue".to_string(), at: [0.0; 3], flag: crate::enemy_insanity::check::flag(h), owned: false, moved: false, tell: false }
    }

    #[test]
    fn each_pickup_gets_a_permanent_row_and_each_check_one_saved_bool() {
        let p: Plan = Plan { spots: vec![spot(5), spot(5), spot(7)], ..Plan::default() };
        assert_eq!(p.picks().len(), 2);
        assert_eq!(p.flags(), vec!["RandoEnm.0000000000000005".to_string(), "RandoEnm.0000000000000007".to_string()]);
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut more: Vec<Out> = Vec::new();
        stage(&mut rf, &mut more, &p).unwrap();
        assert_eq!(more.len(), 1);
        assert_eq!(more[0].path, LIST);
        let y: Byml = Byml::parse(&rf.zs.decompress(&more[0].z).unwrap()).unwrap();
        let was: Byml = rf.read_byml(LIST).unwrap();
        let rows: std::collections::HashMap<u64, i64> = resets(&y);
        for h in p.picks() {
            assert_eq!(rows.get(&h), Some(&24), "{h:016x}");
            assert_eq!(resets(&was).get(&h), None);
        }
        let bools: Vec<u32> = y.root.get("Data").and_then(|x| x.get("Bool")).and_then(|x| x.as_arr()).unwrap().iter().filter_map(|r| match r.get("Hash") {
            Some(crate::byml::Node::U32(h)) => Some(*h),
            _ => None,
        }).collect();
        for f in p.flags() {
            assert!(bools.contains(&crate::ap::saved::hash(&f)), "{f}");
        }
        stage(&mut rf, &mut more, &Plan::default()).unwrap();
        assert_eq!(more.len(), 1);
        assert!(stage(&mut rf, &mut more, &p).is_err(), "a pickup row is added once");
    }
}
