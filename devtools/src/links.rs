use std::collections::{BTreeSet as BS, HashMap as HM};

use ootrr_core::byml::Node;
use ootrr_core::json::Json;

pub const AI: &str = "ai";
pub const SAME: &str = "same";
pub const FAR: &str = "far";

#[derive(Clone, Debug, PartialEq)]
pub struct Direct {
    pub hash: u64,
    pub kind: String,
    pub out: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: &'static str,
    pub label: String,
    pub hash: Option<u64>,
    pub members: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    pub direct: HM<u64, Vec<Direct>>,
    pub groups: Vec<Group>,
    pub of: HM<u64, Vec<usize>>,
}

fn hash(n: Option<&Node>) -> Option<u64> {
    match n? {
        Node::U64(h) => Some(*h),
        Node::I64(h) => Some(*h as u64),
        Node::U32(h) => Some(u64::from(*h)),
        _ => None,
    }
}

fn label(path: &str) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    file.split('.').next().unwrap_or(file).to_string()
}

fn members(list: &[Node], key: Option<&str>, known: &BS<u64>) -> Vec<u64> {
    let mut out: Vec<u64> = list.iter().filter_map(|n| hash(key.map_or(Some(n), |k| n.get(k)))).filter(|h| known.contains(h)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
pub fn read(docs: [Option<&Node>; 2]) -> Links {
    let docs: Vec<&Node> = docs.into_iter().flatten().collect();
    read_slice(&docs)
}

pub fn read_slice(docs: &[&Node]) -> Links {
    let known: BS<u64> = docs.iter().flat_map(|d| d.get("Actors").and_then(Node::as_arr).unwrap_or(&[])).filter_map(|a| hash(a.get("Hash"))).collect();
    let mut out: Links = Links::default();
    for a in docs.iter().flat_map(|d| d.get("Actors").and_then(Node::as_arr).unwrap_or(&[])) {
        let Some(me) = hash(a.get("Hash")) else {
            continue;
        };
        for l in a.get("Links").and_then(Node::as_arr).unwrap_or(&[]) {
            let (Some(to), Some(kind)) = (hash(l.get("Dst")), l.get("Name").and_then(Node::as_str)) else {
                continue;
            };
            if to == me || !known.contains(&to) {
                continue;
            }
            out.direct.entry(me).or_default().push(Direct { hash: to, kind: kind.to_string(), out: true });
            out.direct.entry(to).or_default().push(Direct { hash: me, kind: kind.to_string(), out: false });
        }
    }
    let mut seen: BS<Vec<u64>> = BS::new();
    let mut add = |kind: &'static str, label: String, gh: Option<u64>, m: Vec<u64>| {
        if m.len() < 2 || (kind == FAR && seen.contains(&m)) {
            return;
        }
        if kind == SAME {
            seen.insert(m.clone());
        }
        let i: usize = out.groups.len();
        for h in &m {
            out.of.entry(*h).or_default().push(i);
        }
        out.groups.push(Group { kind, label, hash: gh, members: m });
    };
    for d in docs {
        for g in d.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
            let name: String = g.get("Logic").and_then(Node::as_str).map(label).unwrap_or_default();
            let gh: Option<u64> = hash(g.get("Hash"));
            add(AI, name, gh, members(g.get("References").and_then(Node::as_arr).unwrap_or(&[]), Some("Reference"), &known));
        }
    }
    for (key, kind) in [("SimultaneousGroups", SAME), ("FarDeleteGroups", FAR)] {
        for d in docs {
            for g in d.get(key).and_then(Node::as_arr).unwrap_or(&[]) {
                add(kind, String::new(), None, members(g.as_arr().unwrap_or(&[]), None, &known));
            }
        }
    }
    out
}

impl Links {
    pub fn put(&self, h: u64, row: &mut Json) {
        let direct: &[Direct] = self.direct.get(&h).map(Vec::as_slice).unwrap_or(&[]);
        let groups: &[usize] = self.of.get(&h).map(Vec::as_slice).unwrap_or(&[]);
        if !direct.is_empty() {
            let d: Vec<Json> = direct.iter().map(|d| Json::obj().with("h", d.hash.to_string().into()).with("k", d.kind.as_str().into()).with("d", (if d.out { "to" } else { "from" }).into())).collect();
            row.put("links", Json::Arr(d));
        }
        if !groups.is_empty() {
            row.put("groups", Json::Arr(groups.iter().map(|i| Json::Int(*i as i64)).collect()));
        }
    }

