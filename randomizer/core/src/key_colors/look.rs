use std::collections::BTreeMap as BM;

use super::ring::{self, Ring};
use super::{item_of, of, painted, ring_of, Colors, Paint};
use crate::bfres;
use crate::dungeon_packs::{Kind, Pack};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::song_models::{rename, tex_file, NAMES};
use crate::staging::Out;
use crate::tex::shift::{lin, luma, srgb};
use crate::tex::{bntx, repaint, surface};
use crate::zs;

pub const SMALL_MODEL: &str = "Obj_Dungeon_SmallKey";
pub const SMALL_MATERIAL: &str = "Mt_Obj_Dungeon_SmallKey";
pub const SMALL_TEX: &str = "Mt_Obj_Dungeon_SmallKey_Alb";
pub const BOSS_MODEL: &str = "Item_Dungeon_BossKey";
pub const GEM_MATERIAL: &str = "Mt_Item_Dungeon_BossKey_Gem";
pub const BOSS_TEX: &str = "Mt_Item_Dungeon_BossKey_Emc";
pub const SHINE: &str = "ns_emission_intensity";
pub const GEM_COLORS: [&str; 3] = ["ns_param_color0", "ns_param_color1", "ns_param_color2"];

pub fn model(kind: Kind) -> &'static str {
    if kind == Kind::Small { SMALL_MODEL } else { BOSS_MODEL }
}

pub fn source_tex(kind: Kind) -> &'static str {
    if kind == Kind::Small { SMALL_TEX } else { BOSS_TEX }
}

pub fn tex(p: Pack) -> Option<String> {
    let x: &Paint = of(p)?;
    Some(match p.kind {
        Kind::Small => format!("Mt_Obj_Dungeon_SKey_{}_Alb", x.code),
        _ => format!("Mt_Item_Dungeon_BKy_{}_Emc", x.code),
    })
}

pub fn model_file(project: &str, fmdb: &str) -> String {
    format!("Model/{project}.{fmdb}.bfres.zs")
}

pub fn attached(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

pub fn size_peer(path: &str) -> Option<String> {
    if path == model_file(super::tcg_ring::PROJECT, SMALL_MODEL) {
        return Some(model_file(SMALL_MODEL, SMALL_MODEL));
    }
    if path == attached(super::tcg_ring::PROJECT) {
        return Some(attached(SMALL_MODEL));
    }
    for (p, _) in [Kind::Small, Kind::Boss].into_iter().flat_map(painted) {
        let m: &str = model(p.kind);
        for project in [item_of(p), ring_of(p)].into_iter().flatten() {
            if path == model_file(&project, m) {
                return Some(model_file(m, m));
            }
            if p.kind == Kind::Small && path == attached(&project) {
                return Some(attached(m));
            }
        }
        if path == tex_file(&tex(p)?) {
            return Some(tex_file(source_tex(p.kind)));
        }
    }
    None
}

pub fn size_added(path: &str) -> Option<(String, u64)> {
    let ring: bool = painted(Kind::Small).into_iter().filter_map(|(p, _)| ring_of(p)).chain([super::tcg_ring::PROJECT.to_string()]).any(|r| path == model_file(&r, SMALL_MODEL));
    ring.then(|| (model_file(SMALL_MODEL, SMALL_MODEL), ring::SPARE as u64))
}

pub fn mean(b: &[u8]) -> Res<f32> {
    let ts: Vec<bntx::Tex> = bntx::parse(b)?;
    let t: &bntx::Tex = ts.first().ok_or(E::Format("key colours: the key texture file is empty"))?;
    let img: crate::tex::image::Img = surface::decode(b, t)?;
    let n: usize = img.px.len() / 4;
    let sum: f32 = img.px.chunks_exact(4).map(|c| luma(lin([c[0], c[1], c[2]]))).sum();
    if n == 0 || sum <= 0.0 { Err(E::Format("key colours: the key texture is black")) } else { Ok(sum / n as f32) }
}

pub fn metal(px: [u8; 3], to: [u8; 3], mean: f32) -> [u8; 3] {
    let k: f32 = luma(lin(px)) / mean;
    srgb(lin(to).map(|v| v * k))
}

pub fn glow(px: [u8; 3], gem: [f32; 3]) -> [u8; 3] {
    let c: [f32; 3] = lin(px);
    let white: f32 = c[0].min(c[1]).min(c[2]);
    let pure: f32 = c[0].max(c[1]).max(c[2]) - white;
    srgb(gem.map(|v| white + pure * v))
}

pub fn shade(old: [f32; 4], gem: [f32; 3]) -> [f32; 4] {
    let top: f32 = old[0].max(old[1]).max(old[2]);
    [gem[0] * top, gem[1] * top, gem[2] * top, old[3]]
}

fn key(keys: &BM<String, u64>, name: &str) -> Res<u64> {
    keys.get(name).copied().ok_or_else(|| E::Msg(format!("key colours: the shader name table lacks {name}")))
}

fn retitle(b: &mut [u8], from: &str, to: &str, what: &str) -> Res<()> {
    match rename(b, from, to)? {
        0 => Err(E::Msg(format!("key colours: {what} does not name {from}, the game files differ"))),
        _ => Ok(()),
    }
}

pub fn small(raw: &[u8], keys: &BM<String, u64>, shine: f32, to: &str) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    let at: usize = bfres::scalar(&bfres::mats(&b)?, SMALL_MATERIAL, key(keys, SHINE)?).ok_or(E::Format("key colours: the small key has no shine, the game files differ"))?.at;
    bfres::write1(&mut b, at, shine)?;
    retitle(&mut b, SMALL_TEX, to, "the small key model")?;
    Ok(b)
}

