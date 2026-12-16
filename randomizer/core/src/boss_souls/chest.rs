use crate::bfevfl::idx16;
use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Cont, Entry, Flow, Kind as Ev, Val};
use crate::boss_souls::carrier::{self, Carrier};
use crate::boss_souls::{of_item, of_tag, Boss};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{action_slot, push, set_bool, sound, DROP, HOLDER, SET};
use crate::dungeon_grant::{merge, OURS, ROOT_ENTRY};
use crate::dungeon_text::NAMES;
use crate::error::{Error as E, Res};
use crate::hints::languages;
use crate::msbt::{self, Msbt};
use crate::placement::hash_of;
use crate::progressive::{add_rows, Size, ANALYZED_TABLE, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Edited;
use crate::staging::Out;

pub const CONTENT: &str = "TBox_Rupee_Green";
pub const ENTRY: &str = "Success_BossSoul_";

pub fn entry_name(tag: &str) -> String {
    format!("{ENTRY}{tag}")
}

pub fn event_name(tag: &str, size: Size) -> String {
    let s: &str = match size {
        Size::Small => "Small",
        Size::Big => "Big",
    };
    format!("{OURS}Soul_{tag}_{s}")
}

pub fn placed(seed: &SeedFile) -> BS<&'static str> {
    seed.placements.values().filter_map(|i| of_item(i)).map(|b| b.tag).collect()
}

pub fn grants(d: &Data, seed: &SeedFile) -> Res<BM<u64, &'static str>> {
    let mut out: BM<u64, &'static str> = BM::new();
    for (loc, item) in &seed.placements {
        let Some(b) = of_item(item) else {
            continue;
        };
        if carrier::of(d, loc) != Some(Carrier::Chest) {
            continue;
        }
        for x in &d.cat.by_name(loc).ok_or_else(|| E::Msg(format!("{loc} is not in the catalog")))?.refs {
            out.insert(x.hash, b.tag);
        }
    }
    Ok(out)
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn mark(y: &mut Byml, g: &BM<u64, &'static str>, used: &mut BS<&'static str>, hit: &mut BS<u64>) -> Res<usize> {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return Ok(0);
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        let Some((h, tag)) = hash_of(a).and_then(|h| g.get(&h).map(|t| (h, *t))) else {
            continue;
        };
        let size: Size = Size::of_gyaml(text(a, "Gyaml"));
        let Some(dy) = a.get_mut("Dynamic").filter(|d| d.get(DROP).is_some()) else {
            continue;
        };
        let want: String = crate::boss_souls::tbox::content(tag);
        let got: &str = text(dy, DROP);
        if got != want {
            return Err(E::Msg(format!("boss souls: chest {h} holds {got} where {want} was expected")));
        }
        dy.set("GetEventName", Node::Str(event_name(tag, size)));
        used.insert(tag);
        hit.insert(h);
        n += 1;
    }
    Ok(n)
}

pub fn apply(file: &str, raw: &[u8], prev: Option<Edited>, g: &BM<u64, &'static str>, used: &mut BS<&'static str>, hit: &mut BS<u64>) -> Res<Option<Edited>> {
    if g.is_empty() {
        return Ok(prev);
    }
    let mut y: Byml = match &prev {
        Some(e) => Byml::parse(&e.bytes)?,
        None => Byml::parse(raw)?,
    };
    if mark(&mut y, g, used, hit)? == 0 {
        return Ok(prev);
    }
    let bytes: Vec<u8> = y.write()?;
    Ok(Some(match prev {
        Some(mut e) => {
            e.bytes = bytes;
            e
        }
        None => Edited { file: file.to_string(), old_len: raw.len(), bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() },
    }))
}

pub fn all_found(g: &BM<u64, &'static str>, hit: &BS<u64>) -> Res<()> {
    match g.keys().find(|h| !hit.contains(h)) {
        Some(h) => Err(E::Msg(format!("chest {h} that holds a boss soul was not found in the scenes, the game files differ"))),
        None => Ok(()),
    }
}

