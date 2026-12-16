use std::f32::consts::{FRAC_PI_2, PI};

use crate::byml::Node;
use crate::difficulty::ambush::{actor, euler, fresh, Frame};
use crate::difficulty::wake;

pub const HAND: &str = "Enemy_DeadHand";
pub const FINGERS: &str = "Enemy_DeadHand_Hand";
pub const KNIGHT: &str = "Enemy_IronKnuckle_Silver";
pub const LEAF: &str = "Enemy_Scrub_Mad_Leaf";
pub const FIRST_ADULT: &str = "HavePlayedEvent.Dm_TimeTemple_0065";
pub const LAKE_FULL: &str = "HavePlayedEvent.Dm_LakeHrl_0020";
pub const ADULT: &str = "HyruleField_Adult";
pub const SEED: &str = "ootrr special encounters";
pub const GROUPS: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const RING: f32 = 3.0;
pub const APPEAR: f32 = 3.5;
pub const NOTE: &str = "Special encounters: Dead Hand waits in the Hyrule Field and Death Mountain holes, an Iron Knuckle patrols Hyrule Field, Like Likes and Octoroks guard Lake Hylia, Guays flock over child Hyrule Field, Mad Scrubs hide near Lon Lon Ranch, and long-sight Beamos line the adult Temple of Time.";

fn next(raws: &[&[u8]], taken: &mut Vec<u64>, seed: &str) -> u64 {
    let mut n: u32 = 0;
    loop {
        let h: u64 = fresh(raws, &format!("{seed} {n}"));
        if !taken.contains(&h) {
            taken.push(h);
            return h;
        }
        n += 1;
    }
}

fn reference(src: u64, dst: u64) -> Node {
    let mut l: Node = Node::Map(Vec::new());
    l.set("Dst", Node::U64(dst));
    l.set("Gyaml", Node::Str("Reference".to_string()));
    l.set("Name", Node::Str("Reference".to_string()));
    l.set("Src", Node::U64(src));
    l
}

pub fn dead_hand_nodes(at: [f32; 3], turn: f32, raws: &[&[u8]], seed: &str) -> (Node, Vec<Node>) {
    let mut taken: Vec<u64> = Vec::new();
    let body: u64 = next(raws, &mut taken, &format!("{seed} body"));
    let ring: Frame = Frame { at, yaw: turn };
    let spots: [([f32; 3], f32, Option<(&str, Node)>); 4] = [
        ([0.0, 0.0, -RING], 0.0, Some(("DeadHandHand_IsEnableAppearDelay", Node::Bool(false)))),
        ([0.0, 0.0, RING], PI, Some(("DeadHandHand_AppearOrderNum", Node::I32(2)))),
        ([-RING, 0.0, 0.0], FRAC_PI_2, Some(("DeadHandHand_AppearOrderNum", Node::I32(3)))),
        ([RING, 0.0, 0.0], -FRAC_PI_2, Some(("DeadHandHand_AppearOrderNum", Node::I32(3)))),
    ];
    let mut hands: Vec<Node> = Vec::new();
    let mut ids: Vec<u64> = Vec::new();
    for (i, (off, face, dynamic)) in spots.iter().enumerate() {
        let id: u64 = next(raws, &mut taken, &format!("{seed} hand {i}"));
        let mut h: Node = actor(FINGERS, id, ring.point(*off), euler(0.0, ring.turn(*face)));
        if let Some((k, v)) = dynamic {
            h.set("Dynamic", Node::Map(vec![(k.to_string(), v.clone())]));
        }
        hands.push(h);
        ids.push(id);
    }
    let mut b: Node = actor(HAND, body, at, [0.0; 3]);
    b.set(
        "Dynamic",
        Node::Map(vec![
            ("DeadHand_HoldActorCancelSleepFrame".to_string(), Node::F32(1800.0)),
            ("DeadHand_IsManageHandNumByLife".to_string(), Node::Bool(true)),
            ("DeadHand_RangeOfAppearArea".to_string(), Node::F32(APPEAR)),
            ("Drop__DropTable".to_string(), Node::Str("None".to_string())),
        ]),
    );
    b.set("Links", Node::Arr(ids.iter().map(|i| reference(body, *i)).collect()));
    b.set("Name", Node::Str("DeadHand".to_string()));
    (b, hands)
}

