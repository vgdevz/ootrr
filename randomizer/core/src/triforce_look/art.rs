//! The Triforce piece's texture maps. They are the artist's maps (see `tools/triforce_piece.py`),
//! already encoded in the formats and mip layouts of the gold Skulltula token's textures, whose
//! files carry them: the build copies a token texture, swaps its data for the piece's and gives
//! it the piece's name. Any change in the game's token textures makes the build refuse.

use crate::error::{Error as E, Res};
use crate::tex::bntx::{self, Tex};

/// The token material's maps the piece repaints. Its fourth one, the shared fake specular
/// `CmnTex_Chara_Fake_Specular_Obj_Rupee_Metal_Emc`, stays.
pub const MAPS: [(&str, &[u8]); 5] = [
    ("Alb", include_bytes!("../../assets/triforce_piece/Alb.blocks")),
    ("Nrm", include_bytes!("../../assets/triforce_piece/Nrm.blocks")),
    ("Rgh", include_bytes!("../../assets/triforce_piece/Rgh.blocks")),
    ("Mtl", include_bytes!("../../assets/triforce_piece/Mtl.blocks")),
    ("AO", include_bytes!("../../assets/triforce_piece/AO.blocks")),
];
/// What each token texture must be for the blocks to fit: format, width, height, data size.
pub const LAYOUT: [(&str, u32, usize, usize, usize); 5] = [
    ("Alb", 0x3406, 512, 512, 90112),
    ("Nrm", 0x2f01, 384, 384, 141824),
    ("Rgh", 0x1d01, 384, 384, 101376),
    ("Mtl", 0x1d01, 384, 384, 101376),
    ("AO", 0x1d01, 384, 384, 101376),
];

pub fn old_name(sfx: &str) -> String {
    format!("Mt_{}_{sfx}", super::SRC_FMDB)
}

/// The piece's texture name: the token's with the model name swapped, so it keeps its length and
/// its ending, which the game's name lookups read.
pub fn new_name(sfx: &str) -> String {
    format!("Mt_{}_{sfx}", super::FMDB)
}

pub fn tex_file(name: &str) -> String {
    format!("Tex/{name}.bntx.zs")
}

pub fn sources() -> Vec<String> {
    MAPS.iter().map(|(s, _)| tex_file(&old_name(s))).collect()
}

/// The token texture `raw` (decompressed) turned into the piece's map `sfx`.
pub fn texture(raw: &[u8], sfx: &str) -> Res<Vec<u8>> {
    let blocks: &[u8] = MAPS.iter().find(|m| m.0 == sfx).map(|m| m.1).ok_or_else(|| E::Msg(format!("triforce piece: no {sfx} map")))?;
    let (_, fmt, w, h, size) = *LAYOUT.iter().find(|l| l.0 == sfx).ok_or_else(|| E::Msg(format!("triforce piece: no {sfx} layout")))?;
    let t: Tex = bntx::parse(raw)?.into_iter().next().ok_or_else(|| E::Msg(format!("triforce piece: the token's {sfx} file holds no texture")))?;
    if (t.fmt, t.w, t.h, t.size, blocks.len()) != (fmt, w, h, size, size) || t.name != old_name(sfx) {
        return Err(E::Msg(format!("triforce piece: the token's {sfx} texture is not the one the piece's map was made for, the game files differ")));
    }
    let mut out: Vec<u8> = raw.to_vec();
    out.get_mut(t.off..t.off + t.size).ok_or_else(|| E::Msg(format!("triforce piece: the token's {sfx} data leaves its file")))?.copy_from_slice(blocks);
    if crate::song_models::rename(&mut out, &old_name(sfx), &new_name(sfx))? == 0 {
        return Err(E::Msg(format!("triforce piece: the token's {sfx} file does not carry its name")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;
    use crate::tex::write::{self, Pic};
    use std::path::PathBuf as PB;

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        p.join("Tex").is_dir().then_some(p)
    }

    #[test]
    fn every_map_fits_the_token_texture_it_replaces() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (sfx, blocks) in MAPS {
            let raw: Vec<u8> = rf.read_zs(&tex_file(&old_name(sfx))).unwrap();
            let out: Vec<u8> = texture(&raw, sfx).unwrap();
            assert_eq!(out.len(), raw.len());
            let t: Tex = bntx::parse(&out).unwrap().remove(0);
            assert_eq!(t.name, new_name(sfx));
            assert_eq!(&out[t.off..t.off + t.size], blocks);
            let im = if crate::tex::surface::grey(t.fmt) { crate::tex::surface::mask(&out, &t).unwrap() } else { crate::tex::surface::decode(&out, &t).unwrap() };
            // The colour and the bumps have detail; the metalness is all metal.
            if sfx == "Alb" || sfx == "Nrm" || sfx == "Rgh" {
                assert!(im.px.chunks(4).any(|p| p[0] != im.px[0]), "{sfx} is flat");
            }
        }
        assert_eq!(new_name("Alb").len(), old_name("Alb").len());
    }

    fn load(dir: &std::path::Path, sfx: &str) -> Pic {
        let b: Vec<u8> = std::fs::read(dir.join(format!("{sfx}.raw"))).unwrap();
        let n = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let (w, h, ch): (usize, usize, usize) = (n(0), n(4), n(8));
        let px: Vec<[f32; 4]> = b[12..].chunks(ch).map(|c| match ch {
            1 => [c[0] as f32, c[0] as f32, c[0] as f32, 255.0],
            3 => [c[0] as f32, c[1] as f32, c[2] as f32, 255.0],
            _ => [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32],
        }).collect();
        assert_eq!(px.len(), w * h);
        Pic { w, h, px }
    }

    /// Remakes the `.blocks` files from the artist's maps. Run `py -I tools/triforce_piece.py raw
    /// <maps> <dir>`, then this test with TRIFORCE_RAW=<dir> and OOTRR_ROMFS set, `--ignored`.
    #[test]
    #[ignore]
    fn make_payloads() {
        let dir: PB = PB::from(std::env::var("TRIFORCE_RAW").expect("TRIFORCE_RAW"));
        let mut rf: Romfs = Romfs::open(&real().expect("OOTRR_ROMFS")).unwrap();
        let alb: Pic = load(&dir, "Alb");
        // The sheet is black between its islands.
        let have: Vec<bool> = alb.px.iter().map(|c| c[0].max(c[1]).max(c[2]) > 24.0).collect();
        let out: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("triforce_piece");
        std::fs::create_dir_all(&out).unwrap();
        for (sfx, ..) in MAPS {
            let mut p: Pic = load(&dir, sfx);
            if sfx == "Nrm" {
                // DirectX map (green down the picture) to the game's two channel one: X in the
                // colour, Y, pointing up the picture, in the alpha.
                for c in p.px.iter_mut() {
                    *c = [c[0], c[0], c[0], 255.0 - c[1]];
                }
            }
            let mut raw: Vec<u8> = rf.read_zs(&tex_file(&old_name(sfx))).unwrap();
            let (t, ls) = write::levels(&raw).unwrap();
            let mips: Vec<Pic> = write::chain(&p, Some(&have), t.w, t.h, ls.len(), t.fmt & 0xff == 6);
            write::write(&mut raw, &mips).unwrap();
            std::fs::write(out.join(format!("{sfx}.blocks")), &raw[t.off..t.off + t.size]).unwrap();
            eprintln!("{sfx}: {}x{} {} levels, {} bytes", t.w, t.h, ls.len(), t.size);
        }
    }
}
