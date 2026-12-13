//! HF Paradox Chest, the chest in the rocks east of the cow grotto hole, opens only
//! for a child who read Navi's fairy note beside it as an adult (HrlField_Note_11 sets
//! HaveReadHrlField_Note11; the note is only in the adult map, and the adult chest is an open
//! prop). Its actor, Obj_TBox_A_01_memo11, starts HrlField_Note_11_Treaurebox from its own
//! blackboard, not from the map: that event asks for the flag and only then calls
//! Dm_SY_TreasureboxSmall:Success_, the chest's item get.
//!
//! Features that give a chest an event of their own (progressive items, keys away from home, boss
//! souls, silver rupees, Triforce pieces, dungeon rewards, debug location names) write
//! GetEventName on the map actor. That replaces the note event, and a child opened the chest with
//! no note read. After every such edit, [`stage`] points the chest back at the note event and has
//! that event call the replacement where it called Success_, so the note is still asked for and
//! the item get is the one the feature built.

use std::collections::BTreeSet as BS;
use std::fs;
use std::path::Path as P;

use crate::bfevfl::{Bf, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::placement::hash_of;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const HASH: u64 = 2967378296224661060;
pub const EVENT: &str = "HrlField_Note_11_Treaurebox_D_T";
pub const FLOW: &str = "HrlField_Note_11_Treaurebox";
const GET: (&str, &str) = ("Dm_SY_TreasureboxSmall", "Success_");
pub const MAPS: [&str; 2] = ["Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs", "Banc/HyruleField/HyruleField_Adult_Dynamic.bcett.byml.zs"];
const EV: &str = "GetEventName";

fn flow_path(stem: &str) -> String {
    format!("Event/EventFlow/{stem}.bfevfl.zs")
}

fn staged(work: &P, path: &str) -> Option<Vec<u8>> {
    fs::read(path.split('/').fold(work.to_path_buf(), |a, s| a.join(s))).ok()
}

fn read(rf: &mut Romfs, work: &P, path: &str) -> Res<Vec<u8>> {
    match staged(work, path) {
        Some(z) => rf.zs.decompress(&z),
        None => rf.read_zs(path),
    }
}

/// The event the map gives the chest when a feature replaced the note event.
pub fn replaced(y: &Byml) -> Option<String> {
    let a: &Node = y.root.get("Actors")?.as_arr()?.iter().find(|a| hash_of(a) == Some(HASH))?;
    let ev: &str = a.get("Dynamic")?.get(EV)?.as_str()?;
    (!ev.is_empty() && ev != EVENT).then(|| ev.to_string())
}

/// Points the chest back at the note event.
pub fn restore(y: &mut Byml) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else { return 0 };
    let mut n: usize = 0;
    for a in list.iter_mut().filter(|a| hash_of(a) == Some(HASH)) {
        if let Some(d) = a.get_mut("Dynamic") {
            d.set(EV, Node::Str(EVENT.to_string()));
            n += 1;
        }
    }
    n
}

/// Has the note event call `stem`:`entry` where it called the plain item get, passing on the
/// arguments that entry reads.
pub fn reroute(b: &mut Bf, stem: &str, entry: &str, args: &BS<String>) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or_else(|| E::Msg(format!("note chest: {FLOW} has no flow of its name")))?;
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, Kind::Sub { flow, entry, .. } if flow == GET.0 && entry == GET.1)).collect();
    let [i] = hits.as_slice() else {
        return Err(E::Msg(format!("note chest: {FLOW} calls {}:{} {} times, expected once, the game files differ", GET.0, GET.1, hits.len())));
    };
    let Kind::Sub { next, .. } = f.events[*i].kind else { unreachable!() };
    let params: Option<Cont> = if args.is_empty() { None } else { Some(Cont { items: args.iter().map(|a| (a.clone(), Val::Arg(a.clone()))).collect() }) };
    f.events[*i].kind = Kind::Sub { next, params, flow: stem.to_string(), entry: entry.to_string() };
    Ok(())
}

/// Puts the note back in front of the chest's item get when a feature replaced its event. Reads
/// the built files in `work`; returns nothing when the chest still starts the note event.
pub fn stage(rf: &mut Romfs, work: &P) -> Res<Vec<Out>> {
    let mut found: Vec<(&str, String)> = Vec::new();
    for m in MAPS {
        if let Some(ev) = replaced(&Byml::parse(&read(rf, work, m)?)?) {
            found.push((m, ev));
        }
    }
    let evs: BS<&str> = found.iter().map(|(_, e)| e.as_str()).collect();
    let ev: &str = match evs.len() {
        0 => return Ok(Vec::new()),
        1 => evs.iter().next().copied().unwrap_or_default(),
        _ => return Err(E::Msg(format!("note chest: the two Hyrule Field maps give the chest different events {evs:?}"))),
    };
    let table: Byml = Byml::parse(&read(rf, work, crate::progressive::SETTING_TABLE)?)?;
    let row: crate::debug_names::Row = crate::debug_names::row_of(&table, ev).ok_or_else(|| E::Msg(format!("note chest: the event table has no {ev} row")))?;
    let b: Bf = Bf::parse(&read(rf, work, &flow_path(&row.stem))?)?;
    let f: &Flow = b.flows.iter().find(|f| f.name == row.stem).or(b.flows.first()).ok_or_else(|| E::Msg(format!("note chest: {} has no flow", row.stem)))?;
    let main: u16 = f.entries.iter().find(|e| e.name == row.entry).map(|e| e.main).ok_or_else(|| E::Msg(format!("note chest: {} has no entry {}", row.stem, row.entry)))?;
    let args: BS<String> = crate::debug_names::args_from(f, main);
    let have = |p: &str| staged(work, p);
    let mut outs: Vec<Out> = Vec::new();
    for (m, _) in &found {
        outs.push(crate::qol::edit_zs(rf, &have, m, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            restore(&mut y);
            y.write()
        })?);
    }
    outs.push(crate::qol::edit_zs(rf, &have, &flow_path(FLOW), |raw: &[u8]| {
        let mut b: Bf = Bf::parse(raw)?;
        reroute(&mut b, &row.stem, &row.entry, &args)?;
        b.write()
    })?);
    Ok(outs)
}