pub fn boss(raw: &[u8], keys: &BM<String, u64>, gem: [f32; 3], to: &str) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    let ms: Vec<bfres::Mat> = bfres::mats(&b)?;
    for n in GEM_COLORS {
        let at: usize = bfres::find(&ms, GEM_MATERIAL, key(keys, n)?).ok_or_else(|| E::Msg(format!("key colours: the gem has no {n}, the game files differ")))?.at;
        let old: [f32; 4] = bfres::read4(&b, at)?;
        bfres::write4(&mut b, at, shade(old, gem))?;
    }
    retitle(&mut b, BOSS_TEX, to, "the boss key model")?;
    Ok(b)
}

struct Source {
    model: Vec<u8>,
    model_dict: Option<u32>,
    tex: Vec<u8>,
    tex_dict: Option<u32>,
    mean: f32,
    anim: Option<(Vec<u8>, usize)>,
    ring: Option<Ring>,
}

fn source(rf: &mut Romfs, kind: Kind, c: Colors) -> Res<Source> {
    let m: &str = model(kind);
    let mz: Vec<u8> = rf.read(&model_file(m, m))?;
    let tz: Vec<u8> = rf.read(&tex_file(source_tex(kind)))?;
    let tex: Vec<u8> = rf.zs.decompress(&tz)?;
    let anim: Option<(Vec<u8>, usize)> = if kind == Kind::Small {
        let z: Vec<u8> = rf.read(&attached(m))?;
        let n: usize = rf.zs.decompress(&z)?.len();
        Some((z, n))
    } else {
        None
    };
    let model: Vec<u8> = rf.zs.decompress(&mz)?;
    let ring: Option<Ring> = if kind == Kind::Small && c.rings != 0 && !c.tinted(kind) { Some(ring::model(&model)?) } else { None };
    Ok(Source { model, model_dict: zs::dict_of(&mz), mean: mean(&tex)?, tex, tex_dict: zs::dict_of(&tz), anim, ring })
}

