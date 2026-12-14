use std::fs;
use std::path::PathBuf as PB;

use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const WHITE_BASE: &str = "Enemy_Bubble_White";
pub const WHITE: &str = "Enemy_C_BubbleWhite";
pub const GREEN_BIG_BASE: &str = "Enemy_Bubble_Green_Big";
pub const GREEN_BIG: &str = "Enemy_C_BubbleGreenBig";
pub const BLUE: &str = "Enemy_Bubble_Blue";
pub const PAIRS: [(&str, &str); 2] = [(WHITE_BASE, WHITE), (GREEN_BIG_BASE, GREEN_BIG)];

const REF: &str = "PerceptionReceiverRef";
const WHITE_DISCOVER_RANGE: f32 = 12.0;
const INTUITION_RANGE: f32 = 4.0;
const FULL_ANGLE: f32 = 180.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

fn patch_white_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Map(ref mut root) = by.root else {
        return Err(E::Format("bubble fix: white perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == "SightParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: white perception has no SightParam"))?;
    sight.set("DiscoverHorizontalRange", Nd::F32(WHITE_DISCOVER_RANGE));
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == "IntuitionParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: white perception has no IntuitionParam"))?;
    intui.set("Range", Nd::F32(INTUITION_RANGE));
    by.write()
}

fn patch_green_big_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Map(ref mut root) = by.root else {
        return Err(E::Format("bubble fix: green big perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == "SightParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: green big perception has no SightParam"))?;
    sight.set("DiscoverAngle", Nd::F32(FULL_ANGLE));
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == "IntuitionParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: green big perception has no IntuitionParam"))?;
    intui.set("Range", Nd::F32(INTUITION_RANGE));
    by.root.set("UseIntuition", Nd::Bool(true));
    by.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("bubble copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let src_perc: String = pk::perception_file(from);
    let e: &Entry = base.iter().find(|e| e.name == src_perc).ok_or(E::Format("bubble fix: perception bgyml missing from pack"))?;
    let patched: Vec<u8> = if class == WHITE {
        patch_white_perc(&e.data)?
    } else if class == GREEN_BIG {
        patch_green_big_perc(&e.data)?
    } else {
        return Err(E::Msg(format!("bubble copy: unknown class {class}")));
    };
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patched });
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(REF, format!("?{dst_perc}"))])? });
    Ok(out)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[WHITE, GREEN_BIG])
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, classes, base_of, build)?;
    for c in classes {
        let from: &str = base_of(c).ok_or_else(|| E::Msg(format!("bubble copy: unknown class {c}")))?;
        let parent: u32 = rst.get(&pk::perception_file(from)).ok_or(E::Format("bubble copy: the perception file has no size table entry"))?;
        m.sizes.push((pk::perception_file(c), parent));
    }
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("bubble copy: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sarc;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn bubble_pack_patches_update_perception_on_custom_copies() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[WHITE, GREEN_BIG]).unwrap();
        let w_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(WHITE)).unwrap();
        let w_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&w_out.z).unwrap()).unwrap();
        let w_by: By = By::parse(&w_es.iter().find(|e| e.name == pk::perception_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_by.root.get("SightParam").and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(WHITE_DISCOVER_RANGE)));
        assert_eq!(w_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));

        let g_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(GREEN_BIG)).unwrap();
        let g_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&g_out.z).unwrap()).unwrap();
        let g_by: By = By::parse(&g_es.iter().find(|e| e.name == pk::perception_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_by.root.get("SightParam").and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(g_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        assert_eq!(g_by.root.get("UseIntuition"), Some(&Nd::Bool(true)));
    }
}
