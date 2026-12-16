use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_cosmetics::title_logo;
use ootrr_game::tex::astc::encode::{self, Shape};
use ootrr_game::tex::astc::recolor::Tables;
use ootrr_game::tex::image::Img;
use ootrr_game::tex::{bntx, swizzle};

use crate::error::{Error as E, Res};
use crate::flair::buil::{self, NullPaneSpec as Nps, PictureSpec as Pic, TextBoxSpec as Tbs, VisAnimSpec as Vas};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BLARC_PATH: &str = "UI/Layout2Archive/Common.Product.100.Nin_Ounce_NVN2.blarc.zs";
pub const BNTX_PATH: &str = "UI/Layout2Archive/Common.Product.100.Nin_Ounce_NVN2.bntx.zs";
pub const BUIL_NAME: &str = "PaItemBtn_00.buil";
pub const PLAYER_STATUS_BUIL: &str = "PlayerStatus_00.buil";
pub const MENU_OVERLAY_BUIL: &str = "MenuOverlay_00.buil";
pub const GAME_OVER_BUIL: &str = "GameOver_00.buil";
pub const STAFF_ROLL_END_BUIL: &str = "StaffRollEnd_00.buil";
pub const TEX_NAME: &str = "SelectItemBase_00";
pub const PAUSE_TEX_NAME: &str = "MenuHeader_00";

pub const NUM_PANE: (&str, u64) = ("T_Num_00", 0xc458783355f6daf2);
pub const TOTAL_PANE: (&str, u64) = ("T_Total_00", 0x65e5ab7ff2b66ba9);
pub const NAME_PANE: (&str, u64) = ("T_Name_00", 0x8832325e367d40f0);
pub const TIME_PANE: (&str, u64) = ("T_Time_00", 0x0022f8494175e976);
pub const ICON_PANE: (&str, u64) = ("P_Icon_01", 0x196ea1ef5d79f285);
pub const NUMBER_PANES: [(&str, u64); 3] = [NUM_PANE, TOTAL_PANE, NAME_PANE];
pub const HUD_GROUP_PANE: (&str, u64) = ("N_InOut_00", 0x9794f522c0e1971b);
pub const HUD_TOGGLE_ANIM: (&str, u64) = ("IsTitleMenu", 0x5beed1ac1a2d0c54);
pub const HUD_TOGGLE_TEMPLATE: &str = "IsSubItemVisible";
pub const HUD_SHOWN_FRAME: f32 = 1.0;
pub const HUD_HIDDEN_FRAME: f32 = 0.0;

const EXPECTED_BUIL_COPIES: usize = 4;
const SLOT_UV_U1: f32 = 2.0 / 3.0;

const BUIL_U32_EDITS: [(usize, u32, u32); 2] = [
    (0xf40, 5, 1),
    (0xf44, 6, 0),
];

#[derive(Clone, Copy)]
struct Nums<'a> {
    template: &'a str,
    parent: u32,
    ancestors: &'a [usize],
    wh: (f32, f32),
    font_size: (f32, f32),
    scale: Option<(f32, f32)>,
    pos: [(f32, f32); 3],
    panes: [(&'a str, u64); 3],
    time_pos: Option<(f32, f32)>,
    alpha: Option<u32>,
}

#[derive(Clone, Copy)]
struct Icon<'a> {
    template: &'a str,
    parent: u32,
    ancestors: &'a [usize],
}

const NUM_FONT: &str = "Number";
const NUM_TEXT: &str = "*";
const TIME_WH: (f32, f32) = (240.0, 64.0);
const TIME_FONT_SIZE: (f32, f32) = (52.0, 52.0);
const ICON_POS: (f32, f32) = (1830.0, 822.0);
const ICON_WH: (f32, f32) = (162.0, 323.0);
const ICON_UV_SCALE: (f32, f32) = (1.0 / 3.0, 1.0);
const ICON_UV_OFFSET: (f32, f32) = (2.0 / 3.0, 0.0);
const ICON_COLOR_MODE: u32 = 0x001c4bb1;

const PLAYER_STATUS_ALL: u32 = 2;
const PLAYER_STATUS_GROUP: Nps = Nps {
    template: "N_All_00",
    name: HUD_GROUP_PANE.0,
    hash: HUD_GROUP_PANE.1,
    parent: PLAYER_STATUS_ALL,
    ancestors: &[0, 2],
};

const PLAYER_STATUS_ICON: Icon = Icon { template: "P_SubItemBg_00", parent: 2, ancestors: &[0, 2] };

const PLAYER_STATUS_NUMS: Nums = Nums {
    template: "T_ShortCut_00",
    parent: 2,
    ancestors: &[0, 2],
    wh: (110.0, 64.0),
    font_size: (52.0, 52.0),
    scale: Some((1.0, 1.0)),
    pos: [(1862.0, 903.0), (1862.0, 823.0), (1862.0, 742.0)],
    panes: NUMBER_PANES,
    time_pos: None,
    alpha: None,
};

const MENU_OVERLAY_NUMS: Nums = Nums {
    template: "T_Slash_00",
    parent: 0,
    ancestors: &[0],
    wh: (96.0, 64.0),
    font_size: (56.0, 56.0),
    scale: None,
    pos: [(1400.0, 905.0), (1610.0, 905.0), (1820.0, 905.0)],
    panes: NUMBER_PANES,
    time_pos: Some((1112.0, 920.0)),
    alpha: None,
};

const GAME_OVER_ICON: Icon = Icon { template: "P_CaptureBG_00", parent: 9, ancestors: &[0, 9] };

const GAME_OVER_NUMS: Nums = Nums {
    template: "T_Text_00",
    parent: 9,
    ancestors: &[0, 9],
    wh: (110.0, 64.0),
    font_size: (52.0, 52.0),
    scale: Some((1.0, 1.0)),
    pos: [(1862.0, 905.0), (1862.0, 825.0), (1862.0, 744.0)],
    panes: NUMBER_PANES,
    time_pos: Some((1815.0, 668.0)),
    alpha: None,
};

const STAFF_ROLL_END_ICON: Icon = Icon { template: "P_Fade_00", parent: 1, ancestors: &[0, 1] };

