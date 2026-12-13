use crate::byml::Node;
use crate::custom_enemies::tektites;
use crate::difficulty::wake;
use crate::error::{Error, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;

pub const PAIRS: [(&str, &str); 3] = [
    ("Enemy_IronKnuckle_Silver", "Enemy_C_KnuckleSilver"),
    ("Enemy_IronKnuckle_Black", "Enemy_C_KnuckleBlack"),
    ("Enemy_IronKnuckle_White", "Enemy_C_KnuckleWhite"),
];

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn origin(g: &str) -> &str {
    base_of(g).unwrap_or(g)
}

pub fn copies() -> Vec<&'static str> {
    PAIRS.iter().map(|p| p.1).collect()
}

pub fn shape() -> Vec<(String, Node)> {
    vec![(wake::KEY.to_string(), Node::Bool(true))]
}

pub fn woken(es: &[Entry]) -> bool {
    let k: &[u8] = wake::KEY.as_bytes();
    es.iter().any(|e| e.name == wake::TABLE && e.data.windows(k.len()).any(|w| w == k))
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(Error::Msg(format!("iron knuckle copies: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    if !woken(&out) {
        wake::patch_entries(&mut out)?;
    }
    out.push(Entry { name: tektites::actor_file(class), data: tektites::actor_param(from)? });
    Ok(out)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    tektites::placed_of(rf, outs, &copies())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    tektites::write_with(rf, pk, rst, classes, base_of, build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::Ainb;
    use crate::byml::Byml;
    use crate::custom_enemies::leevers::Made;
    use crate::rsizetable;
    use crate::sarc;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn each_copy_names_its_base_and_the_bases_pass_through() {
        for (b, c) in PAIRS {
            assert_eq!(base_of(c), Some(b));
            assert_eq!(origin(c), b);
            assert_eq!(origin(b), b);
            assert!(c.starts_with("Enemy_C_Knuckle") && crate::enemy_rando::data::data().unwrap().kind(c).is_some_and(|k| k.can_be_randomly_placed));
        }
        assert_eq!(base_of("Enemy_IronKnuckle_Silver"), None);
        assert_eq!(shape(), vec![(wake::KEY.to_string(), Node::Bool(true))]);
    }

    #[test]
    fn each_copy_kind_takes_its_kill_booleans_rank_body_needs_and_room_cap_from_its_base() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        for (b, c) in PAIRS {
            let (k, v) = (d.kind(c).unwrap(), d.kind(b).unwrap());
            assert!(k.can_be_randomly_placed && !v.can_be_randomly_placed, "{c}");
            assert_eq!(k.base.as_deref(), Some(b));
            assert_eq!((k.dies_by.clone(), k.rank, k.can_kill.clone(), k.soul.clone(), k.body.clone(), k.needs.clone()), (v.dies_by.clone(), v.rank, v.can_kill.clone(), v.soul.clone(), v.body.clone(), v.needs.clone()), "{c}");
            assert!(k.max_per_room.is_some() && v.max_per_room.is_some(), "{c}");
            assert!(k.outputs.as_ref().is_some_and(|o| o.iter().any(|x| x == "Dead") && o.iter().any(|x| x == "Logic_Alive")), "{c}");
        }
    }

    #[test]
    fn a_copy_pack_is_its_base_pack_with_the_wake_edit_and_its_own_actor_file_and_the_vanilla_packs_are_never_written() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = tektites::stage_with(&mut rf, &none, &t, &copies(), base_of, build).unwrap();
        for (b, c) in PAIRS {
            assert!(!m.outs.iter().any(|o| o.path == tektites::pack_of(b)), "{b}");
            let was: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(b)).unwrap()).unwrap();
            let o: &Out = m.outs.iter().find(|o| o.path == tektites::pack_of(c)).unwrap();
            let now: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            assert_eq!(now.len(), was.len() + 1, "{c}");
            let own: String = tektites::actor_file(c);
            let mut changed: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_none_or(|w| w.data != e.data)).map(|e| e.name.as_str()).collect();
            changed.sort();
            let mut want: Vec<&str> = vec![wake::SIT, wake::TABLE, own.as_str()];
            want.sort();
            assert_eq!(changed, want, "{c}");
            let sit: Ainb = Ainb::parse(&sarc::get(&now, wake::SIT).unwrap().data).unwrap();
            assert!(sit.find_els("QueryBlackboardGetBoolNoError").iter().any(|q| sit.prop_str(*q, "BlackboardKey") == Some(wake::KEY)), "{c}");
            let a: Byml = Byml::parse(&sarc::get(&now, &tektites::actor_file(c)).unwrap().data).unwrap();
            assert_eq!(a.root.get("$parent").and_then(Node::as_str), Some(format!("Work/Actor/{b}.engine__actor__ActorParam.gyml").as_str()));
        }
    }

    #[test]
    fn a_copy_pack_is_refused_when_the_base_pack_is_not_a_knight_pack() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let other: Vec<sarc::Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Stalfos.pack.zs").unwrap()).unwrap();
        assert!(build(&other, "Enemy_Stalfos", "Enemy_C_KnuckleSilver").is_err());
    }

    #[test]
    fn a_silver_pack_more_enemies_already_woke_gives_the_same_copy() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let plain: Vec<Entry> = sarc::parse(&rf.read_zs(wake::PACK).unwrap()).unwrap();
        let mut woke: Vec<Entry> = plain.clone();
        wake::patch_entries(&mut woke).unwrap();
        assert!(!woken(&plain) && woken(&woke));
        let (b, c): (&str, &str) = PAIRS[0];
        assert_eq!(build(&woke, b, c).unwrap(), build(&plain, b, c).unwrap());
    }
}
