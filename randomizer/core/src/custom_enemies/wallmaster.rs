use crate::ainb::{audit, Ainb};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Wallmaster";
pub const CLASS: &str = "Enemy_C_Wallmaster";
pub const KIND: &str = CLASS;
pub const WAIT: &str = "AI/Wallmaster.brain.wait.module.ainb";
const ACTIVE_KEY: &str = "IsActive";

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn patch_wait(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let query: usize = a.find_els("QueryLogicGetBool").into_iter().find(|&i| a.in_str(i, "PlugName") == Some(ACTIVE_KEY)).ok_or(E::Format("wallmaster fix: Wait module has no QueryLogicGetBool(IsActive)"))?;
    let sel: usize = (0..a.els.len()).find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|inp| inp.src == query as i16)).ok_or(E::Format("wallmaster fix: no Bool selector reads QueryLogicGetBool(IsActive)"))?;
    a.force_bool(sel, "Input", true)?;
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("wallmaster fix: Wait module failed audit: {}", errs.join("; "))));
    }
    a.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("wallmaster copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let e: &mut Entry = out.iter_mut().find(|e| e.name == WAIT).ok_or(E::Format("wallmaster fix: pack has no Wait module"))?;
    e.data = patch_wait(&e.data)?;
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param(from)? });
    Ok(out)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    pk::stage_with(rf, have, rst, &[CLASS], base_of, build)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsizetable;
    use crate::sarc;
    use std::path::PathBuf as PB;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn wallmaster_wait_patch_forces_is_active_and_passes_audit() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let pack_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&pack_out.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        assert!(es.iter().any(|x| x.name == pk::actor_file(CLASS)));
        let e: &Entry = es.iter().find(|x| x.name == WAIT).unwrap();
        let a: Ainb = Ainb::parse(&e.data).unwrap();
        assert!(audit(&a).is_empty());
        let g: usize = a.find_in(0, 1, "Input").unwrap();
        let inp: crate::ainb::Input = a.input(1, g).unwrap();
        assert!(inp.src < 0);
        assert_eq!(inp.val, &[1, 0, 0, 0]);
    }
}