const STAFF_ROLL_END_NUMS: Nums = Nums {
    template: "T_SubTitle_00",
    parent: 1,
    ancestors: &[0, 1],
    wh: (110.0, 64.0),
    font_size: (52.0, 52.0),
    scale: Some((1.0, 1.0)),
    pos: [(1862.0, 905.0), (1862.0, 825.0), (1862.0, 744.0)],
    panes: NUMBER_PANES,
    time_pos: Some((1815.0, 668.0)),
    alpha: None,
};

const COMP_GRAY: [u8; 4] = [2, 2, 2, 5];
const COMP_RGBA: [u8; 4] = [2, 3, 4, 5];
const BLACK_LIN: f32 = 0.0176;

const ICON_SRC: usize = 64;
const ICON_SIZE: usize = 36;
const PLAY_ROW_1_Y: usize = 62;
const PLAY_ROW_2_Y: usize = 126;
const PLAY_ROW_3_Y: usize = 190;
const BADGE_X: usize = 264;

const PAUSE_BOX_X: usize = 2108;
const PAUSE_BOX_Y: usize = 92;
const PAUSE_BOX_W: usize = 320;
const PAUSE_BOX_H: usize = 48;
const PAUSE_ICON_SIZE: usize = 40;
const PAUSE_ICON_X: [usize; 3] = [0, 140, 280];

fn virt_canvas_w(w: usize) -> usize {
    (w * 3).div_ceil(2)
}

const DICE_RGBA: &[u8] = include_bytes!("assets/dice.rgba");
const FLAME_RGBA: &[u8] = include_bytes!("assets/flame.rgba");
pub const SKULL_RGBA: &[u8] = include_bytes!("assets/skull.rgba");

