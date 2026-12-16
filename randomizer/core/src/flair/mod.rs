use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::error::Res;
use crate::flow_locations::dict_id;
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub mod buil;
pub mod gameover;
pub mod hud;
pub mod state;
pub mod ui;

pub(crate) fn edit_zs(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, path: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<()> {
    let orig_z: Vec<u8> = rf.read(path)?;
    let id: Option<u32> = dict_id(&orig_z);
    if let Some(i) = outs.iter().position(|o| o.path == path) {
        let raw: Vec<u8> = rf.zs.decompress(&outs[i].z)?;
        let out: Vec<u8> = f(&raw)?;
        let old: usize = outs[i].old;
        outs[i] = Out { path: path.to_string(), z: zs::compress_raw(&out, id)?, old, new: out.len() };
        return Ok(());
    }
    let local: PB = path.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    let src_z: Vec<u8> = if local.is_file() { fs::read(&local)? } else { orig_z };
    let raw: Vec<u8> = rf.zs.decompress(&src_z)?;
    let out: Vec<u8> = f(&raw)?;
    outs.push(Out { path: path.to_string(), z: zs::compress_raw(&out, id)?, old: raw.len(), new: out.len() });
    Ok(())
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, randomness: u8, difficulty: u8) -> Res<()> {
    state::stage(rf, work, outs)?;
    ui::stage(rf, work, outs, randomness, difficulty)?;
    hud::stage_blarc(rf, work, outs)?;
    gameover::stage(rf, outs, work)?;
    Ok(())
}
