use super::drops::{Cut, HEART};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const FILE: &str = "GameParameter/DropGlobalParam/Default.game__drop__DropGlobalParam.bgyml";
pub const MASTER: &str = "DropLotteryMasterData";
pub const NEEDS: [&str; 2] = ["DepletedInfoData1", "DepletedInfoData2"];
pub const BOOST: &str = "AddProbability";
pub const SWAPS: &str = "ReplaceSetting";
pub const SWAP_LIST: &str = "ReplaceActor";
pub const HEART_SLOTS: [&str; 1] = ["HpActor"];
pub const HEART_ACTOR: &str = "Work/Actor/Obj_Heart.engine__actor__ActorParam.gyml";
pub const FILLER: &str = "Work/Actor/Obj_Rupee_Green.engine__actor__ActorParam.gyml";
pub const UNLOCKS: &str = "DropUnlockCondition";
pub const UNLOCK_ACTOR: &str = "Actor";
pub const SWAP_TARGET: &str = "TargetActor";
pub const BUG_ACTOR: &str = "Work/Actor/Animal_Insect.engine__actor__ActorParam.gyml";
/// The lists [`free_bugs`] takes the bug out of, with the key naming each row's actor and how
/// many bug rows the game has there: the unlock row (game data `ScrubBusinessSeed_IsSellingBug`)
/// and the two swaps to a green rupee (conditions `Unlock` and the unnamed 857670252).
pub const BUG_ROWS: [(&str, &str, usize); 2] = [(UNLOCKS, UNLOCK_ACTOR, 1), (SWAPS, SWAP_TARGET, 2)];

const STR: u8 = 0xA0;
const ARR: u8 = 0xC0;
const MAP: u8 = 0xC1;
const HASH: u8 = 0x20;
const INT: u8 = 0xD1;

fn cut() -> Error {
    Error::Format("difficulty: the drop lottery file is truncated")
}

pub(crate) struct Doc<'a> {
    b: &'a [u8],
    keys: Vec<String>,
    strs: Vec<String>,
}

#[derive(Clone, Copy)]
pub(crate) struct Slot {
    pub(crate) ty: u8,
    pub(crate) val: u32,
    pub(crate) at: usize,
}

impl<'a> Doc<'a> {
    fn u32(&self, o: usize) -> Res<u32> {
        let s: &[u8] = self.b.get(o..o + 4).ok_or_else(cut)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn u8(&self, o: usize) -> Res<u8> {
        self.b.get(o).copied().ok_or_else(cut)
    }

    fn count(&self, o: usize) -> Res<usize> {
        Ok((self.u32(o)? >> 8) as usize)
    }

    fn table(&self, o: usize) -> Res<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        if o == 0 {
            return Ok(out);
        }
        for i in 0..self.count(o)? {
            let a: usize = o + self.u32(o + 4 + 4 * i)? as usize;
            let tail: &[u8] = self.b.get(a..).ok_or_else(cut)?;
            let z: usize = tail.iter().position(|c| *c == 0).ok_or_else(cut)?;
            out.push(String::from_utf8_lossy(&tail[..z]).to_string());
        }
        Ok(out)
    }