    pub fn groups_json(&self) -> Json {
        Json::Arr(
            self.groups
                .iter()
                .map(|g| {
                    let mut o: Json = Json::obj().with("k", g.kind.into()).with("n", g.label.as_str().into()).with("m", Json::Arr(g.members.iter().map(|h| Json::Str(h.to_string())).collect()));
                    if let Some(h) = g.hash {
                        o.put("h", h.to_string().into());
                    }
                    o
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(h: u64, links: &[(&str, u64)]) -> Node {
        let mut m: Vec<(String, Node)> = vec![("Hash".into(), Node::U64(h)), ("Gyaml".into(), Node::Str("A".into()))];
        if !links.is_empty() {
            let l: Vec<Node> = links.iter().map(|(n, d)| Node::Map(vec![("Dst".into(), Node::U64(*d)), ("Name".into(), Node::Str((*n).into())), ("Src".into(), Node::U64(h))])).collect();
            m.push(("Links".into(), Node::Arr(l)));
        }
        Node::Map(m)
    }

    fn hashes(v: &[u64]) -> Node {
        Node::Arr(v.iter().map(|h| Node::U64(*h)).collect())
    }

    fn stat(actors: Vec<Node>, ai: Vec<(&str, Vec<u64>)>, same: Vec<Vec<u64>>, far: Vec<Vec<u64>>) -> Node {
        let ai: Vec<Node> = ai
            .into_iter()
            .map(|(l, m)| Node::Map(vec![("Logic".into(), Node::Str(l.into())), ("References".into(), Node::Arr(m.into_iter().map(|h| Node::Map(vec![("Reference".into(), Node::U64(h))])).collect()))]))
            .collect();
        Node::Map(vec![
            ("Actors".into(), Node::Arr(actors)),
            ("AiGroups".into(), Node::Arr(ai)),
            ("SimultaneousGroups".into(), Node::Arr(same.iter().map(|g| hashes(g)).collect())),
            ("FarDeleteGroups".into(), Node::Arr(far.iter().map(|g| hashes(g)).collect())),
        ])
    }

    #[test]
    fn a_link_is_told_to_its_source_and_from_its_target_and_one_to_nothing_is_dropped() {
        let d: Node = stat(vec![actor(1, &[("Reference", 2), ("ForSale", 3), ("Reference", 99), ("Reference", 1)]), actor(2, &[]), actor(3, &[])], vec![], vec![], vec![]);
        let l: Links = read([Some(&d), None]);
        let kinds = |h: u64| l.direct.get(&h).map(|v| v.iter().map(|x| (x.hash, x.kind.as_str(), x.out)).collect::<Vec<(u64, &str, bool)>>()).unwrap_or_default();
        assert_eq!(kinds(1), [(2, "Reference", true), (3, "ForSale", true)]);
        assert_eq!(kinds(2), [(1, "Reference", false)]);
        assert_eq!(kinds(3), [(1, "ForSale", false)]);
        assert!(l.groups.is_empty());
    }

    #[test]
    fn a_link_may_point_into_the_other_placement_file_of_the_map() {
        let s: Node = stat(vec![actor(1, &[("Reference", 2)])], vec![], vec![], vec![]);
        let dy: Node = Node::Map(vec![("Actors".into(), Node::Arr(vec![actor(2, &[])]))]);
        let l: Links = read([Some(&s), Some(&dy)]);
        assert_eq!(l.direct.get(&2).map(Vec::len), Some(1));
    }

    #[test]
    fn a_group_keeps_only_its_actors_of_this_map_and_a_far_delete_group_that_repeats_a_load_group_is_dropped() {
        let d: Node = stat(
            vec![actor(1, &[]), actor(2, &[]), actor(3, &[]), actor(4, &[])],
            vec![("Logic/Module/Room_Prefab/Room_Prefab_ab12.logic.module.ain", vec![1, 2, 77]), ("Logic/Root/M/M_1.logic.root.ain", vec![4, 88])],
            vec![vec![2, 3, 4], vec![1, 55]],
            vec![vec![4, 3, 2], vec![1, 3]],
        );
        let l: Links = read([Some(&d), None]);
        let g: Vec<(&str, &str, &[u64])> = l.groups.iter().map(|g| (g.kind, g.label.as_str(), g.members.as_slice())).collect();
        assert_eq!(g, [(AI, "Room_Prefab_ab12", &[1, 2][..]), (SAME, "", &[2, 3, 4][..]), (FAR, "", &[1, 3][..])]);
        assert_eq!(l.of.get(&2), Some(&vec![0, 1]));
        assert_eq!(l.of.get(&1), Some(&vec![0, 2]));
        assert_eq!(l.of.get(&4), Some(&vec![1]));
    }

    #[test]
    fn the_row_gives_links_and_group_numbers_and_the_groups_give_their_members_as_text() {
        let d: Node = stat(vec![actor(1, &[("Reference", 2)]), actor(2, &[])], vec![], vec![vec![1, 2]], vec![]);
        let l: Links = read([Some(&d), None]);
        let mut row: Json = Json::obj();
        l.put(1, &mut row);
        let first: &Json = &row.get("links").and_then(Json::as_arr).unwrap()[0];
        assert_eq!((first.get("h").and_then(Json::as_str), first.get("k").and_then(Json::as_str), first.get("d").and_then(Json::as_str)), (Some("2"), Some("Reference"), Some("to")));
        assert_eq!(row.get("groups").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let mut none: Json = Json::obj();
        l.put(7, &mut none);
        assert!(none.get("links").is_none() && none.get("groups").is_none());
        let all: Json = l.groups_json();
        let g: &Json = &all.as_arr().unwrap()[0];
        assert_eq!(g.get("k").and_then(Json::as_str), Some(SAME));
        assert_eq!(g.get("m").and_then(Json::as_arr).map(|m| m.len()), Some(2));
    }

    fn game_map(map: &str) -> Option<Links> {
        let root: String = std::env::var("OOTRR_ROMFS").ok()?;
        let mut fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let defs: Vec<crate::maps::Def> = crate::maps::list(&mut fs).unwrap();
        let d: &crate::maps::Def = defs.iter().find(|d| d.base == map).unwrap();
        let docs: Vec<Node> = ["Static", "Dynamic"].iter().map(|k| fs.view(&d.banc_rel(k)).unwrap()).collect();
        Some(read([Some(&docs[0]), Some(&docs[1])]))
    }

    #[test]
    fn the_fire_temple_bubble_belongs_to_a_room_group_and_a_load_group_and_has_no_link_of_its_own() {
        let Some(l) = game_map("FireTemple") else {
            return;
        };
        let me: u64 = 11457124562952553504;
        let groups: Vec<&Group> = l.of.get(&me).unwrap().iter().map(|i| &l.groups[*i]).collect();
        println!("example groups: {:?}", groups.iter().map(|g| (g.kind, g.label.as_str(), g.members.len())).collect::<Vec<(&str, &str, usize)>>());
        assert!(l.direct.get(&me).is_none());
        let ai: &Group = groups.iter().find(|g| g.kind == AI).unwrap();
        assert!(ai.label.starts_with("FireTemple_Level_Room_08_Prefab") && ai.members.len() >= 2 && ai.members.contains(&me));
        let same: &Group = groups.iter().find(|g| g.kind == SAME).unwrap();
        assert_eq!(same.members.len(), 20);
        assert!(groups.iter().all(|g| g.kind != FAR));
    }

    #[test]
    fn the_page_answer_gives_the_bubble_its_group_numbers_and_lists_the_groups_once() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut lib: crate::library::Library = crate::library::Library::open(crate::files::Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).unwrap();
        let names: crate::names::Names = crate::names::Names::load().ok().unwrap();
        let page: Json = lib.page("FireTemple", &names).unwrap();
        let groups: &[Json] = page.get("groups").and_then(Json::as_arr).unwrap();
        let rows: &[Json] = page.get("rows").and_then(Json::as_arr).unwrap();
        let row: &Json = rows.iter().find(|r| r.get("h").and_then(Json::as_str) == Some("11457124562952553504")).unwrap();
        let mine: Vec<i64> = row.get("groups").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_i64).collect();
        println!("answer: {} groups, {} rows, example group numbers {mine:?}, example links {:?}", groups.len(), rows.len(), row.get("links").is_some());
        assert_eq!(mine.len(), 2);
        for i in &mine {
            let g: &Json = &groups[*i as usize];
            assert!(g.get("m").and_then(Json::as_arr).unwrap().iter().any(|m| m.as_str() == Some("11457124562952553504")));
        }
        assert!(row.get("links").is_none());
    }

    #[test]
    fn a_barinade_shutter_names_the_actors_it_points_at_and_each_of_them_points_back() {
        let Some(l) = game_map("BarinadeStage") else {
            return;
        };
        let shutter: u64 = 8628099077522163800;
        let out: &Vec<Direct> = l.direct.get(&shutter).unwrap();
        println!("shutter links: {:?}", out);
        assert!(out.iter().all(|d| d.kind == "Reference" && d.out) && out.len() >= 2);
        let first: &Direct = &out[0];
        assert!(l.direct.get(&first.hash).unwrap().iter().any(|d| d.hash == shutter && !d.out));
    }
}