pub fn knight_node(at: [f32; 3], turn: f32, raws: &[&[u8]], seed: &str) -> Node {
    let mut taken: Vec<u64> = Vec::new();
    let id: u64 = next(raws, &mut taken, seed);
    let mut k: Node = actor(KNIGHT, id, at, euler(0.0, turn));
    k.set("Dynamic", Node::Map(vec![("Drop__DropTable".to_string(), Node::Str("None".to_string())), (wake::KEY.to_string(), Node::Bool(true))]));
    k
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet as Set;
    use std::path::PathBuf as PB;

    use crate::byml::Byml as By;
    use crate::difficulty::ambush::{text, vec3};
    use crate::difficulty::horde as hd;
    use crate::enemy_rando::data::{self as ed, Data, Placement, Scope, Source};
    use crate::enemy_rando::plan::{self as plan, Add};
    use crate::enemy_rando::swap_mix::{self as mx, Mix};
    use crate::enemy_rando::write::{self as ew, BANC};
    use crate::placement::hash_of;
    use crate::romfs::Romfs as Rf;
    use crate::staging::Out;

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn close(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < tol)
    }

    fn actors(y: &By) -> &[Node] {
        y.root.get("Actors").and_then(Node::as_arr).unwrap_or(&[])
    }

    fn count_gyaml(y: &By, name: &str) -> usize {
        actors(y).iter().filter(|a| text(a, "Gyaml") == name).count()
    }

    fn mean_rank(d: &Data, adds: &[Add]) -> f64 {
        let swappable: Vec<&Add> = adds.iter().filter(|a| d.placement(&a.id).is_some_and(|p| p.can_be_swapped)).collect();
        let sum: u64 = swappable.iter().map(|a| d.rank(&a.kind).unwrap_or(mx::NO_RANK) as u64).sum();
        sum as f64 / swappable.len().max(1) as f64
    }

    #[test]
    fn a_dead_hand_comes_with_four_hands_that_it_links_to_and_unique_hashes() {
        let at: [f32; 3] = [148.6, 136.41, 13.7];
        let (body, hands): (Node, Vec<Node>) = dead_hand_nodes(at, 0.0, &[], "Test");
        assert_eq!(text(&body, "Gyaml"), HAND);
        assert_eq!(text(&body, "Name"), "DeadHand");
        assert_eq!(vec3(&body, "Translate"), Some(at));
        assert_eq!(body.get("Dynamic").and_then(|d| d.get("DeadHand_IsManageHandNumByLife")), Some(&Node::Bool(true)));
        assert_eq!(body.get("Dynamic").and_then(|d| d.get("DeadHand_RangeOfAppearArea")), Some(&Node::F32(APPEAR)));
        assert_eq!(body.get("Dynamic").and_then(|d| d.get("Drop__DropTable")), Some(&Node::Str("None".to_string())));
        assert_eq!(hands.len(), 4);
        let me: u64 = hash_of(&body).unwrap();
        let links: &[Node] = body.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 4);
        let mut hs: Vec<u64> = vec![me];
        for l in links {
            assert_eq!(l.get("Src"), Some(&Node::U64(me)));
            assert_eq!(text(l, "Gyaml"), "Reference");
            let Some(Node::U64(dst)) = l.get("Dst") else { panic!() };
            let hand: &Node = hands.iter().find(|a| hash_of(a) == Some(*dst)).unwrap();
            assert_eq!(text(hand, "Gyaml"), FINGERS);
            let t: [f32; 3] = vec3(hand, "Translate").unwrap();
            assert!((((t[0] - at[0]).powi(2) + (t[2] - at[2]).powi(2)).sqrt() - RING).abs() < 0.01 && t[1] == at[1]);
            hs.push(*dst);
        }
        hs.sort();
        hs.dedup();
        assert_eq!(hs.len(), 5);
    }

    #[test]
    fn the_hands_face_the_middle_like_the_vanilla_ring() {
        let at: [f32; 3] = [-5.0, 58.17, -38.5];
        let (_, hands): (Node, Vec<Node>) = dead_hand_nodes(at, 0.0, &[], "Test");
        let north: &Node = hands.iter().find(|h| vec3(h, "Translate").unwrap()[2] < at[2] - 1.0).unwrap();
        assert!(close(vec3(north, "Translate").unwrap(), [at[0], at[1], at[2] - RING], 0.001));
        assert_eq!(vec3(north, "Rotate"), Some([0.0, 0.0, 0.0]));
        let south: &Node = hands.iter().find(|h| vec3(h, "Translate").unwrap()[2] > at[2] + 1.0).unwrap();
        assert!(close(vec3(south, "Rotate").unwrap(), [PI, 0.0, PI], 0.001));
        let west: &Node = hands.iter().find(|h| vec3(h, "Translate").unwrap()[0] < at[0] - 1.0).unwrap();
        assert!(close(vec3(west, "Rotate").unwrap(), [0.0, FRAC_PI_2, 0.0], 0.001));
        let order = |h: &Node, k: &str| h.get("Dynamic").and_then(|d| d.get(k)).cloned();
        assert_eq!(order(north, "DeadHandHand_IsEnableAppearDelay"), Some(Node::Bool(false)));
        assert_eq!(order(south, "DeadHandHand_AppearOrderNum"), Some(Node::I32(2)));
        assert_eq!(order(west, "DeadHandHand_AppearOrderNum"), Some(Node::I32(3)));
    }

    #[test]
    fn an_iron_knuckle_is_one_plain_actor_with_wake_enabled() {
        let at: [f32; 3] = [134.0, 157.7, 168.5];
        let k: Node = knight_node(at, 1.25, &[], "Test");
        assert_eq!(text(&k, "Gyaml"), KNIGHT);
        assert_eq!(vec3(&k, "Translate"), Some(at));
        assert!(k.get("Links").is_none());
        assert_eq!(k.get("Dynamic").and_then(|d| d.get("Drop__DropTable")), Some(&Node::Str("None".to_string())));
        assert_eq!(k.get("Dynamic").and_then(|d| d.get(wake::KEY)), Some(&Node::Bool(true)));
    }

    #[test]
    fn always_encounters_parse_and_never_drop_across_levels_and_mixes() {
        let d: &Data = ed::data().unwrap();
        let always_rows: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.always).collect();
        let always_ids: Set<&str> = always_rows.iter().map(|p| p.id.as_str()).collect();
        assert!(always_ids.contains("extra/encounter/dead_hand_hyrule_field_hole"));
        assert!(always_ids.contains("extra/encounter/dead_hand_death_mountain_hole"));
        assert!(always_ids.contains("extra/encounter/iron_knuckle_hyrule_field"));
        assert!(always_ids.len() >= 60, "expected full encounter set, got {}", always_ids.len());
        assert!(plan::extras("seed", Mix::Vanilla, 0, d).unwrap().is_empty());
        let mut counts: Vec<usize> = Vec::new();
        for pct in [100_i64, 200, 500, 900, 1500] {
            let adds: Vec<Add> = plan::extras("seed", Mix::Vanilla, pct, d).unwrap();
            let got: Set<&str> = adds.iter().map(|a| a.id.as_str()).collect();
            for id in &always_ids {
                assert!(got.contains(id), "always encounter {id} dropped at extra_pct={pct}");
            }
            counts.push(adds.len());
        }
        assert!(counts[0] <= counts[1] && counts[1] <= counts[2] && counts[2] <= counts[3], "non-monotonic counts: {counts:?}");
        assert_eq!(counts[3], counts[4], "extra_pct above 900 should clamp to 900");
        let easier: Vec<Add> = plan::extras("seed", Mix::Easy, 900, d).unwrap();
        let harder: Vec<Add> = plan::extras("seed", Mix::Hard, 900, d).unwrap();
        let nightmare: Vec<Add> = plan::extras("seed", Mix::VeryHard, 900, d).unwrap();
        for (label, adds) in [("easier", &easier), ("harder", &harder), ("nightmare", &nightmare)] {
            let got: Set<&str> = adds.iter().map(|a| a.id.as_str()).collect();
            for id in &always_ids {
                assert!(got.contains(id), "always encounter {id} dropped in {label}");
            }
            for dh in ["extra/encounter/dead_hand_hyrule_field_hole", "extra/encounter/dead_hand_death_mountain_hole"] {
                let row: &Add = adds.iter().find(|a| a.id == dh).unwrap();
                assert_eq!(row.kind, HAND, "{dh} changed kind in {label}");
                assert_eq!(row.behavior.as_deref(), Some("dead_hand_hands"));
            }
        }
        assert!(mean_rank(d, &easier) < mean_rank(d, &harder), "harder mix should weight higher ranks than easier");
        assert!(mean_rank(d, &easier) < mean_rank(d, &nightmare), "nightmare mix should weight higher ranks than easier");
    }

    #[test]
    fn romfs_extra_900_places_every_always_encounter_without_cap_skips_and_preserves_invariants() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS and OOTRR_TESTS=difficulty");
            return;
        };
        let mut rf: Rf = Rf::open(&root).unwrap();
        let d: &Data = ed::data().unwrap();
        let adds: Vec<Add> = plan::extras("seed", Mix::Vanilla, 900, d).unwrap();
        let mut notes: Vec<String> = Vec::new();
        let (outs, placed): (Vec<Out>, usize) = ew::write_extras_with_notes(&mut rf, &none, &adds, &mut notes).unwrap();
        assert_eq!(placed, adds.len());
        assert!(notes.is_empty(), "unexpected actor-cap notes at extra=900: {notes:?}");
        for p in wake::PACKS {
            assert!(outs.iter().any(|o| o.path == p), "custom knight encounter should stage wake pack {p}");
        }
        let check_banc = |rf: &mut Rf, path: &str| -> (By, By) {
            let o: &Out = outs.iter().find(|x| x.path == path).unwrap_or_else(|| panic!("missing staged banc {path}"));
            let was: By = rf.read_byml(path).unwrap();
            let now: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let mut hs: Vec<u64> = actors(&now).iter().filter_map(hash_of).collect();
            let total: usize = hs.len();
            hs.sort();
            hs.dedup();
            assert_eq!(hs.len(), total, "duplicate actor hash in {path}");
            (was, now)
        };
        for path in [
            "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs",
            "Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs",
            "Banc/DeathMountainTrail/DeathMountainTrail_Child_Static.bcett.byml.zs",
            "Banc/DeathMountainTrail/DeathMountainTrail_Adult_Static.bcett.byml.zs",
        ] {
            let (was, now): (By, By) = check_banc(&mut rf, path);
            assert_eq!(count_gyaml(&now, HAND), count_gyaml(&was, HAND) + 1, "{path}");
            assert_eq!(count_gyaml(&now, FINGERS), count_gyaml(&was, FINGERS) + 4, "{path}");
            for g in GROUPS {
                let a: usize = was.root.get(g).and_then(Node::as_arr).map_or(0, |n| n.len());
                let b: usize = now.root.get(g).and_then(Node::as_arr).map_or(0, |n| n.len());
                assert_eq!(b, a + 1, "{g} in {path}");
            }
            let added: &[Node] = &actors(&now)[actors(&was).len()..];
            for a in added.iter().filter(|a| text(a, "Gyaml") == HAND || text(a, "Gyaml") == FINGERS) {
                let t: [f32; 3] = vec3(a, "Translate").unwrap();
                let exit: [f32; 3] = actors(&was)
                    .iter()
                    .filter(|x| text(x, "Name") == "HidingHole_FieldExitGo")
                    .filter_map(|x| vec3(x, "Translate"))
                    .min_by(|x, y| ((x[0] - t[0]).powi(2) + (x[2] - t[2]).powi(2)).total_cmp(&((y[0] - t[0]).powi(2) + (y[2] - t[2]).powi(2))))
                    .unwrap();
                let far: f32 = ((exit[0] - t[0]).powi(2) + (exit[2] - t[2]).powi(2)).sqrt();
                assert!(far >= 6.0, "{} sits {far} from hole exit in {path}", text(a, "Gyaml"));
                if text(a, "Gyaml") == HAND {
                    let landing: [f32; 3] = actors(&was)
                        .iter()
                        .filter(|x| text(x, "Name") == "SwapRestartPosAnchor")
                        .filter_map(|x| vec3(x, "Translate"))
                        .min_by(|x, y| ((x[0] - t[0]).powi(2) + (x[2] - t[2]).powi(2)).total_cmp(&((y[0] - t[0]).powi(2) + (y[2] - t[2]).powi(2))))
                        .unwrap();
                    let dist: f32 = ((landing[0] - t[0]).powi(2) + (landing[2] - t[2]).powi(2)).sqrt();
                    assert!(dist > 6.5, "Dead Hand sits {dist} from landing in {path}");
                    assert!((t[1] - landing[1]).abs() < 0.6, "Dead Hand Y mismatch in {path}");
                }
            }
        }
        for path in [
            "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs",
            "Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs",
        ] {
            let (was, now): (By, By) = check_banc(&mut rf, path);
            let added: &[Node] = &actors(&now)[actors(&was).len()..];
            let kn: &Node = added.iter().find(|a| text(a, "Gyaml") == "Enemy_C_KnuckleSilver").unwrap_or_else(|| panic!("missing custom knight in {path}"));
            assert_eq!(kn.get("Dynamic").and_then(|m| m.get(wake::KEY)), Some(&Node::Bool(true)));
            assert!(count_gyaml(&now, LEAF) >= count_gyaml(&was, LEAF) + 10, "missing mad scrub leaves in {path}");
        }
        let (was_m, now_m): (By, By) = check_banc(&mut rf, "Banc/Market/Market_Adult_Static.bcett.byml.zs");
        let added_m: &[Node] = &actors(&now_m)[actors(&was_m).len()..];
        let beamos: Vec<&Node> = added_m.iter().filter(|a| text(a, "Gyaml") == "Enemy_C_BeamosLongRange").collect();
        assert_eq!(beamos.len(), 10, "expected 10 Temple of Time Beamos");
        for b in beamos {
            assert_eq!(b.get("Presence").and_then(|p| p.get("FlagName")), Some(&Node::Str(FIRST_ADULT.to_string())));
        }
        let always_maps: Set<&str> = d
            .placements
            .iter()
            .filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.always && p.behavior.as_deref() != Some("zora_ambush"))
            .map(|p| p.map.as_str())
            .collect();
        for map in always_maps {
            let prefix: String = format!("{BANC}{map}/");
            assert!(outs.iter().any(|o| o.path.starts_with(&prefix) && hd::map_of(&o.path).is_some_and(|s| hd::wanted(&s))), "always encounter map {map} was not written");
        }
    }
}