    pub(crate) fn open(b: &'a [u8]) -> Res<Doc<'a>> {
        if b.get(..2) != Some(b"YB") {
            return Err(Error::Format("difficulty: the drop lottery file is not a little endian byml"));
        }
        let mut d: Doc = Doc { b, keys: Vec::new(), strs: Vec::new() };
        d.keys = d.table(d.u32(4)? as usize)?;
        d.strs = d.table(d.u32(8)? as usize)?;
        Ok(d)
    }

    pub(crate) fn root(&self) -> Res<Slot> {
        let o: usize = self.u32(12)? as usize;
        Ok(Slot { ty: self.u8(o)?, val: o as u32, at: 12 })
    }

    pub(crate) fn map(&self, s: Slot) -> Res<Vec<(String, Slot)>> {
        let mut out: Vec<(String, Slot)> = Vec::new();
        if s.ty != MAP {
            return Ok(out);
        }
        let o: usize = s.val as usize;
        for i in 0..self.count(o)? {
            let p: usize = o + 4 + 8 * i;
            let k: usize = (self.u32(p)? & 0xFF_FFFF) as usize;
            let name: String = self.keys.get(k).cloned().ok_or_else(cut)?;
            out.push((name, Slot { ty: self.u8(p + 3)?, val: self.u32(p + 4)?, at: p + 4 }));
        }
        Ok(out)
    }

    pub(crate) fn hash(&self, s: Slot) -> Res<Vec<(u32, Slot)>> {
        let mut out: Vec<(u32, Slot)> = Vec::new();
        if s.ty != HASH {
            return Ok(out);
        }
        let o: usize = s.val as usize;
        let n: usize = self.count(o)?;
        for i in 0..n {
            let p: usize = o + 4 + 8 * i;
            out.push((self.u32(p)?, Slot { ty: self.u8(o + 4 + 8 * n + i)?, val: self.u32(p + 4)?, at: p + 4 }));
        }
        Ok(out)
    }

    pub(crate) fn arr(&self, s: Slot) -> Res<Vec<Slot>> {
        let mut out: Vec<Slot> = Vec::new();
        if s.ty != ARR {
            return Ok(out);
        }
        let o: usize = s.val as usize;
        let n: usize = self.count(o)?;
        let vo: usize = (o + 4 + n + 3) & !3;
        for i in 0..n {
            out.push(Slot { ty: self.u8(o + 4 + i)?, val: self.u32(vo + 4 * i)?, at: vo + 4 * i });
        }
        Ok(out)
    }

    pub(crate) fn text(&self, s: Slot) -> Option<&str> {
        if s.ty != STR {
            return None;
        }
        self.strs.get(s.val as usize).map(|x| x.as_str())
    }
}

pub(crate) fn find(m: &[(String, Slot)], k: &str) -> Option<Slot> {
    m.iter().find(|e| e.0 == k).map(|e| e.1)
}

/// Rewrites the array at `o` to hold only `items`, in place: the new layout is never longer than
/// the old one, so every other node keeps its offset and the file keeps its size.
fn pack_arr(out: &mut [u8], o: usize, items: &[Slot]) -> Res<()> {
    let n: usize = items.len();
    out.get_mut(o..o + 4).ok_or_else(cut)?.copy_from_slice(&(u32::from(ARR) | ((n as u32) << 8)).to_le_bytes());
    let vo: usize = (o + 4 + n + 3) & !3;
    for (i, x) in items.iter().enumerate() {
        *out.get_mut(o + 4 + i).ok_or_else(cut)? = x.ty;
    }
    out.get_mut(o + 4 + n..vo).ok_or_else(cut)?.fill(0);
    for (i, x) in items.iter().enumerate() {
        out.get_mut(vo + 4 * i..vo + 4 * i + 4).ok_or_else(cut)?.copy_from_slice(&x.val.to_le_bytes());
    }
    Ok(())
}

/// Bug drops without the bottle lock. The game locks the bug behind the game data
/// `ScrubBusinessSeed_IsSellingBug`, which is `IsGet` of the empty Bottle, Bottle with Bugs or
/// Ruto's Letter only, and swaps a locked bug for a green rupee. A seed whose first bottle comes
/// filled (a Bottle with Milk, say) never sets those, so grass and bug rocks hand out rupees for
/// good while the logic expects bugs. This drops the bug's unlock row and both rules that swap
/// the bug for a rupee; the game data itself stays, since the Deku Scrub sales read it too.
/// Refuses a file whose bug rows differ from the game's (a second pass included).
pub fn free_bugs(raw: &[u8]) -> Res<Vec<u8>> {
    let d: Doc = Doc::open(raw)?;
    let top: Vec<(String, Slot)> = d.map(d.root()?)?;
    let master: Vec<(String, Slot)> = d.map(find(&top, MASTER).ok_or(Error::Format("bug drops: the drop lottery file has no master data"))?)?;
    let mut out: Vec<u8> = raw.to_vec();
    for (list, key, want) in BUG_ROWS {
        let s: Slot = find(&master, list).filter(|s| s.ty == ARR).ok_or_else(|| Error::Msg(format!("bug drops: the drop lottery file has no {list} list")))?;
        let all: Vec<Slot> = d.arr(s)?;
        let mut keep: Vec<Slot> = Vec::new();
        for x in &all {
            let bug: bool = x.ty == MAP && find(&d.map(*x)?, key).and_then(|t| d.text(t)) == Some(BUG_ACTOR);
            if !bug {
                keep.push(*x);
            }
        }
        let gone: usize = all.len() - keep.len();
        if gone != want {
            return Err(Error::Msg(format!("bug drops: {list} has {gone} bug rows, expected {want}")));
        }
        pack_arr(&mut out, s.val as usize, &keep)?;
    }
    Ok(out)
}

/// Stages [`free_bugs`] on top of what is already staged in `more` or written to `work`. Always on:
/// the difficulty drop edits read the staged file and apply on top.
pub fn stage_free_bugs(rf: &mut Romfs, more: &mut Vec<Out>, work: &std::path::Path) -> Res<()> {
    crate::staging::edit_staged(rf, more, work, FILE, false, free_bugs)
}

pub fn edit(raw: &[u8], c: Cut) -> Res<Option<Vec<u8>>> {
    if !c.any() {
        return Ok(None);
    }
    let d: Doc = Doc::open(raw)?;
    let top: Vec<(String, Slot)> = d.map(d.root()?)?;
    let master: Vec<(String, Slot)> = d.map(find(&top, MASTER).ok_or(Error::Format("difficulty: the drop lottery file has no master data"))?)?;
    let filler: u32 = d.strs.iter().position(|s| s == FILLER).ok_or(Error::Format("difficulty: the drop lottery file never names the green rupee"))? as u32;
    let wanted = |t: u32| -> bool { c.hearts && t == HEART };
    let mut puts: Vec<(usize, u32)> = Vec::new();
    for name in NEEDS {
        let Some(s) = find(&master, name) else {
            continue;
        };
        let rows: Vec<(u32, Slot)> = d.hash(s)?;
        let shared: Vec<u32> = rows.iter().filter(|r| !wanted(r.0)).map(|r| r.1.val).collect();
        for (t, row) in &rows {
            if !wanted(*t) || shared.contains(&row.val) {
                continue;
            }
            if let Some(x) = find(&d.map(*row)?, BOOST)
                && x.ty == INT
                && x.val != 0
            {
                puts.push((x.at, 0));
            }
        }
    }
    let mut slots: Vec<&str> = Vec::new();
    if c.hearts {
        slots.extend(HEART_SLOTS);
    }
    for k in slots {
        if let Some(x) = find(&master, k)
            && x.ty == STR
            && x.val != filler
        {
            puts.push((x.at, filler));
        }
    }
    if c.hearts
        && let Some(s) = find(&master, SWAPS)
    {
        for rule in d.arr(s)? {
            let Some(list) = find(&d.map(rule)?, SWAP_LIST) else {
                continue;
            };
            for item in d.arr(list)? {
                if let Some(x) = find(&d.map(item)?, SWAP_LIST)
                    && d.text(x) == Some(HEART_ACTOR)
                {
                    puts.push((x.at, filler));
                }
            }
        }
    }
    if puts.is_empty() {
        return Ok(None);
    }
    let mut out: Vec<u8> = raw.to_vec();
    for (at, v) in puts {
        out.get_mut(at..at + 4).ok_or_else(cut)?.copy_from_slice(&v.to_le_bytes());
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    pub const AMMO_SLOTS: [&str; 8] = ["ArrowActor", "ArrowActorMid", "BombActor", "BombchuActor", "DekuNutActor", "DekuSeedActor", "DekuSeedActorMid", "DekuStickActor"];

    fn boosts(raw: &[u8]) -> Res<Vec<(u32, i32)>> {
        let d: Doc = Doc::open(raw)?;
        let master: Vec<(String, Slot)> = d.map(find(&d.map(d.root()?)?, MASTER).ok_or_else(cut)?)?;
        let mut out: Vec<(u32, i32)> = Vec::new();
        for name in NEEDS {
            let Some(s) = find(&master, name) else {
                continue;
            };
            for (t, row) in d.hash(s)? {
                if let Some(x) = find(&d.map(row)?, BOOST) {
                    out.push((t, x.val as i32));
                }
            }
        }
        Ok(out)
    }

    fn actor_of(raw: &[u8], key: &str) -> Res<Option<String>> {
        let d: Doc = Doc::open(raw)?;
        let master: Vec<(String, Slot)> = d.map(find(&d.map(d.root()?)?, MASTER).ok_or_else(cut)?)?;
        Ok(find(&master, key).and_then(|s| d.text(s)).map(|s| s.to_string()))
    }

    fn game() -> Option<Vec<u8>> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        Romfs::open(&p).ok()?.read(FILE).ok()
    }

    /// Each row of `list` as (its actor under `key`, the rest of its fields as text).
    fn rows(raw: &[u8], list: &str, key: &str) -> Vec<(Option<String>, Vec<String>)> {
        let d: Doc = Doc::open(raw).unwrap();
        let master: Vec<(String, Slot)> = d.map(find(&d.map(d.root().unwrap()).unwrap(), MASTER).unwrap()).unwrap();
        let mut out: Vec<(Option<String>, Vec<String>)> = Vec::new();
        for r in d.arr(find(&master, list).unwrap()).unwrap() {
            let m: Vec<(String, Slot)> = d.map(r).unwrap();
            let actor: Option<String> = find(&m, key).and_then(|s| d.text(s)).map(|s| s.to_string());
            let rest: Vec<String> = m.iter().filter(|e| e.0 != key).map(|(k, s)| format!("{k}={}", d.text(*s).map(|t| t.to_string()).unwrap_or_else(|| format!("{}:{}", s.ty, s.val)))).collect();
            out.push((actor, rest));
        }
        out
    }

    #[test]
    fn bugs_lose_their_bottle_lock_and_nothing_else_moves() {
        let Some(raw) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let out: Vec<u8> = free_bugs(&raw).unwrap();
        assert_eq!(out.len(), raw.len());
        for (list, key, want) in BUG_ROWS {
            let was = rows(&raw, list, key);
            let now = rows(&out, list, key);
            let not_bug = |r: &&(Option<String>, Vec<String>)| r.0.as_deref() != Some(BUG_ACTOR);
            assert_eq!(was.iter().filter(|r| !not_bug(r)).count(), want, "{list}");
            assert_eq!(now.iter().collect::<Vec<_>>(), was.iter().filter(not_bug).collect::<Vec<_>>(), "{list} keeps every other row in order");
        }
        assert!(rows(&raw, UNLOCKS, UNLOCK_ACTOR).iter().any(|r| r.1.iter().any(|f| f == "GameDataName=ScrubBusinessSeed_IsSellingBug")));
        assert!(!rows(&out, UNLOCKS, UNLOCK_ACTOR).iter().any(|r| r.1.iter().any(|f| f == "GameDataName=ScrubBusinessSeed_IsSellingBug")));
        let d: Doc = Doc::open(&raw).unwrap();
        let master: Vec<(String, Slot)> = d.map(find(&d.map(d.root().unwrap()).unwrap(), MASTER).unwrap()).unwrap();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for (list, _, _) in BUG_ROWS {
            let s: Slot = find(&master, list).unwrap();
            let n: usize = d.arr(s).unwrap().len();
            let o: usize = s.val as usize;
            spans.push((o, ((o + 4 + n + 3) & !3) + 4 * n));
        }
        for (i, (a, b)) in raw.iter().zip(&out).enumerate() {
            if a != b {
                assert!(spans.iter().any(|(s, e)| (*s..*e).contains(&i)), "byte {i:#x} outside the two lists changed");
            }
        }
        assert_eq!(actor_of(&out, "InsectActorName").unwrap().as_deref(), Some(BUG_ACTOR), "the lottery still names the bug");
        assert!(free_bugs(&out).is_err(), "a second pass is refused");
        let hearts: Vec<u8> = edit(&out, Cut { hearts: true, ammo: false }).unwrap().unwrap();
        assert_eq!(actor_of(&hearts, "HpActor").unwrap().as_deref(), Some(FILLER));
        assert_eq!(rows(&hearts, UNLOCKS, UNLOCK_ACTOR), rows(&out, UNLOCKS, UNLOCK_ACTOR), "the heart cut applies on top");
    }

    #[test]
    fn nothing_is_cut_without_an_option_and_bad_bytes_are_refused() {
        assert!(edit(b"YB", Cut::default()).unwrap().is_none());
        assert!(edit(b"XX\x07\x00", Cut { hearts: true, ammo: false }).is_err());
        assert!(edit(b"YB\x07\x00", Cut { hearts: true, ammo: false }).is_err());
    }

    #[test]
    fn the_game_lottery_stops_handing_out_hearts_but_keeps_the_ammo_boost() {
        let Some(raw) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let before: Vec<(u32, i32)> = boosts(&raw).unwrap();
        assert!(before.iter().any(|(t, v)| *t == HEART && *v > 0));
        let hearts: Vec<u8> = edit(&raw, Cut { hearts: true, ammo: false }).unwrap().unwrap();
        assert_eq!(hearts.len(), raw.len());
        let after: Vec<(u32, i32)> = boosts(&hearts).unwrap();
        for ((t, a), (_, b)) in before.iter().zip(after.iter()) {
            assert_eq!(*b, if *t == HEART { 0 } else { *a }, "type {t}");
        }
        assert_eq!(actor_of(&hearts, "HpActor").unwrap().as_deref(), Some(FILLER));
        assert_eq!(actor_of(&hearts, "BombActor").unwrap(), actor_of(&raw, "BombActor").unwrap());
        assert_eq!(actor_of(&hearts, "MpActor").unwrap(), actor_of(&raw, "MpActor").unwrap());
        assert!(!String::from_utf8_lossy(&hearts).is_empty());
        let both: Vec<u8> = edit(&raw, Cut { hearts: true, ammo: true }).unwrap().unwrap();
        assert_eq!(both, hearts, "cutting ammo leaves the lottery alone so the boss fights keep the game's low-ammo help");
        assert!(edit(&raw, Cut { hearts: false, ammo: true }).unwrap().is_none());
        let ammo_types: [u32; 5] = [super::super::drops::SHOTS, super::super::drops::BOMB, super::super::drops::NUT, super::super::drops::STICK, super::super::drops::ARROWS];
        let kept: Vec<(u32, i32)> = boosts(&both).unwrap();
        for (t, v) in kept.iter().filter(|(t, _)| ammo_types.contains(t)) {
            assert!(*v > 0, "type {t} keeps its low-supply boost");
        }
        for (t, v) in boosts(&both).unwrap() {
            if t == HEART {
                assert_eq!(v, 0, "type {t}");
            }
        }
        for k in AMMO_SLOTS {
            assert_eq!(actor_of(&both, k).unwrap(), actor_of(&raw, k).unwrap(), "{k} keeps its actor so boss drops still resolve");
        }
        assert_eq!(actor_of(&both, "MpActor").unwrap(), actor_of(&raw, "MpActor").unwrap());
        assert_eq!(actor_of(&both, "FairyActorName").unwrap(), actor_of(&raw, "FairyActorName").unwrap());
        assert!(edit(&both, Cut { hearts: true, ammo: true }).unwrap().is_none());
    }
}