fn one(outs: &mut Vec<Out>, s: &Source, keys: &BM<String, u64>, c: Colors, p: Pack, x: &Paint, sealed: Option<&Ring>) -> Res<()> {
    let bad = || E::Msg(format!("key colours: {} has no colour", p.name()));
    let (project, to): (String, String) = (c.item(p).ok_or_else(bad)?, tex(p).ok_or_else(bad)?);
    let shape: &[u8] = match (sealed.or(s.ring.as_ref()), c.ring(p)) {
        (Some(r), true) => &r.bytes,
        (None, true) => return Err(E::Msg(format!("key colours: the keyring of {} has no model", p.name()))),
        _ => &s.model,
    };
    if !c.tinted(p.kind) {
        outs.push(Out { path: model_file(&project, model(p.kind)), old: 0, new: shape.len(), z: zs::compress_raw(shape, s.model_dict)? });
        if let Some((z, n)) = &s.anim {
            outs.push(Out { path: attached(&project), old: 0, new: *n, z: z.clone() });
        }
        return Ok(());
    }
    let mut t: Vec<u8> = s.tex.clone();
    let (m, n): (Vec<u8>, repaint::Count) = if p.kind == Kind::Small {
        (small(shape, keys, x.shine, &to)?, repaint::repaint(&mut t, &|px| metal(px, x.metal, s.mean))?)
    } else {
        let gem: [f32; 3] = x.gem.ok_or_else(bad)?;
        (boss(&s.model, keys, gem, &to)?, repaint::repaint(&mut t, &|px| glow(px, gem))?)
    };
    if n.changed == 0 {
        return Err(E::Msg(format!("key colours: the texture of {} could not be recoloured", p.name())));
    }
    retitle(&mut t, source_tex(p.kind), &to, "the key texture")?;
    outs.push(Out { path: model_file(&project, model(p.kind)), old: 0, new: m.len(), z: zs::compress_raw(&m, s.model_dict)? });
    outs.push(Out { path: tex_file(&to), old: 0, new: t.len(), z: zs::compress_raw(&t, s.tex_dict)? });
    if let Some((z, n)) = &s.anim {
        outs.push(Out { path: attached(&project), old: 0, new: *n, z: z.clone() });
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, c: Colors) -> Res<()> {
    let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES)?)?;
    for kind in [Kind::Small, Kind::Boss].into_iter().filter(|k| c.on(*k)) {
        let s: Source = source(rf, kind, c)?;
        for (p, x) in c.painted().into_iter().filter(|(p, _)| p.kind == kind) {
            let sealed: Option<Ring> = if c.ring(p) && c.tinted(kind) { Some(ring::sealed(&s.model, &ring::mask(rf, p.dungeon)?)?) } else { None };
            one(outs, &s, &keys, c, p, x, sealed.as_ref())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_colors::PAINTS;
    use crate::tex::image::Img;

    const ALL: Colors = Colors { small: true, boss: true, rings: 0 };

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn texture_names_keep_their_length_and_their_end() {
        for (p, _) in ALL.painted() {
            let (t, from): (String, &str) = (tex(p).unwrap(), source_tex(p.kind));
            assert_eq!(t.len(), from.len(), "{t}");
            assert_eq!(t[t.len() - 4..], from[from.len() - 4..], "{t}");
            assert_ne!(t, from);
            assert_eq!(size_peer(&tex_file(&t)), Some(tex_file(from)));
        }
        assert_eq!(size_peer("Model/Item_SmallKey_Fire.Obj_Dungeon_SmallKey.bfres.zs").as_deref(), Some("Model/Obj_Dungeon_SmallKey.Obj_Dungeon_SmallKey.bfres.zs"));
        assert_eq!(size_peer("Model/Item_SmallKey_Fire.anim.bfres.zs").as_deref(), Some("Model/Obj_Dungeon_SmallKey.anim.bfres.zs"));
        assert_eq!(size_peer("Model/Item_BossKey_Fire.anim.bfres.zs"), None);
        assert_eq!(size_peer("Model/Obj_Dungeon_SmallKey.Obj_Dungeon_SmallKey.bfres.zs"), None);
    }

    #[test]
    fn a_gem_keeps_its_white_glints_and_takes_the_colour_for_the_rest() {
        let blue: [f32; 3] = [0.0, 0.2, 1.0];
        assert_eq!(glow([255, 255, 255], blue), [255, 255, 255]);
        assert_eq!(glow([0, 0, 0], blue), [0, 0, 0]);
        let c: [u8; 3] = glow([255, 0, 0], blue);
        assert!(c[0] == 0 && c[2] == 255 && c[1] < 128, "{c:?}");
        assert_eq!(shade([0.5, 0.0, 0.1, 1.0], blue), [0.0, 0.1, 0.5, 1.0]);
        assert_eq!(metal([128, 128, 128], [200, 30, 20], luma(lin([128, 128, 128]))), [200, 30, 20]);
    }

    #[test]
    fn only_the_gem_changes_on_a_boss_key() {
        let Some(mut rf) = real() else { return };
        let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES).unwrap()).unwrap();
        let raw: Vec<u8> = rf.read_zs(&model_file(BOSS_MODEL, BOSS_MODEL)).unwrap();
        for x in PAINTS {
            let Some(gem) = x.gem else { continue };
            let to: String = tex(Pack { kind: Kind::Boss, dungeon: x.dungeon }).unwrap();
            let b: Vec<u8> = boss(&raw, &keys, gem, &to).unwrap();
            assert_eq!(b.len(), raw.len());
            let (old, new): (Vec<bfres::Mat>, Vec<bfres::Mat>) = (bfres::mats(&raw).unwrap(), bfres::mats(&b).unwrap());
            assert_eq!(old, new);
            let mut seen: usize = 0;
            for m in &old {
                for p in m.params.iter().filter(|p| p.kind == bfres::VEC4) {
                    let same: bool = bfres::read4(&raw, p.at).unwrap() == bfres::read4(&b, p.at).unwrap();
                    let gems: bool = m.name == GEM_MATERIAL && GEM_COLORS.iter().any(|n| keys[*n] == p.key);
                    assert_eq!(same, !gems, "{} {}", x.name, m.name);
                    seen += usize::from(gems);
                }
            }
            assert_eq!(seen, GEM_COLORS.len());
            let mut back: Vec<u8> = b.clone();
            rename(&mut back, &to, BOSS_TEX).unwrap();
            let spots: Vec<usize> = (0..raw.len()).filter(|i| raw[*i] != back[*i]).collect();
            let gem_at: Vec<usize> = GEM_COLORS.iter().map(|n| bfres::find(&old, GEM_MATERIAL, keys[*n]).unwrap().at).collect();
            assert!(spots.iter().all(|i| gem_at.iter().any(|a| (*a..*a + 12).contains(i))), "{}", x.name);
        }
    }

    #[test]
    fn the_gold_of_a_boss_key_never_reads_the_gem_texture() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(&model_file(BOSS_MODEL, BOSS_MODEL)).unwrap();
        let hits: usize = raw.windows(BOSS_TEX.len()).filter(|w| *w == BOSS_TEX.as_bytes()).count();
        assert_eq!(hits, 1);
        assert_eq!(bfres::mats(&raw).unwrap().iter().map(|m| m.name.as_str()).collect::<Vec<&str>>(), ["Mt_Item_Dungeon_BossKey", GEM_MATERIAL]);
    }

    fn average(b: &[u8]) -> [f32; 3] {
        let t: Vec<bntx::Tex> = bntx::parse(b).unwrap();
        let img: Img = surface::decode(b, &t[0]).unwrap();
        let n: f32 = (img.px.len() / 4) as f32;
        let mut s: [f32; 3] = [0.0; 3];
        for c in img.px.chunks_exact(4) {
            let l: [f32; 3] = lin([c[0], c[1], c[2]]);
            s = [s[0] + l[0], s[1] + l[1], s[2] + l[2]];
        }
        s.map(|v| v / n)
    }

    #[test]
    fn the_game_files_give_every_key_its_model_texture_and_animation() {
        let Some(mut rf) = real() else { return };
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, &mut outs, ALL).unwrap();
        assert_eq!(outs.len(), 8 * 3 + 6 * 2);
        for o in &outs {
            assert!(size_peer(&o.path).is_some_and(|p| rf.has(&p).unwrap()), "{}", o.path);
            assert!(!rf.has(&o.path).unwrap(), "{}", o.path);
            assert_eq!(rf.zs.decompress(&o.z).unwrap().len(), o.new, "{}", o.path);
        }
        let flag: &[u8] = b"LoadAttachAnim.flag";
        for kind in [Kind::Small, Kind::Boss] {
            let m: &str = model(kind);
            let raw: Vec<u8> = rf.read_zs(&model_file(m, m)).unwrap();
            let flagged: bool = raw.windows(flag.len()).any(|w| w == flag);
            assert_eq!(flagged, rf.has(&attached(m)).unwrap());
            for (p, _) in painted(kind) {
                assert_eq!(outs.iter().any(|o| o.path == attached(&item_of(p).unwrap())), flagged, "{}", p.name());
            }
        }
        for (p, x) in painted(Kind::Small) {
            let o: &Out = outs.iter().find(|o| o.path == tex_file(&tex(p).unwrap())).unwrap();
            let b: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
            assert_eq!(bntx::parse(&b).unwrap()[0].name, tex(p).unwrap());
            let (got, want): ([f32; 3], [f32; 3]) = (average(&b), lin(x.metal));
            assert!((0..3).all(|k| (got[k] - want[k]).abs() < 0.03), "{} {got:?} {want:?}", x.name);
        }
        let rings: u8 = crate::key_colors::ring_bits(|d| d == "FireTemple" || d == "BottomOfTheWell");
        let mut plain: Vec<Out> = Vec::new();
        stage(&mut rf, &mut plain, Colors { small: false, boss: false, rings }).unwrap();
        assert_eq!(plain.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), ["Model/Item_KeyRing_Fire.Obj_Dungeon_SmallKey.bfres.zs", "Model/Item_KeyRing_Fire.anim.bfres.zs", "Model/Item_KeyRing_Well.Obj_Dungeon_SmallKey.bfres.zs", "Model/Item_KeyRing_Well.anim.bfres.zs"]);
        let ring: Vec<u8> = rf.zs.decompress(&plain[0].z).unwrap();
        assert!(ring.windows(SMALL_TEX.len()).any(|w| w == SMALL_TEX.as_bytes()));
        assert_eq!(size_added(&plain[0].path), Some((model_file(SMALL_MODEL, SMALL_MODEL), 6)));
        assert_eq!(crate::fres::model::read(&ring).unwrap().ns, ring::KEYS + 1);
        assert_eq!(size_added("Model/Item_SmallKey_Fire.Obj_Dungeon_SmallKey.bfres.zs"), None);
        let mut mixed: Vec<Out> = Vec::new();
        stage(&mut rf, &mut mixed, Colors { small: true, boss: false, rings }).unwrap();
        assert_eq!(mixed.len(), 8 * 3);
        for o in &mixed {
            assert!(size_peer(&o.path).is_some_and(|p| rf.has(&p).unwrap()), "{}", o.path);
        }
        let tinted: &Out = mixed.iter().find(|o| o.path == "Model/Item_KeyRing_Fire.Obj_Dungeon_SmallKey.bfres.zs").unwrap();
        let b: Vec<u8> = rf.zs.decompress(&tinted.z).unwrap();
        assert_eq!(crate::fres::model::read(&b).unwrap().ns, ring::SPARE + 1);
        assert!(!b.windows(SMALL_TEX.len()).any(|w| w == SMALL_TEX.as_bytes()));
        assert!(b.windows(27).any(|w| w == b"Mt_Obj_Dungeon_SKey_Fir_Alb"));
        assert!(!mixed.iter().any(|o| o.path.contains("Item_SmallKey_Fire")) && mixed.iter().any(|o| o.path.contains("Item_SmallKey_Water")));
        let only: usize = {
            let mut o: Vec<Out> = Vec::new();
            stage(&mut rf, &mut o, Colors { small: false, boss: true, rings: 0 }).unwrap();
            o.len()
        };
        assert_eq!(only, 12);
    }

    #[test]
    fn every_dungeon_key_and_keyring_file_keeps_its_size_peer_and_its_added_room() {
        let key: String = model_file(SMALL_MODEL, SMALL_MODEL);
        for (p, _) in painted(Kind::Small) {
            let (item, ring_name): (String, String) = (item_of(p).unwrap(), ring_of(p).unwrap());
            for project in [&item, &ring_name] {
                assert_eq!(size_peer(&model_file(project, SMALL_MODEL)), Some(key.clone()), "{project}");
                assert_eq!(size_peer(&attached(project)), Some(attached(SMALL_MODEL)), "{project}");
            }
            assert_eq!(size_added(&model_file(&ring_name, SMALL_MODEL)), Some((key.clone(), ring::SPARE as u64)), "{ring_name}");
            assert_eq!(size_added(&model_file(&item, SMALL_MODEL)), None, "{item}");
        }
        for (p, _) in painted(Kind::Boss) {
            let item: String = item_of(p).unwrap();
            assert_eq!(size_peer(&model_file(&item, BOSS_MODEL)), Some(model_file(BOSS_MODEL, BOSS_MODEL)), "{item}");
            assert_eq!(size_peer(&attached(&item)), None, "{item}");
            assert_eq!(size_added(&model_file(&item, BOSS_MODEL)), None, "{item}");
        }
    }

    #[test]
    fn the_treasure_chest_game_keyring_files_take_the_small_key_s_sizes_and_room_for_the_spare_shapes() {
        let key: String = model_file(SMALL_MODEL, SMALL_MODEL);
        assert_eq!(size_peer("Model/Item_KeyRing_Market.Obj_Dungeon_SmallKey.bfres.zs"), Some(key.clone()));
        assert_eq!(size_peer("Model/Item_KeyRing_Market.anim.bfres.zs"), Some(attached(SMALL_MODEL)));
        assert_eq!(size_added("Model/Item_KeyRing_Market.Obj_Dungeon_SmallKey.bfres.zs"), Some((key, ring::SPARE as u64)));
    }
}