pub fn credit(f: &mut Flow, b: &Boss) -> Res<()> {
    let name: String = entry_name(b.tag);
    if f.entries.iter().any(|e| e.name == name) {
        return Ok(());
    }
    let pad: u16 = f.entries.iter().find(|e| e.name == ROOT_ENTRY).map(|e| e.pad).ok_or(E::Format("boss souls: the chest flow has no Success_ entry"))?;
    let (a, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let first: u16 = idx16(f.events.len())?;
    let give: u16 = first + 1;
    let c: Cont = Cont { items: vec![("ContentName".to_string(), Val::Str(crate::boss_souls::tbox::content(b.tag))), ("IsMiniGame".to_string(), Val::Bool(0))] };
    push(f, Ev::Action { next: give, actor: a, act: set, params: Some(set_bool(b.flag.to_string())) })?;
    push(f, Ev::Sub { next: NONE, params: Some(c), flow: String::new(), entry: ROOT_ENTRY.to_string() })?;
    f.entries.push(Entry { name, subs: vec![give], vars: Vec::new(), main: first, pad });
    Ok(())
}

pub fn edit_flow(f: &mut Flow, used: &BS<&'static str>) -> Res<()> {
    for tag in used {
        let b: &Boss = of_tag(tag).ok_or_else(|| E::Msg(format!("{tag} is not a boss soul")))?;
        credit(f, b)?;
    }
    if let Some(m) = sound(f).first() {
        return Err(E::Msg(format!("boss souls: the chest flow is broken after the new entries, {m}")));
    }
    Ok(())
}

fn flow_file(raw: &[u8], used: &BS<&'static str>) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("boss souls: the flow file has no flow"))?;
    edit_flow(f, used)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, used: &BS<&'static str>) -> Res<()> {
    if used.is_empty() {
        return Ok(());
    }
    for path in [BIG_FLOW, SMALL_FLOW] {
        merge(rf, outs, path, |raw: &[u8]| flow_file(raw, used))?;
    }
    for table in [SETTING_TABLE, ANALYZED_TABLE] {
        let analyzed: bool = table == ANALYZED_TABLE;
        merge(rf, outs, table, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            for size in [Size::Small, Size::Big] {
                let rows: Vec<(String, Option<String>)> = used.iter().map(|t| (event_name(t, size), if analyzed { None } else { Some(entry_name(t)) })).collect();
                add_rows(&mut y, size.template(), &rows)?;
            }
            y.write()
        })?;
    }
    Ok(())
}