fn read_u16(b: &[u8], off: usize) -> Res<u16> {
    let s: &[u8] = b.get(off..off + 2).ok_or(E::Format("flair hud: buffer too short for u16"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(b: &[u8], off: usize) -> Res<u32> {
    let s: &[u8] = b.get(off..off + 4).ok_or(E::Format("flair hud: buffer too short for u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(b: &[u8], off: usize) -> Res<u64> {
    let s: &[u8] = b.get(off..off + 8).ok_or(E::Format("flair hud: buffer too short for u64"))?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn patch_u32s(out: &mut [u8], edits: &[(usize, u32, u32)]) -> Res<()> {
    for &(off, expected, next) in edits {
        let got: u32 = read_u32(out, off)?;
        if got != expected {
            return Err(E::Msg(format!("flair hud: unexpected u32 at {off:#x}: {got:#x} (expected {expected:#x})")));
        }
        out[off..off + 4].copy_from_slice(&next.to_le_bytes());
    }
    Ok(())
}

pub fn patch_buil(raw: &[u8]) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    buil::set_picture_uv_u1(&mut out, "P_HUDBg_00", 1.0, SLOT_UV_U1)?;
    patch_u32s(&mut out, &BUIL_U32_EDITS)?;
    Ok(out)
}

fn add_numbers(raw: &[u8], n: &Nums) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    for ((name, hash), pos) in n.panes.iter().zip(n.pos) {
        let spec: Tbs = Tbs {
            template: n.template,
            name: *name,
            hash: *hash,
            parent: n.parent,
            ancestors: n.ancestors,
            pos,
            wh: n.wh,
            font: Some(NUM_FONT),
            font_size: Some(n.font_size),
            scale: n.scale,
            text: Some(NUM_TEXT),
            alpha: n.alpha,
        };
        out = buil::append_textbox(&out, &spec)?;
    }
    if let Some(pos) = n.time_pos {
        let spec: Tbs = Tbs {
            template: n.template,
            name: TIME_PANE.0,
            hash: TIME_PANE.1,
            parent: n.parent,
            ancestors: n.ancestors,
            pos,
            wh: TIME_WH,
            font: Some(NUM_FONT),
            font_size: Some(TIME_FONT_SIZE),
            scale: Some((1.0, 1.0)),
            text: Some(NUM_TEXT),
            alpha: n.alpha,
        };
        out = buil::append_textbox(&out, &spec)?;
    }
    Ok(out)
}

fn add_icon(raw: &[u8], i: &Icon) -> Res<Vec<u8>> {
    let spec: Pic = Pic {
        template: i.template,
        name: ICON_PANE.0,
        hash: ICON_PANE.1,
        parent: i.parent,
        ancestors: i.ancestors,
        pos: ICON_POS,
        wh: ICON_WH,
        tex: TEX_NAME,
        uv_scale: ICON_UV_SCALE,
        uv_offset: ICON_UV_OFFSET,
        color_mode: ICON_COLOR_MODE,
    };
    buil::append_picture(raw, &spec)
}

pub fn patch_player_status_buil(raw: &[u8]) -> Res<Vec<u8>> {
    let group: usize = buil::pane_names(raw)?.len();
    let grouped: Vec<u8> = buil::append_null_pane(raw, &PLAYER_STATUS_GROUP)?;
    let parent: u32 = u32::try_from(group).map_err(|_| E::Format("flair hud: group pane index overflow"))?;
    let ancestors: [usize; 3] = [0, PLAYER_STATUS_ALL as usize, group];
    let icon: Icon = Icon { parent, ancestors: &ancestors, ..PLAYER_STATUS_ICON };
    let nums: Nums = Nums { parent, ancestors: &ancestors, ..PLAYER_STATUS_NUMS };
    let with_icon: Vec<u8> = add_icon(&grouped, &icon)?;
    let with_nums: Vec<u8> = add_numbers(&with_icon, &nums)?;
    let anim: Vas = Vas { template: HUD_TOGGLE_TEMPLATE, name: HUD_TOGGLE_ANIM.0, hash: HUD_TOGGLE_ANIM.1, pane_idx: group };
    buil::append_visibility_anim(&with_nums, &anim)
}

pub fn patch_menu_overlay_buil(raw: &[u8]) -> Res<Vec<u8>> {
    add_numbers(raw, &MENU_OVERLAY_NUMS)
}

pub fn patch_game_over_buil(raw: &[u8]) -> Res<Vec<u8>> {
    let with_icon: Vec<u8> = add_icon(raw, &GAME_OVER_ICON)?;
    add_numbers(&with_icon, &GAME_OVER_NUMS)
}

pub fn patch_staff_roll_end_buil(raw: &[u8]) -> Res<Vec<u8>> {
    let with_icon: Vec<u8> = add_icon(raw, &STAFF_ROLL_END_ICON)?;
    add_numbers(&with_icon, &STAFF_ROLL_END_NUMS)
}

const PATCHED_BUILS: [&str; 5] = [BUIL_NAME, PLAYER_STATUS_BUIL, MENU_OVERLAY_BUIL, GAME_OVER_BUIL, STAFF_ROLL_END_BUIL];

pub fn patch_blarc(raw: &[u8]) -> Res<Vec<u8>> {
    if raw.get(6..8) != Some([0xff, 0xfe].as_slice()) {
        return Err(E::Format("flair hud: Common.blarc is not little-endian SARC"));
    }
    let key: u32 = buil::sarc_hash_key(raw)?;
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut counts: [usize; 5] = [0; 5];
    for e in es.iter_mut() {
        let (slot, updated): (usize, Vec<u8>) = match e.name.as_str() {
            BUIL_NAME => (0, patch_buil(&e.data)?),
            PLAYER_STATUS_BUIL => (1, patch_player_status_buil(&e.data)?),
            MENU_OVERLAY_BUIL => (2, patch_menu_overlay_buil(&e.data)?),
            GAME_OVER_BUIL => (3, patch_game_over_buil(&e.data)?),
            STAFF_ROLL_END_BUIL => (4, patch_staff_roll_end_buil(&e.data)?),
            _ => continue,
        };
        e.data = updated;
        counts[slot] += 1;
    }
    for (name, count) in PATCHED_BUILS.into_iter().zip(counts) {
        if count != EXPECTED_BUIL_COPIES {
            return Err(E::Msg(format!("flair hud: expected {EXPECTED_BUIL_COPIES} copies of {name}, found {count}")));
        }
    }
    buil::write_sarc_aligned(&es, key, 16, 16)
}

pub fn stage_blarc(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>) -> Res<()> {
    crate::flair::edit_zs(rf, work, outs, BLARC_PATH, patch_blarc)
}

fn blend_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa: u32 = src[3] as u32;
    if sa == 0 {
        return dst;
    }
    if sa == 255 || dst[3] == 0 {
        return src;
    }
    let da: u32 = dst[3] as u32;
    let inv: u32 = 255 - sa;
    let oa: u32 = sa + (da * inv + 127) / 255;
    if oa == 0 {
        return [0, 0, 0, 0];
    }
    let mut out: [u8; 4] = [0, 0, 0, oa.min(255) as u8];
    for c in 0..3 {
        let num: u32 = src[c] as u32 * sa * 255 + dst[c] as u32 * da * inv;
        out[c] = ((num + oa * 127) / (oa * 255)).min(255) as u8;
    }
    out
}

fn resample_horiz(src: &Img, dst: &mut Img, dst_x0: usize, dst_w: usize) {
    let scale: f32 = src.w as f32 / dst_w as f32;
    for y in 0..dst.h.min(src.h) {
        for dx in 0..dst_w {
            let x0: f32 = dx as f32 * scale;
            let x1: f32 = (dx + 1) as f32 * scale;
            let s0: usize = x0.floor() as usize;
            let s1: usize = (x1.ceil() as usize).min(src.w);
            let mut r: f32 = 0.0;
            let mut g: f32 = 0.0;
            let mut b: f32 = 0.0;
            let mut a: f32 = 0.0;
            let mut wsum: f32 = 0.0;
            for sx in s0..s1 {
                let lo: f32 = x0.max(sx as f32);
                let hi: f32 = x1.min((sx + 1) as f32);
                let w: f32 = (hi - lo).max(0.0);
                if w == 0.0 {
                    continue;
                }
                let p: [u8; 4] = src.at(sx, y);
                let pa: f32 = p[3] as f32 / 255.0;
                r += p[0] as f32 * pa * w;
                g += p[1] as f32 * pa * w;
                b += p[2] as f32 * pa * w;
                a += pa * w;
                wsum += w;
            }
            if wsum <= 0.0 || a <= 0.0001 {
                dst.put(dst_x0 + dx, y, [0, 0, 0, 0]);
            } else {
                let oa: u8 = ((a / wsum) * 255.0).round().clamp(0.0, 255.0) as u8;
                let or: u8 = (r / a).round().clamp(0.0, 255.0) as u8;
                let og: u8 = (g / a).round().clamp(0.0, 255.0) as u8;
                let ob: u8 = (b / a).round().clamp(0.0, 255.0) as u8;
                dst.put(dst_x0 + dx, y, [or, og, ob, oa]);
            }
        }
    }
}

fn blit_rgba(dst: &mut Img, rgba: &[u8], src_w: usize, src_h: usize, x0: usize, y0: usize, dst_w: usize, dst_h: usize) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let scale_x: f32 = src_w as f32 / dst_w as f32;
    let scale_y: f32 = src_h as f32 / dst_h as f32;
    for dy in 0..dst_h {
        if y0 + dy >= dst.h {
            continue;
        }
        let sy0: f32 = dy as f32 * scale_y;
        let sy1: f32 = (dy + 1) as f32 * scale_y;
        let iy0: usize = sy0.floor() as usize;
        let iy1: usize = (sy1.ceil() as usize).min(src_h);
        for dx in 0..dst_w {
            if x0 + dx >= dst.w {
                continue;
            }
            let sx0: f32 = dx as f32 * scale_x;
            let sx1: f32 = (dx + 1) as f32 * scale_x;
            let ix0: usize = sx0.floor() as usize;
            let ix1: usize = (sx1.ceil() as usize).min(src_w);
            let mut r: f32 = 0.0;
            let mut g: f32 = 0.0;
            let mut b: f32 = 0.0;
            let mut a: f32 = 0.0;
            let mut wsum: f32 = 0.0;
            for sy in iy0..iy1 {
                let wy: f32 = (sy1.min((sy + 1) as f32) - sy0.max(sy as f32)).max(0.0);
                for sx in ix0..ix1 {
                    let wx: f32 = (sx1.min((sx + 1) as f32) - sx0.max(sx as f32)).max(0.0);
                    let w: f32 = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    let idx: usize = (sy * src_w + sx) * 4;
                    let pa: f32 = rgba[idx + 3] as f32 / 255.0;
                    r += rgba[idx] as f32 * pa * w;
                    g += rgba[idx + 1] as f32 * pa * w;
                    b += rgba[idx + 2] as f32 * pa * w;
                    a += pa * w;
                    wsum += w;
                }
            }
            if wsum > 0.0 && a > 0.001 {
                let px: [u8; 4] = [
                    (r / a).round().clamp(0.0, 255.0) as u8,
                    (g / a).round().clamp(0.0, 255.0) as u8,
                    (b / a).round().clamp(0.0, 255.0) as u8,
                    ((a / wsum) * 255.0).round().clamp(0.0, 255.0) as u8,
                ];
                let cur: [u8; 4] = dst.at(x0 + dx, y0 + dy);
                dst.put(x0 + dx, y0 + dy, blend_over(cur, px));
            }
        }
    }
}

fn srgb_to_lin(v: u8) -> f32 {
    let s: f32 = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn lin_to_srgb(l: f32) -> u8 {
    let c: f32 = l.clamp(0.0, 1.0);
    let s: f32 = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn bake_slot_tint(src: &Img) -> Img {
    let mut out: Img = Img::new(src.w, src.h);
    for y in 0..src.h {
        for x in 0..src.w {
            let p: [u8; 4] = src.at(x, y);
            if p[3] == 0 {
                continue;
            }
            let t: f32 = srgb_to_lin(p[0]);
            let v: u8 = lin_to_srgb(BLACK_LIN * (1.0 - t));
            out.put(x, y, [v, v, v, p[3]]);
        }
    }
    out
}

fn draw_icon(dst: &mut Img, icon: &[u8], x0: usize, cy: usize, size: usize) {
    blit_rgba(dst, icon, ICON_SRC, ICON_SRC, x0, cy.saturating_sub(size / 2), size, size);
}

pub fn compose_pause_badge() -> Img {
    let mut box_img: Img = Img::new(PAUSE_BOX_W, PAUSE_BOX_H);
    let mid_y: usize = PAUSE_BOX_H / 2;
    for (icon, x) in [DICE_RGBA, FLAME_RGBA, SKULL_RGBA].into_iter().zip(PAUSE_ICON_X) {
        draw_icon(&mut box_img, icon, x, mid_y, PAUSE_ICON_SIZE);
    }
    box_img
}

pub fn compose_virtual(vanilla: &Img) -> Img {
    let virt_w: usize = virt_canvas_w(vanilla.w);
    let tinted: Img = bake_slot_tint(vanilla);
    let mut virt: Img = Img::new(virt_w, vanilla.h);
    for y in 0..vanilla.h {
        for x in 0..vanilla.w {
            virt.put(x, y, tinted.at(x, y));
        }
    }
    let bx: usize = BADGE_X.min(virt_w.saturating_sub(1));
    for (icon, cy) in [(DICE_RGBA, PLAY_ROW_1_Y), (FLAME_RGBA, PLAY_ROW_2_Y), (SKULL_RGBA, PLAY_ROW_3_Y)] {
        draw_icon(&mut virt, icon, bx, cy, ICON_SIZE);
    }
    virt
}

pub fn compose_canvas(vanilla: &Img) -> Img {
    let virt: Img = compose_virtual(vanilla);
    let mut out: Img = Img::new(vanilla.w, vanilla.h);
    resample_horiz(&virt, &mut out, 0, vanilla.w);
    out
}

fn find_brti_off(raw: &[u8], name: &str) -> Res<usize> {
    if raw.len() < 0x40 || &raw[..4] != b"BNTX" {
        return Err(E::Format("flair hud: bad BNTX header"));
    }
    let n: usize = read_u32(raw, 0x24)? as usize;
    let arr: usize = usize::try_from(read_u64(raw, 0x28)?).map_err(|_| E::Format("flair hud: BNTX array pointer overflow"))?;
    for i in 0..n {
        let o: usize = usize::try_from(read_u64(raw, arr + i * 8)?).map_err(|_| E::Format("flair hud: BRTI pointer overflow"))?;
        let np: usize = usize::try_from(read_u64(raw, o + 0x60)?).map_err(|_| E::Format("flair hud: BRTI name pointer overflow"))?;
        let nlen: usize = read_u16(raw, np)? as usize;
        let nb: &[u8] = raw.get(np + 2..np + 2 + nlen).ok_or(E::Format("flair hud: BRTI name out of bounds"))?;
        if nb == name.as_bytes() {
            return Ok(o);
        }
    }
    Err(E::Msg(format!("flair hud: {name} BRTI missing from Common.bntx")))
}

fn encode_block(img: &Img, bx: usize, by: usize, srgb: bool, shape: &Shape, tb: &Tables) -> [u8; 16] {
    let mut want: [[u8; 4]; 16] = [[0; 4]; 16];
    let mut all_clear: bool = true;
    for dy in 0..4 {
        let y: usize = (by * 4 + dy).min(img.h - 1);
        for dx in 0..4 {
            let x: usize = (bx * 4 + dx).min(img.w - 1);
            let p: [u8; 4] = img.at(x, y);
            if p[3] != 0 {
                all_clear = false;
            }
            want[dy * 4 + dx] = p;
        }
    }
    if all_clear {
        return encode::solid([0, 0, 0, 0]);
    }
    let first: [u8; 4] = want[0];
    if want.iter().all(|p| *p == first) {
        return encode::solid(first);
    }
    let seed: [u8; 16] = encode::solid(first);
    encode::encode(&want, &seed, &seed, srgb, shape, tb)
}

pub fn patch_bntx_raw(raw: &mut [u8]) -> Res<()> {
    let ts: Vec<bntx::Tex> = bntx::parse(raw)?;
    let tex: bntx::Tex = bntx::find(&ts, TEX_NAME).ok_or(E::Format("flair hud: SelectItemBase_00 missing from Common.bntx"))?.clone();
    let pause_tex: bntx::Tex = bntx::find(&ts, PAUSE_TEX_NAME).ok_or(E::Format("flair hud: MenuHeader_00 missing from Common.bntx"))?.clone();
    for (t, msg) in [
        (&tex, "flair hud: SelectItemBase_00 is not ASTC 4x4"),
        (&pause_tex, "flair hud: MenuHeader_00 is not ASTC 4x4"),
    ] {
        if t.fmt != bntx::ASTC_4X4_UNORM && t.fmt != bntx::ASTC_4X4_SRGB {
            return Err(E::Format(msg));
        }
    }
    if PAUSE_BOX_X + PAUSE_BOX_W > pause_tex.w || PAUSE_BOX_Y + PAUSE_BOX_H > pause_tex.h {
        return Err(E::Format("flair hud: MenuHeader_00 too small for pause badge"));
    }
    let brti: usize = find_brti_off(raw, TEX_NAME)?;
    let comp_slice: &[u8] = raw.get(brti + 0x58..brti + 0x5c).ok_or(E::Format("flair hud: BRTI comp out of bounds"))?;
    if comp_slice != COMP_GRAY && comp_slice != COMP_RGBA {
        return Err(E::Format("flair hud: unexpected SelectItemBase_00 channel swizzle"));
    }

    let (img, _): (Img, usize) = bntx::decode(raw, &tex)?;
    let canvas: Img = compose_canvas(&img);
    let wb: usize = tex.w.div_ceil(4);
    let hb: usize = tex.h.div_ceil(4);
    let srgb: bool = tex.fmt == bntx::ASTC_4X4_SRGB;
    let shape: Shape = Shape::new(4, 4);
    let tb: Tables = Tables::new();

    for by in 0..hb {
        for bx in 0..wb {
            let blk: [u8; 16] = encode_block(&canvas, bx, by, srgb, &shape, &tb);
            let addr: usize = tex.off + swizzle::addr(bx, by, wb, tex.gobs);
            raw.get_mut(addr..addr + 16).ok_or(E::Format("flair hud: ASTC write out of bounds"))?.copy_from_slice(&blk);
        }
    }
    raw[brti + 0x58..brti + 0x5c].copy_from_slice(&COMP_RGBA);

    let (pause_bg, _): (Img, usize) = bntx::decode(raw, &pause_tex)?;
    let pause_fg: Img = compose_pause_badge();
    let mut pause_img: Img = Img::new(PAUSE_BOX_W, PAUSE_BOX_H);
    for dy in 0..PAUSE_BOX_H {
        for dx in 0..PAUSE_BOX_W {
            let bg: [u8; 4] = pause_bg.at(PAUSE_BOX_X + dx, PAUSE_BOX_Y + dy);
            pause_img.put(dx, dy, blend_over(bg, pause_fg.at(dx, dy)));
        }
    }
    let p_wb: usize = pause_tex.w.div_ceil(4);
    let p_srgb: bool = pause_tex.fmt == bntx::ASTC_4X4_SRGB;
    let bx0: usize = PAUSE_BOX_X / 4;
    let by0: usize = PAUSE_BOX_Y / 4;
    let bw: usize = PAUSE_BOX_W / 4;
    let bh: usize = PAUSE_BOX_H / 4;
    for lby in 0..bh {
        for lbx in 0..bw {
            let blk: [u8; 16] = encode_block(&pause_img, lbx, lby, p_srgb, &shape, &tb);
            let addr: usize = pause_tex.off + swizzle::addr(bx0 + lbx, by0 + lby, p_wb, pause_tex.gobs);
            raw.get_mut(addr..addr + 16).ok_or(E::Format("flair hud: ASTC write out of bounds"))?.copy_from_slice(&blk);
        }
    }
    Ok(())
}

pub fn apply_bntx(mod_root: &P, romfs: &P) -> Res<()> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let out_path: PB = mod_root.join("romfs").join(BNTX_PATH);
    let src_z: Vec<u8> = if out_path.is_file() { fs::read(&out_path)? } else { rf.read(BNTX_PATH)? };
    let mut raw: Vec<u8> = rf.zs.decompress(&src_z)?;
    patch_bntx_raw(&mut raw)?;
    let z: Vec<u8> = match title_logo::splice(&src_z, &raw)? {
        Some(z) => z,
        None => title_logo::compress(&raw)?,
    };
    if let Some(par) = out_path.parent() {
        fs::create_dir_all(par)?;
    }
    fs::write(out_path, z)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flair::buil::{PictureView, TextBoxView};
    use std::time::Instant;

    const END_TEX_NAME: &str = "StaffRollEndFade_00";
    const BC4_UNORM: u32 = 0x1d01;

    fn slot_tex_w(w: usize) -> usize {
        (w * 2 + 1) / 3
    }

    fn count_alpha_rect(im: &Img, x0: usize, x1: usize, y0: usize, y1: usize) -> usize {
        let mut n: usize = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                if im.at(x, y)[3] > 32 {
                    n += 1;
                }
            }
        }
        n
    }

    fn romfs_path() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(p)
    }

    fn virt_of(px: (usize, usize)) -> (f32, f32) {
        (px.0 as f32 * 1.5 - 1920.0, 1080.0 - px.1 as f32 * 1.5)
    }

    #[test]
    fn real_romfs_pause_icons_and_numbers_sit_inside_the_header_bar() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(BNTX_PATH).unwrap();
        let ts: Vec<bntx::Tex> = bntx::parse(&raw).unwrap();
        let t: &bntx::Tex = bntx::find(&ts, PAUSE_TEX_NAME).unwrap();
        assert_eq!((t.w, t.h), (2560, 439));
        assert!(PAUSE_BOX_X + PAUSE_BOX_W <= t.w && PAUSE_BOX_Y + PAUSE_BOX_H <= t.h);
        assert_eq!(PAUSE_BOX_X % 4 + PAUSE_BOX_Y % 4 + PAUSE_BOX_W % 4 + PAUSE_BOX_H % 4, 0);

        let n: &Nums = &MENU_OVERLAY_NUMS;
        let icon_cy: usize = PAUSE_BOX_Y + PAUSE_BOX_H / 2;
        for (x, pos) in PAUSE_ICON_X.into_iter().zip(n.pos) {
            let (icon_cx, icon_cy_v): (f32, f32) = virt_of((PAUSE_BOX_X + x + PAUSE_ICON_SIZE / 2, icon_cy));
            assert!((icon_cy_v - pos.1).abs() <= 2.0, "icon and number rows differ");
            let icon_right: f32 = icon_cx + PAUSE_ICON_SIZE as f32 * 0.75;
            assert!(icon_right <= pos.0 - n.wh.0 / 2.0, "number at {pos:?} covers its icon");
            assert!(pos.0 + n.wh.0 / 2.0 <= 1920.0, "number at {pos:?} leaves the screen");
        }
        let time: (f32, f32) = n.time_pos.unwrap();
        let row_left: f32 = virt_of((PAUSE_BOX_X, 0)).0;
        assert!(time.0 + TIME_WH.0 / 2.0 <= row_left, "playtime overlaps the icon row");
        assert!(time.0 - TIME_WH.0 / 2.0 >= -1920.0, "playtime leaves the screen");
    }

    #[test]
    fn icons_and_canvas_layout_keep_transparent_backdrop_and_draw_only_icons() {
        assert_eq!(DICE_RGBA.len(), ICON_SRC * ICON_SRC * 4);
        assert_eq!(FLAME_RGBA.len(), ICON_SRC * ICON_SRC * 4);
        assert_eq!(SKULL_RGBA.len(), ICON_SRC * ICON_SRC * 4);

        let blank: Img = Img::new(253, 253);
        let slot_w: usize = slot_tex_w(blank.w);
        let canvas: Img = compose_canvas(&blank);
        let virt: Img = compose_virtual(&blank);
        assert_eq!(virt.w, virt_canvas_w(blank.w));

        assert_eq!(canvas.at(slot_w + 2, 10), [0, 0, 0, 0]);
        assert_eq!(canvas.at(slot_w + 2, 240), [0, 0, 0, 0]);

        let mut min_x: usize = usize::MAX;
        let mut max_x: usize = 0;
        for y in 0..virt.h {
            for x in 0..virt.w {
                if virt.at(x, y)[3] > 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(min_x >= BADGE_X && max_x < BADGE_X + ICON_SIZE, "play icons drawn outside their column: {min_x}..{max_x}");

        for cy in [PLAY_ROW_1_Y, PLAY_ROW_2_Y, PLAY_ROW_3_Y] {
            let y0: usize = cy - ICON_SIZE / 2;
            assert!(count_alpha_rect(&virt, BADGE_X, BADGE_X + ICON_SIZE, y0, y0 + ICON_SIZE) > 100, "row {cy}");
        }
        assert_eq!(count_alpha_rect(&canvas, 0, slot_w, 0, canvas.h), 0);
        let bx0: usize = slot_w;
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 44, 80) > 100);
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 108, 144) > 100);
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 172, 208) > 100);

        let pb: Img = compose_pause_badge();
        assert_eq!((pb.w, pb.h), (PAUSE_BOX_W, PAUSE_BOX_H));
        let y0: usize = PAUSE_BOX_H / 2 - PAUSE_ICON_SIZE / 2;
        for x in PAUSE_ICON_X {
            assert!(count_alpha_rect(&pb, x, x + PAUSE_ICON_SIZE, y0, y0 + PAUSE_ICON_SIZE) > 100, "pause icon at {x}");
        }
        for w in PAUSE_ICON_X.windows(2) {
            assert_eq!(count_alpha_rect(&pb, w[0] + PAUSE_ICON_SIZE + 1, w[1], 0, PAUSE_BOX_H), 0);
        }
        let last: usize = PAUSE_ICON_X[2] + PAUSE_ICON_SIZE + 1;
        assert_eq!(count_alpha_rect(&pb, last, PAUSE_BOX_W, 0, PAUSE_BOX_H), 0);
        assert_eq!(count_alpha_rect(&pb, 0, PAUSE_BOX_W, 0, y0), 0);
        assert_eq!(count_alpha_rect(&pb, 0, PAUSE_BOX_W, y0 + PAUSE_ICON_SIZE + 1, PAUSE_BOX_H), 0);
    }

    fn copies<'a>(es: &'a [Entry], name: &str) -> Vec<&'a [u8]> {
        es.iter().filter(|e| e.name == name).map(|e| e.data.as_slice()).collect()
    }

    fn check_numbers(before: &[u8], after: &[u8], n: &Nums, keep: &[&str]) {
        buil::verify_buil(after).unwrap();
        let old_names: Vec<String> = buil::pane_names(before).unwrap();
        let new_names: Vec<String> = buil::pane_names(after).unwrap();
        assert_eq!(&new_names[..old_names.len()], old_names.as_slice());
        for k in keep {
            assert_eq!(buil::textbox_view(after, k).unwrap(), buil::textbox_view(before, k).unwrap(), "{k}");
        }
        assert_eq!(buil::textbox_view(after, n.template).unwrap(), buil::textbox_view(before, n.template).unwrap());
        for ((name, _), pos) in n.panes.iter().zip(n.pos) {
            let tv: TextBoxView = buil::textbox_view(after, name).unwrap();
            assert_eq!(tv.pane.pos, pos, "{name}");
            assert_eq!(tv.pane.wh, n.wh, "{name}");
            assert_eq!(tv.pane.parent, n.parent, "{name}");
            assert_eq!(tv.font, NUM_FONT, "{name}");
            assert_eq!(tv.text, NUM_TEXT, "{name}");
            assert_eq!(tv.font_size, n.font_size, "{name}");
            if let Some(s) = n.scale {
                assert_eq!(tv.pane.scale, s, "{name}");
            }
        }
        if let Some(pos) = n.time_pos {
            let tv: TextBoxView = buil::textbox_view(after, TIME_PANE.0).unwrap();
            assert_eq!(tv.pane.pos, pos, "{}", TIME_PANE.0);
            assert_eq!(tv.pane.wh, TIME_WH, "{}", TIME_PANE.0);
            assert_eq!(tv.pane.parent, n.parent, "{}", TIME_PANE.0);
            assert_eq!(tv.font, NUM_FONT, "{}", TIME_PANE.0);
            assert_eq!(tv.text, NUM_TEXT, "{}", TIME_PANE.0);
            assert_eq!(tv.font_size, TIME_FONT_SIZE, "{}", TIME_PANE.0);
        }
    }

    fn check_icon(before: &[u8], after: &[u8], i: &Icon) {
        let tpl: PictureView = buil::picture_view(before, i.template).unwrap();
        assert_eq!(buil::picture_view(after, i.template).unwrap(), tpl);
        let pv: PictureView = buil::picture_view(after, ICON_PANE.0).unwrap();
        assert_eq!(pv.tex, TEX_NAME);
        assert_eq!(pv.pane.pos, ICON_POS);
        assert_eq!(pv.pane.wh, ICON_WH);
        assert_eq!(pv.pane.parent, i.parent);
        assert!((pv.uv_scale.0 - ICON_UV_SCALE.0).abs() < 1e-6);
        assert_eq!(pv.uv_scale.1, ICON_UV_SCALE.1);
        assert_eq!(pv.uv_offset, ICON_UV_OFFSET);
        assert_eq!(pv.color_mode, ICON_COLOR_MODE);
        assert_ne!(pv.uv_table, [0u8; 16]);
    }

    #[test]
    fn real_romfs_blarc_appends_number_panes_and_keeps_vanilla_panes() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();

        let blarc_raw: Vec<u8> = rf.read_zs(BLARC_PATH).unwrap();
        let blarc_out: Vec<u8> = patch_blarc(&blarc_raw).unwrap();
        assert_eq!(buil::sarc_hash_key(&blarc_out).unwrap(), buil::sarc_hash_key(&blarc_raw).unwrap());
        let before: Vec<Entry> = sarc::parse(&blarc_raw).unwrap();
        let after: Vec<Entry> = sarc::parse(&blarc_out).unwrap();
        assert_eq!(before.len(), after.len());
        for (b, a) in before.iter().zip(&after) {
            assert_eq!(b.name, a.name);
            if !PATCHED_BUILS.contains(&b.name.as_str()) {
                assert!(b.data == a.data, "{} changed", b.name);
            }
        }
        for name in PATCHED_BUILS {
            assert_eq!(copies(&after, name).len(), EXPECTED_BUIL_COPIES, "{name}");
        }

        for (b, a) in copies(&before, BUIL_NAME).into_iter().zip(copies(&after, BUIL_NAME)) {
            assert_eq!(a.len(), b.len());
            for (off, _, next) in BUIL_U32_EDITS {
                assert_eq!(read_u32(a, off).unwrap(), next);
            }
            assert!(patch_buil(a).is_err());
        }
        for (b, a) in copies(&before, PLAYER_STATUS_BUIL).into_iter().zip(copies(&after, PLAYER_STATUS_BUIL)) {
            let group: usize = buil::pane_names(b).unwrap().len();
            let gv: buil::PaneView = buil::pane_view(a, HUD_GROUP_PANE.0).unwrap();
            assert_eq!((gv.idx, gv.parent, gv.pos, gv.scale), (group, PLAYER_STATUS_ALL, (0.0, 0.0), (1.0, 1.0)));
            assert_eq!(gv.end as usize, group + 1 + 1 + NUMBER_PANES.len());
            let ancestors: [usize; 3] = [0, 2, group];
            let parent: u32 = group as u32;
            check_numbers(b, a, &Nums { parent, ancestors: &ancestors, ..PLAYER_STATUS_NUMS }, &[]);
            check_icon(b, a, &Icon { parent, ancestors: &ancestors, ..PLAYER_STATUS_ICON });
            assert_eq!(buil::anim_names(a).unwrap().last().map(String::as_str), Some(HUD_TOGGLE_ANIM.0));
            assert_eq!(buil::anim_targets(a, HUD_TOGGLE_ANIM.0).unwrap(), vec![buil::pane_anim_target(group, buil::VIS_TARGET).unwrap().to_vec()]);
            let keys: Vec<(f32, f32)> = buil::visibility_keys(a, HUD_TOGGLE_ANIM.0).unwrap();
            assert_eq!(keys.first(), Some(&(HUD_HIDDEN_FRAME, 0.0)));
            assert_eq!(keys.last(), Some(&(HUD_SHOWN_FRAME, 1.0)));
            for name in buil::anim_names(b).unwrap() {
                assert_eq!(buil::anim_targets(a, &name).unwrap(), buil::anim_targets(b, &name).unwrap(), "{name}");
            }
            assert!(patch_player_status_buil(a).is_err());
        }
        for (b, a) in copies(&before, MENU_OVERLAY_BUIL).into_iter().zip(copies(&after, MENU_OVERLAY_BUIL)) {
            check_numbers(b, a, &MENU_OVERLAY_NUMS, &["T_BtnR_00"]);
            assert!(patch_menu_overlay_buil(a).is_err());
        }
        for (b, a) in copies(&before, GAME_OVER_BUIL).into_iter().zip(copies(&after, GAME_OVER_BUIL)) {
            check_numbers(b, a, &GAME_OVER_NUMS, &[]);
            check_icon(b, a, &GAME_OVER_ICON);
            assert!(patch_game_over_buil(a).is_err());
        }
        for (b, a) in copies(&before, STAFF_ROLL_END_BUIL).into_iter().zip(copies(&after, STAFF_ROLL_END_BUIL)) {
            check_numbers(b, a, &STAFF_ROLL_END_NUMS, &[]);
            check_icon(b, a, &STAFF_ROLL_END_ICON);
            assert!(patch_staff_roll_end_buil(a).is_err());
        }
        assert!(patch_blarc(&blarc_out).is_err());

        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert!(rst.get(BLARC_PATH).is_some(), "Common.blarc has no ResourceSizeTable entry");
    }

    #[test]
    fn real_romfs_bntx_astc_round_trip_draws_icons_and_leaves_end_fade_vanilla() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let vanilla: Vec<u8> = rf.read_zs(BNTX_PATH).unwrap();
        let mut patched: Vec<u8> = vanilla.clone();
        let t0: Instant = Instant::now();
        patch_bntx_raw(&mut patched).unwrap();
        eprintln!("ASTC 4x4 encode of the 2 flair HUD textures took {} ms", t0.elapsed().as_millis());
        assert_ne!(patched, vanilla);

        let ts: Vec<bntx::Tex> = bntx::parse(&patched).unwrap();
        let vts: Vec<bntx::Tex> = bntx::parse(&vanilla).unwrap();
        let end_v: &bntx::Tex = bntx::find(&vts, END_TEX_NAME).unwrap();
        let end_p: &bntx::Tex = bntx::find(&ts, END_TEX_NAME).unwrap();
        assert_eq!(end_p.fmt, BC4_UNORM);
        assert_eq!((end_p.w, end_p.h, end_p.comp), (end_v.w, end_v.h, end_v.comp));

        let tex: &bntx::Tex = bntx::find(&ts, TEX_NAME).unwrap();
        assert_eq!(tex.comp, COMP_RGBA);
        let slot_w: usize = slot_tex_w(tex.w);
        let (dec, failed): (Img, usize) = bntx::decode(&patched, tex).unwrap();
        assert_eq!(failed, 0);
        assert_eq!(dec.at(slot_w + 4, 8), [0, 0, 0, 0]);
        assert_eq!(dec.at(slot_w + 4, tex.h - 8), [0, 0, 0, 0]);
        let badge_tex_x: usize = (BADGE_X * 2) / 3;
        let mut slot_max_rgb: u8 = 0;
        for y in 0..tex.h {
            for x in 0..badge_tex_x {
                let px: [u8; 4] = dec.at(x, y);
                if px[3] > 32 {
                    slot_max_rgb = slot_max_rgb.max(px[0]).max(px[1]).max(px[2]);
                }
            }
        }
        assert!(slot_max_rgb <= 45);
        for (y0, y1) in [(44, 80), (108, 144), (172, 208)] {
            assert!(count_alpha_rect(&dec, badge_tex_x, tex.w, y0, y1) > 100, "rows {y0}..{y1}");
        }

        let pause_tex: &bntx::Tex = bntx::find(&ts, PAUSE_TEX_NAME).unwrap();
        let (pdec, pfail): (Img, usize) = bntx::decode(&patched, pause_tex).unwrap();
        assert_eq!(pfail, 0);
        for x in PAUSE_ICON_X {
            let gx: usize = PAUSE_BOX_X + x;
            assert!(count_alpha_rect(&pdec, gx, gx + PAUSE_ICON_SIZE, PAUSE_BOX_Y, PAUSE_BOX_Y + PAUSE_BOX_H) > 100, "pause icon at {x}");
        }
    }

    #[test]
    fn apply_bntx_layers_over_hud_icon_and_preserves_existing_out_path() {
        let Some(p) = romfs_path() else { return };
        let root: PB = std::env::temp_dir().join(format!("ootrr_flair_hud_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let hud_dir: PB = root.join("a").join("hud");
        let icon_dir: PB = root.join("b").join("icon_then_hud");
        fs::create_dir_all(&hud_dir).unwrap();
        fs::create_dir_all(&icon_dir).unwrap();

        apply_bntx(&hud_dir, &p).unwrap();
        let hud_out: PB = hud_dir.join("romfs").join(BNTX_PATH);
        assert!(hud_out.is_file());

        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let badge_tex_x: usize = (BADGE_X * 2) / 3;
        let hud_raw: Vec<u8> = rf.zs.decompress(&fs::read(&hud_out).unwrap()).unwrap();
        let ts: Vec<bntx::Tex> = bntx::parse(&hud_raw).unwrap();
        let tex: &bntx::Tex = bntx::find(&ts, TEX_NAME).unwrap();
        let (dec, failed): (Img, usize) = bntx::decode(&hud_raw, tex).unwrap();
        assert_eq!(failed, 0);
        assert!(count_alpha_rect(&dec, badge_tex_x, tex.w, 108, 144) > 100);

        let icon_notes: Vec<String> = crate::hud_icon::apply(&icon_dir, &p).unwrap();
        assert!(!icon_notes.is_empty());
        apply_bntx(&icon_dir, &p).unwrap();
        let icon_out: PB = icon_dir.join("romfs").join(BNTX_PATH);
        assert!(icon_out.is_file());
        let icon_raw: Vec<u8> = rf.zs.decompress(&fs::read(&icon_out).unwrap()).unwrap();
        assert!(crate::hud_icon::drawn(&icon_raw));
        let ts2: Vec<bntx::Tex> = bntx::parse(&icon_raw).unwrap();
        let tex2: &bntx::Tex = bntx::find(&ts2, TEX_NAME).unwrap();
        let (dec2, failed2): (Img, usize) = bntx::decode(&icon_raw, tex2).unwrap();
        assert_eq!(failed2, 0);
        assert!(count_alpha_rect(&dec2, badge_tex_x, tex2.w, 108, 144) > 100);

        let _ = fs::remove_dir_all(&root);
    }

    fn zero_rgba(_bx: usize, _by: usize) -> [u8; 4] {
        [0, 0, 0, 0]
    }

    #[test]
    fn patch_bntx_raw_rejects_non_astc_formats_and_out_of_bounds_writes() {
        let bad_hud: Vec<u8> = bntx::fixture::build(&[
            bntx::fixture::Fake { name: TEX_NAME, fmt: 0x1d01, w: 8, h: 8, layout: 0, comp: COMP_RGBA, rgba: zero_rgba },
            bntx::fixture::Fake {
                name: PAUSE_TEX_NAME,
                fmt: bntx::ASTC_4X4_SRGB,
                w: PAUSE_BOX_X + PAUSE_BOX_W,
                h: PAUSE_BOX_Y + PAUSE_BOX_H,
                layout: 0,
                comp: COMP_RGBA,
                rgba: zero_rgba,
            },
        ]);
        let mut raw_hud: Vec<u8> = bad_hud.clone();
        let err_hud: E = patch_bntx_raw(&mut raw_hud).unwrap_err();
        assert!(matches!(err_hud, E::Format(_)), "got {err_hud}");
        assert_eq!(raw_hud, bad_hud);

        let bad_pause: Vec<u8> = bntx::fixture::build(&[
            bntx::fixture::Fake { name: TEX_NAME, fmt: bntx::ASTC_4X4_UNORM, w: 8, h: 8, layout: 0, comp: COMP_GRAY, rgba: zero_rgba },
            bntx::fixture::Fake {
                name: PAUSE_TEX_NAME,
                fmt: 0x1d01,
                w: PAUSE_BOX_X + PAUSE_BOX_W,
                h: PAUSE_BOX_Y + PAUSE_BOX_H,
                layout: 0,
                comp: COMP_RGBA,
                rgba: zero_rgba,
            },
        ]);
        let mut raw_pause: Vec<u8> = bad_pause.clone();
        let err_pause: E = patch_bntx_raw(&mut raw_pause).unwrap_err();
        assert!(matches!(err_pause, E::Format(_)), "got {err_pause}");
        assert_eq!(raw_pause, bad_pause);

        let small_pause: Vec<u8> = bntx::fixture::build(&[
            bntx::fixture::Fake { name: TEX_NAME, fmt: bntx::ASTC_4X4_SRGB, w: 8, h: 8, layout: 0, comp: COMP_RGBA, rgba: zero_rgba },
            bntx::fixture::Fake { name: PAUSE_TEX_NAME, fmt: bntx::ASTC_4X4_SRGB, w: 64, h: 64, layout: 0, comp: COMP_RGBA, rgba: zero_rgba },
        ]);
        let mut raw_small: Vec<u8> = small_pause.clone();
        assert!(matches!(patch_bntx_raw(&mut raw_small).unwrap_err(), E::Format("flair hud: MenuHeader_00 too small for pause badge")));
        assert_eq!(raw_small, small_pause);
    }
}
