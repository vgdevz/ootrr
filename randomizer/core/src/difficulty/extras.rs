use std::collections::HashMap as Map;

use crate::byml::Node;
use crate::byml::Byml as By;
use crate::error::Res;
use crate::flow_locations::dict_id;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::qol::Have;

pub const SCENES: &str = "Banc";
pub const MORE_SCENES: &str = "AoC1";
pub const ANY_EXT: &str = ".byml.zs";
pub const EXT: &str = ".bcett.byml.zs";
pub const SKIP_DIR: &str = "Banc/DreamWorld/";
pub const ROOM: &str = "DefaultDungeonRoomIndex";
pub const KEYS: &[&str] = &["Dynamic", "Gyaml", "Hash", "Phive", "Rotate", "SRTHash", "Translate"];
pub const TIED: &[&str] = &["Event", "GameData", "Drop__"];
pub const OWN: u32 = 2;

pub fn tally(n: &Node, out: &mut Map<u64, u32>) {
    match n {
        Node::Map(m) => m.iter().for_each(|e| tally(&e.1, out)),
        Node::Arr(a) => a.iter().for_each(|v| tally(v, out)),
        Node::U64(x) => *out.entry(*x).or_insert(0) += 1,
        Node::I64(x) => *out.entry(*x as u64).or_insert(0) += 1,
        _ => {}
    }
}

pub fn gyaml(a: &Node) -> &str {
    a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("")
}

pub fn pos(a: &Node) -> Option<[f32; 3]> {
    match a.get("Translate")?.as_arr()? {
        [Node::F32(x), Node::F32(y), Node::F32(z)] => Some([*x, *y, *z]),
        _ => None,
    }
}

pub fn room(a: &Node) -> Option<i32> {
    match a.get("Dynamic")?.get(ROOM)? {
        Node::I32(r) => Some(*r),
        _ => None,
    }
}

pub fn own_body(a: &Node, h: u64) -> bool {
    let want: Node = Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))]);
    a.get("Phive") == Some(&want)
}

pub fn tied(a: &Node) -> bool {
    match a.get("Dynamic") {
        Some(Node::Map(m)) => m.iter().any(|e| TIED.iter().any(|t| e.0.contains(t))),
        Some(_) => true,
        None => false,
    }
}

pub fn fresh(seen: &mut Map<u64, u32>, rng: &mut Rng) -> u64 {
    loop {
        let h: u64 = rng.next_u64();
        if h > u32::MAX as u64 && !seen.contains_key(&h) {
            seen.insert(h, OWN);
            return h;
        }
    }
}

pub fn boss_rooms(y: &By) -> Vec<Option<i32>> {
    y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter(|a| crate::difficulty::horde::BOSSY.iter().any(|b| gyaml(a).starts_with(b))).map(room).collect()
}

pub fn raw(rf: &mut Romfs, have: Have, path: &str) -> Res<(Vec<u8>, Option<u32>)> {
    let z: Vec<u8> = match have(path) {
        Some(b) => b,
        None => rf.read(path)?,
    };
    Ok((rf.zs.decompress(&z)?, dict_id(&z)))
}

pub fn files(rf: &Romfs) -> Res<Vec<String>> {
    let mut out: Vec<String> = rf.list(SCENES)?;
    out.extend(rf.list(MORE_SCENES)?);
    out.retain(|f| f.ends_with(ANY_EXT));
    out.sort();
    Ok(out)
}