pub fn text_file(raw: &[u8], used: &BS<&'static str>) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let n: &sarc::Entry = sarc::get(&es, NAMES).ok_or_else(|| E::Msg(format!("the language archive has no {NAMES}")))?;
    let mut names: Msbt = msbt::parse(&n.data)?;
    for tag in used {
        crate::boss_souls::tbox::put_texts(&mut names, tag)?;
    }
    sarc::set(&mut es, NAMES, names.write()?);
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, more: &mut Vec<Out>, used: &BS<&'static str>) -> Res<()> {
    if used.is_empty() {
        return Ok(());
    }
    for l in languages(rf)? {
        merge(rf, more, &l, |raw: &[u8]| text_file(raw, used))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Actor, Event};
    use crate::boss_souls::BOSSES;

    fn base() -> Flow {
        let a = |n: &str, acts: &[&str]| Actor { name: n.to_string(), sub: String::new(), arg: String::new(), actions: acts.iter().map(|s| s.to_string()).collect(), queries: Vec::new(), params: None, ep: 0xFFFF, cut: 1 };
        Flow {
            name: "Dm_SY_Treasurebox".to_string(),
            actors: vec![a("GameSystemActor", &["EventWait"])],
            events: vec![Event { name: "Event0".to_string(), kind: Ev::Action { next: NONE, actor: 0, act: 0, params: None } }],
            entries: vec![Entry { name: ROOT_ENTRY.to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 3 }],
        }
    }

    fn walk(f: &Flow, entry: &str, tag: &str) -> Vec<String> {
        let mut i: u16 = f.entries.iter().find(|e| e.name == entry).unwrap().main;
        let mut out: Vec<String> = Vec::new();
        let mut steps: usize = 0;
        while i != NONE {
            steps += 1;
            assert!(steps < 20);
            match &f.events[i as usize].kind {
                Ev::Action { next, actor, act, params } => {
                    let a: &Actor = &f.actors[*actor as usize];
                    let p: String = match params.as_ref().and_then(|c| c.get("GameDataName")) {
                        Some(Val::Str(s)) => s.clone(),
                        _ => String::new(),
                    };
                    out.push(format!("{} {} {p}", a.name, a.actions[*act as usize]));
                    i = *next;
                }
                Ev::Sub { next, entry, params, .. } => {
                    assert_eq!(params.as_ref().and_then(|c| c.get("ContentName")), Some(&Val::Str(crate::boss_souls::tbox::content(tag))));
                    out.push(format!("give {entry}"));
                    i = *next;
                }
                k => panic!("unexpected {k:?}"),
            }
        }
        out
    }

    #[test]
    fn each_soul_sets_its_flag_then_gives_its_figure() {
        let mut f: Flow = base();
        let all: BS<&'static str> = BOSSES.iter().map(|b| b.tag).collect();
        edit_flow(&mut f, &all).unwrap();
        assert!(sound(&f).is_empty());
        assert_eq!(f.entries.len(), 1 + BOSSES.len());
        for b in &BOSSES {
            let steps: Vec<String> = walk(&f, &entry_name(b.tag), b.tag);
            assert_eq!(steps, vec![format!("{HOLDER} {SET} {}", b.flag), format!("give {ROOT_ENTRY}")]);
            let e: &Entry = f.entries.iter().find(|e| e.name == entry_name(b.tag)).unwrap();
            assert!(matches!(f.events[e.subs[0] as usize].kind, Ev::Sub { .. }));
            assert!(event_name(b.tag, Size::Small).len() <= 29);
        }
        let again: Flow = f.clone();
        edit_flow(&mut f, &all).unwrap();
        assert_eq!(f, again);
        assert!(edit_flow(&mut base(), &BS::from(["Nobody"])).is_err());
    }

    #[test]
    fn a_chest_is_marked_only_when_it_holds_a_soul() {
        let chest = |h: u64, d: &str| Node::Map(vec![("Dynamic".to_string(), Node::Map(vec![(DROP.to_string(), Node::Str(d.to_string()))])), ("Gyaml".to_string(), Node::Str("Obj_TBox_A_02".to_string())), ("Hash".to_string(), Node::U64(h))]);
        let mut y: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![chest(1, "TBox_Rupee_Blue"), chest(2, "TBox_Soul_Gohma")]))]), version: 7, big: false };
        let g: BM<u64, &'static str> = BM::from([(2, "Gohma")]);
        let (mut used, mut hit): (BS<&'static str>, BS<u64>) = (BS::new(), BS::new());
        assert_eq!(mark(&mut y, &g, &mut used, &mut hit).unwrap(), 1);
        let acts: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(acts[0], chest(1, "TBox_Rupee_Blue"));
        let dy: &Node = acts[1].get("Dynamic").unwrap();
        assert_eq!(text(dy, DROP), "TBox_Soul_Gohma");
        assert_eq!(text(dy, "GetEventName"), event_name("Gohma", Size::Big));
        assert_eq!((used, hit.clone()), (BS::from(["Gohma"]), BS::from([2])));
        assert!(all_found(&g, &hit).is_ok());
        assert!(all_found(&g, &BS::new()).is_err());
    }
}
