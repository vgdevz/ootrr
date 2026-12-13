use crate::bfevfl::{Bf, Cont, Event, Val};
use crate::dungeon_text::{is_english, NAMES};
use crate::error::{Error as E, Res};
use crate::flow_locations::{dict_id, path_of, StagedFile};
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::staging::{rewrite, Out};
use crate::zs;

pub const SETTING: &str = "scrub_prices";
pub const NUM: u16 = 98;
pub const FIXED: &str = "scrub_price_fixed";
pub const FIXED_NUM: u16 = 99;
pub const HINT: &str = "scrub_hint_text";
pub const HINT_NUM: u16 = 100;
pub const MAX: i32 = 99;
const CAT: &str = "scrub_sale";
const FILE: &str = "Enemy_Scrub_Business_Common.bfevfl";
const PRICE: &str = "Price";
const SAYS: &str = "SellerMessageId";
const MSG_FILE: &str = "EventFlowMsg/Enemy_Event.msbt";
const MSG_ID: &str = "EventFlowMsg/Enemy_Event";
const LABEL: &str = "OOTRR_Scrub_";
pub const PRICE_TAG: &str = "{2.12:100053696d706c6553686f705f5072696365ffff}";
const MYSTERY: &str = "Mystery Item";
const MYSTERY_OTHER: &str = "???";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Vanilla,
    Cheap,
    Fixed(i32),
    Wallet(crate::wallet_prices::Weights),
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Mode {
    read_as(s, SETTING, FIXED, "scrub", bad)
}

pub fn read_as(s: &Settings, setting: &str, fixed: &str, key: &str, bad: &mut Vec<String>) -> Mode {
    match s.text(setting) {
        Ok("vanilla") => Mode::Vanilla,
        Ok("cheap") => Mode::Cheap,
        Ok("fixed") => match s.int(fixed) {
            Ok(n) => Mode::Fixed((n as i32).clamp(0, MAX)),
            Err(e) => {
                bad.push(e.to_string());
                Mode::Vanilla
            }
        },
        Ok("wallet") => Mode::Wallet(crate::wallet_prices::read(s, key, bad)),
        Ok(v) => {
            bad.push(format!("{setting} is {v}, which is not a known choice"));
            Mode::Vanilla
        }
        Err(e) => {
            bad.push(e.to_string());
            Mode::Vanilla
        }
    }
}

pub fn sellable(l: &crate::flow_locations::Loc) -> bool {
    l.cat == CAT && l.edits.iter().any(|e| e.file == FILE)
}

pub fn read_hint(s: &Settings, bad: &mut Vec<String>) -> bool {
    s.flag(HINT).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    })
}

pub fn price(m: Mode, seed: &str, loc: &str) -> Option<i32> {
    match m {
        Mode::Vanilla => None,
        Mode::Fixed(n) => Some(n),
        Mode::Cheap => {
            let a: u32 = crate::murmur::murmur3_32(format!("{seed}|{loc}|a").as_bytes(), 0x5c2b);
            let b: u32 = crate::murmur::murmur3_32(format!("{seed}|{loc}|b").as_bytes(), 0x5c2b);
            Some(((a % 20).min(b % 20) * 5) as i32)
        }
        Mode::Wallet(w) => {
            let t: u32 = crate::murmur::murmur3_32(format!("{seed}|{loc}|wt").as_bytes(), 0x5c2b);
            let v: u32 = crate::murmur::murmur3_32(format!("{seed}|{loc}|wp").as_bytes(), 0x5c2b);
            Some(crate::wallet_prices::price(&w, None, u64::from(t), u64::from(v)))
        }
    }
}

fn id(l: &str) -> String {
    format!("{MSG_ID}:{l}")
}

pub fn msg_id(loc: &str) -> String {
    id(&label(loc))
}

fn label(loc: &str) -> String {
    let key: String = loc.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("{LABEL}{key}")
}

struct Sale {
    label: String,
    names: Vec<String>,
    price: Option<i32>,
    events: Vec<(usize, String)>,
}

fn sales(d: &Data, seed: &SeedFile, m: Mode) -> Vec<Sale> {
    let mut out: Vec<Sale> = Vec::new();
    for (name, item) in &seed.placements {
        let Some(l) = d.flow.by_name(name).filter(|l| sellable(l)) else {
            continue;
        };
        let events: Vec<(usize, String)> = l.edits.iter().filter(|e| e.file == FILE).map(|e| (e.index, e.event.clone())).collect();
        out.push(Sale { label: label(name), names: names(d, name, item), price: price(m, &seed.seed, name), events });
    }
    out
}

fn names(d: &Data, loc: &str, item: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let own: Option<String> = d.item(item).and_then(|i| i.actor.clone());
    let shown: Option<String> = own.clone().map(|a| crate::slice::flow_pool::dest_form(d, item, loc, a));
    let grant: Option<String> = crate::start_items::table::GROUPS.iter().find(|g| g.logic == item).and_then(|g| match g.recipe {
        crate::start_items::table::Recipe::Grant(ids) => ids.first().map(|x| x.to_string()),
        _ => None,
    });
    for a in [own, shown, grant].into_iter().flatten() {
        let n: String = format!("{a}_Name");
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

fn named_by(rf: &mut Romfs, actor: &str) -> Res<Option<String>> {
    let p: String = format!("Pack/Actor/{actor}.pack.zs");
    if !rf.has(&p)? {
        return Ok(None);
    }
    let es: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&p)?)?;
    let cs: Vec<(String, String)> = crate::pickup_persist::components(&es, actor)?;
    Ok(cs
        .iter()
        .find(|(k, _)| k == "ActorNameRef")
        .and_then(|(_, v)| v.rsplit('/').next())
        .and_then(|f| f.split(".engine__actor__").next())
        .filter(|w| !w.is_empty())
        .map(|w| format!("{w}_Name")))
}

fn with_refs(rf: &mut Romfs, names: Vec<String>) -> Res<Vec<String>> {
    let mut out: Vec<String> = names.clone();
    for n in &names {
        let Some(a) = n.strip_suffix("_Name") else {
            continue;
        };
        if let Some(r) = named_by(rf, a)?
            && !out.contains(&r)
        {
            out.push(r);
        }
    }
    Ok(out)
}

/// Sets one parameter of a scrub sale event. When Menu scrubs as one time sales (crate::scrubs_b)
/// already turned the shared one time sale into a call with arguments, the value goes to the rows

/// The events a sale event became when its item was wrapped into tier or bag checks
/// (crate::flow_wrap): every event reachable from it, within a few steps, that carries `key`.
pub fn wrapped_sales(f: &crate::bfevfl::Flow, at: usize, key: &str) -> Vec<usize> {
    use crate::bfevfl::Kind;
    let mut out: Vec<usize> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    let mut todo: Vec<(usize, usize)> = vec![(at, 0)];
    while let Some((i, depth)) = todo.pop() {
        if i >= f.events.len() || seen.contains(&i) || depth > 6 {
            continue;
        }
        seen.push(i);
        let k: &Kind = &f.events[i].kind;
        if i != at && k.params().is_some_and(|c| c.items.iter().any(|(n, _)| n == key)) {
            out.push(i);
            continue;
        }
        let next: Vec<u16> = match k {
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => vec![*next],
            Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
            Kind::Label { .. } => Vec::new(),
        };
        todo.extend(next.into_iter().filter(|n| *n != crate::bfevfl::flow::NONE).map(|n| (usize::from(n), depth + 1)));
    }
    out
}

/// that pass that argument instead.
fn set(f: &mut crate::bfevfl::Flow, index: usize, name: &str, key: &str, v: Val) -> Res<()> {
    let e: &mut Event = f.events.get_mut(index).ok_or_else(|| E::Msg(format!("scrub sales: event index {index} is out of range")))?;
    if e.name != name {
        return Err(E::Msg(format!("scrub sales: event {index} is named {} and not {name}, the game files differ", e.name)));
    }
    if !e.kind.params().is_some_and(|c| c.items.iter().any(|(k, _)| k == key)) {
        // A sale wrapped into tier or bag checks: set every copy of the sale.
        let copies: Vec<usize> = wrapped_sales(f, index, key);
        if copies.is_empty() {
            return Err(E::Msg(format!("scrub sales: {name} has no {key}")));
        }
        for i in copies {
            let n: String = f.events[i].name.clone();
            set(f, i, &n, key, v.clone())?;
        }
        return Ok(());
    }
    let e: &mut Event = &mut f.events[index];
    let c: &mut Cont = e.kind.params_mut().ok_or_else(|| E::Msg(format!("scrub sales: {name} has no parameters")))?;
    let slot: &mut Val = c.items.iter_mut().find(|(k, _)| k == key).map(|(_, x)| x).ok_or_else(|| E::Msg(format!("scrub sales: {name} has no {key}")))?;
    match (slot, &v) {
        (Val::Arg(a), _) if crate::scrubs_b::is_sale(index, name) => {
            let a: String = a.clone();
            crate::scrubs_b::set_rows(f, &a, &v).map_err(|e| E::Msg(format!("scrub sales: {name} passes {key} as {a}, {e}")))
        }
        (x @ Val::Int(_), Val::Int(_)) | (x @ Val::Str(_), Val::Str(_)) => {
            *x = v;
            Ok(())
        }
        _ => Err(E::Msg(format!("scrub sales: {name} has no {key} of the expected kind"))),
    }
}

fn edit_flow(raw: &[u8], sales: &[Sale]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f = b.flows.first_mut().ok_or(E::Format("scrub sales: the flow file holds no flow"))?;
    for s in sales {
        for (index, name) in &s.events {
            if let Some(p) = s.price {
                set(f, *index, name, PRICE, Val::Int(p))?;
            }
            set(f, *index, name, SAYS, Val::Str(id(&s.label)))?;
        }
    }
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(E::Format("scrub sales: the edited flow does not parse back"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, d: &Data, seed: &SeedFile, m: Mode, files: &mut Vec<StagedFile>) -> Res<()> {
    let ss: Vec<Sale> = sales(d, seed, m);
    if ss.is_empty() {
        return Ok(());
    }
    let path: String = path_of(FILE);
    match files.iter().position(|x| x.path == path) {
        Some(i) => {
            let id: Option<u32> = dict_id(&files[i].z);
            let raw: Vec<u8> = rf.zs.decompress(&files[i].z)?;
            let out: Vec<u8> = edit_flow(&raw, &ss)?;
            files[i].new = out.len();
            files[i].z = zs::compress_raw(&out, id)?;
        }
        None => {
            let o: Out = rewrite(rf, &path, |raw: &[u8]| edit_flow(raw, &ss))?;
            files.push(StagedFile { path: o.path, z: o.z, old: o.old, new: o.new });
        }
    }
    Ok(())
}

fn lit(out: &mut Vec<Tok>, s: &str) -> Res<()> {
    out.extend(msbt::from_markup(s)?);
    Ok(())
}

fn compose(item: &[Tok], english: bool) -> Res<Vec<Tok>> {
    let mut out: Vec<Tok> = Vec::new();
    if english {
        lit(&mut out, "{3.0:0f0000}I've got a {0.3:0000}")?;
        out.extend(item.iter().cloned());
        lit(&mut out, &format!("{{0.3:ffff}} for you! It's\n{{0.3:0000}}{PRICE_TAG} rupees{{0.3:ffff}}.{{5.0}} Wanna buy it?"))?;
    } else {
        lit(&mut out, "{3.0:0f0000}{0.3:0000}")?;
        out.extend(item.iter().cloned());
        lit(&mut out, &format!("{{0.3:ffff}}\n{{0.3:0000}}{PRICE_TAG}{{0.3:ffff}}{{5.0}}"))?;
    }
    Ok(out)
}

fn text_file(raw: &[u8], sales: &[(String, Vec<String>)], english: bool) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let names: Option<Msbt> = sarc::get(&es, NAMES).map(|e| msbt::parse(&e.data)).transpose()?;
    let e: &sarc::Entry = sarc::get(&es, MSG_FILE).ok_or_else(|| E::Msg(format!("the language archive has no {MSG_FILE}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    let mystery: Vec<Tok> = msbt::from_markup(if english { MYSTERY } else { MYSTERY_OTHER })?;
    for (lab, want) in sales {
        let named: Option<Vec<Tok>> = names.as_ref().and_then(|n| want.iter().find_map(|w| n.text(w).ok().filter(|t| !t.is_empty())));
        m.put_tokens(lab, &compose(named.as_deref().unwrap_or(&mystery), english)?)?;
    }
    sarc::set(&mut es, MSG_FILE, m.write()?);
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, d: &Data, seed: &SeedFile, hint: bool, jobs: &[crate::scrubs_b::Job], more: &mut Vec<Out>) -> Res<()> {
    let mut ss: Vec<(String, Vec<String>)> = sales(d, seed, Mode::Vanilla).into_iter().map(|s| (s.label, if hint { s.names } else { Vec::new() })).collect();
    ss.extend(jobs.iter().map(|j| (label(&j.scrub.location), if hint { names(d, &j.scrub.location, &j.item) } else { Vec::new() })));
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for (l, n) in ss {
        all.push((l, with_refs(rf, n)?));
    }
    let ss: Vec<(String, Vec<String>)> = all;
    if ss.is_empty() {
        return Ok(());
    }
    for l in crate::hints::languages(rf)? {
        let english: bool = is_english(&l);
        crate::dungeon_grant::merge(rf, more, &l, |raw: &[u8]| text_file(raw, &ss, english))?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn cheap_prices_stay_in_range_and_repeat_for_the_same_seed() {
        for n in 0..200 {
            let s: String = format!("seed {n}");
            let p: i32 = price(Mode::Cheap, &s, "DMC Deku Scrub").unwrap();
            assert!((0..=95).contains(&p) && p % 5 == 0, "{p}");
            assert_eq!(Some(p), price(Mode::Cheap, &s, "DMC Deku Scrub"));
        }
        assert_eq!(price(Mode::Vanilla, "x", "DMC Deku Scrub"), None);
        assert_eq!(price(Mode::Fixed(25), "x", "DMC Deku Scrub"), Some(25));
    }

    #[test]
    fn a_price_and_line_for_the_crater_scrub_reach_the_rows_once_menu_scrubs_take_its_sale() {
        let mut b: Bf = crate::scrubs_b::flow::tests::sample();
        crate::scrubs_b::base(&mut b.flows[0]).unwrap();
        let sale: Sale = Sale { label: label("DMC Deku Scrub"), names: Vec::new(), price: Some(20), events: vec![(155, "Event293".to_string())] };
        let out: Bf = Bf::parse(&edit_flow(&b.write().unwrap(), &[sale]).unwrap()).unwrap();
        let f: &crate::bfevfl::Flow = &out.flows[0];
        let c: &Cont = f.events[155].kind.params().unwrap();
        assert_eq!(c.get(PRICE), Some(&Val::Arg("SalePrice".to_string())));
        assert_eq!(c.get(SAYS), Some(&Val::Arg("SaleMsg".to_string())));
        for i in [327, 172, 171] {
            let r: &Cont = f.events[i].kind.params().unwrap();
            assert_eq!(r.get("SalePrice"), Some(&Val::Int(20)), "{i}");
            assert_eq!(r.get("SaleMsg"), Some(&Val::Str(format!("{MSG_ID}:OOTRR_Scrub_DMCDekuScrub"))), "{i}");
        }
        // Without the menu scrubs the sale event itself takes the values.
        let plain: Bf = crate::scrubs_b::flow::tests::sample();
        let sale: Sale = Sale { label: label("DMC Deku Scrub"), names: Vec::new(), price: None, events: vec![(155, "Event293".to_string())] };
        let out: Bf = Bf::parse(&edit_flow(&plain.write().unwrap(), &[sale]).unwrap()).unwrap();
        let c: &Cont = out.flows[0].events[155].kind.params().unwrap();
        assert_eq!(c.get(PRICE), Some(&Val::Int(100)));
        assert_eq!(c.get(SAYS), Some(&Val::Str(format!("{MSG_ID}:OOTRR_Scrub_DMCDekuScrub"))));
    }

    #[test]
    fn each_scrub_gets_its_own_line_with_the_live_price() {
        assert_eq!(label("DMC Deku Scrub"), "OOTRR_Scrub_DMCDekuScrub");
        assert_ne!(label("DMC Deku Scrub"), label("HF Paradox Deku Scrub Grotto"));
        let t: Vec<Tok> = compose(&msbt::from_markup("Longshot").unwrap(), true).unwrap();
        let s: String = msbt::to_markup(&t);
        assert!(s.contains("Longshot") && s.contains(PRICE_TAG), "{s}");
    }

    #[test]
    fn the_text_id_of_a_location_is_the_enemy_event_line_named_after_it() {
        assert_eq!(msg_id("LW Theater Business Scrub Potion"), "EventFlowMsg/Enemy_Event:OOTRR_Scrub_LWTheaterBusinessScrubPotion");
        assert_ne!(msg_id("LW Theater Business Scrub Potion"), msg_id("LW Theater Business Scrub Bug"));
    }

    #[test]
    fn a_single_sale_scrub_says_the_text_id_of_its_location() {
        let plain: Bf = crate::scrubs_b::flow::tests::sample();
        let sale: Sale = Sale { label: label("DMC Deku Scrub"), names: Vec::new(), price: None, events: vec![(155, "Event293".to_string())] };
        let out: Bf = Bf::parse(&edit_flow(&plain.write().unwrap(), &[sale]).unwrap()).unwrap();
        let c: &Cont = out.flows[0].events[155].kind.params().unwrap();
        assert_eq!(c.get(SAYS), Some(&Val::Str(msg_id("DMC Deku Scrub"))));
        assert_eq!(c.get(SAYS), Some(&Val::Str("EventFlowMsg/Enemy_Event:OOTRR_Scrub_DMCDekuScrub".to_string())));
    }

    use std::collections::{BTreeMap as BM, BTreeSet as BS};

    use crate::scrubs_b::Job;
    use crate::settings::Value;

    const MENU: [(&str, &str); 5] = [
        ("Jabu Jabus Belly Deku Scrub", "Hover Boots"),
        ("Dodongos Cavern Business Scrub", "Progressive Hookshot"),
        ("Bottom of the Well Business Scrub", "Rupees (5)"),
        ("LW Theater Business Scrub Potion", "Piece of Heart"),
        ("Shadow Temple Business Scrub", "Deku Shield"),
    ];

    const SINGLE: [(&str, &str); 3] = [("DMC Deku Scrub", "Hover Boots"), ("LW Deku Scrub Near Bridge", "Rupees (5)"), ("LW Deku Scrub Grotto Front", "Progressive Hookshot")];

    pub(crate) fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(Romfs::open(&p).unwrap())
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn seed_of(m: &[(&str, &str)]) -> SeedFile {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(crate::scrubs_a::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        let p: BM<String, String> = m.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        SeedFile::new("t", &s, &d.scan.game, p).unwrap()
    }

    fn msg_of(arc: &[u8]) -> (Msbt, Option<Msbt>) {
        let es: Vec<sarc::Entry> = sarc::parse(arc).unwrap();
        let m: Msbt = msbt::parse(&sarc::get(&es, MSG_FILE).unwrap().data).unwrap();
        let n: Option<Msbt> = sarc::get(&es, NAMES).map(|e| msbt::parse(&e.data).unwrap());
        (m, n)
    }

    fn built(rf: &mut Romfs, outs: &[Out], l: &str) -> Vec<u8> {
        let o: &Out = outs.iter().find(|o| o.path == l).unwrap_or_else(|| panic!("{l} was not written"));
        rf.zs.decompress(&o.z).unwrap()
    }

    fn added(old: &Msbt, new: &Msbt) -> BS<String> {
        let had: BS<String> = old.names().into_iter().map(|(k, _)| k.to_string()).collect();
        new.names().into_iter().map(|(k, _)| k.to_string()).filter(|k| !had.contains(k)).collect()
    }

    fn kept(old: &Msbt, new: &Msbt, l: &str) {
        for (k, _) in old.names() {
            assert_eq!(new.text(k).unwrap(), old.text(k).unwrap(), "{l} {k}");
        }
    }

    fn mystery(english: bool) -> Vec<Tok> {
        msbt::from_markup(if english { MYSTERY } else { MYSTERY_OTHER }).unwrap()
    }

    const LABELS: [(&str, &str); 13] = [
        ("Hover Boots", "Armor_Adult_HoverBoot_Name"),
        ("Progressive Hookshot", "Item_Hookshot_Name"),
        ("Rupees (5)", "Obj_Rupee_Blue_Name"),
        ("Rupees (20)", "Obj_Rupee_Red_Name"),
        ("Piece of Heart", "Obj_Heart_Piece_Name"),
        ("Lens of Truth", "Armor_GlassTruth_Name"),
        ("Iron Boots", "Armor_Adult_HeavyBoot_Name"),
        ("Boomerang", "Item_Boomerang_Name"),
        ("Deku Shield", "Weapon_Shield_Deku_Name"),
        ("Kokiri Sword", "Weapon_Sword_Kokiri_Name"),
        ("Hylian Shield", "Weapon_Shield_Hylian_Name"),
        ("Goron Tunic", "Armor_Adult_Goron_Name"),
        ("Progressive Strength Upgrade", "Armor_Child_Gauntlet_Goron_Name"),
    ];

    fn named(names: &Option<Msbt>, item: &str) -> Option<Vec<Tok>> {
        let k: &str = LABELS.iter().find(|(i, _)| *i == item)?.1;
        names.as_ref()?.text(k).ok().filter(|t| !t.is_empty())
    }

    #[test]
    fn menu_jobs_without_hint_text_get_one_mystery_item_line_each_in_every_language() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&MENU);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), MENU.len());
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, false, &j, &mut outs).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!langs.is_empty());
        assert_eq!(outs.len(), langs.len());
        let want: BS<String> = j.iter().map(|x| label(&x.scrub.location)).collect();
        assert!(want.contains("OOTRR_Scrub_JabuJabusBellyDekuScrub"));
        let mut en: usize = 0;
        for l in &langs {
            let english: bool = is_english(l);
            let (old, _): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(l).unwrap());
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, l));
            let got: BS<String> = added(&old, &new);
            assert_eq!(got, want, "{l}");
            assert!(got.iter().all(|k| !k.starts_with(MSG_ID)), "{l}");
            kept(&old, &new, l);
            for x in &j {
                let t: Vec<Tok> = new.text(&label(&x.scrub.location)).unwrap();
                assert_eq!(t, compose(&mystery(english), english).unwrap(), "{l} {}", x.scrub.location);
                if english {
                    en += 1;
                    let s: String = msbt::to_markup(&t);
                    assert!(s.contains("I've got a ") && s.contains("Mystery Item") && s.contains(" for you! It's") && s.contains(PRICE_TAG) && s.contains(" rupees") && s.contains("Wanna buy it?"), "{s}");
                } else {
                    assert!(msbt::to_markup(&t).contains(MYSTERY_OTHER), "{l}");
                }
            }
        }
        assert!(en > 0);
    }

    #[test]
    fn menu_jobs_with_hint_text_name_the_item_or_fall_back_to_mystery_item() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&MENU);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), MENU.len());
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, true, &j, &mut outs).unwrap();
        let mut hits: usize = 0;
        for l in crate::hints::languages(&rf).unwrap() {
            let english: bool = is_english(&l);
            let (old, names): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(&l).unwrap());
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, &l));
            kept(&old, &new, &l);
            for x in &j {
                let n: Option<Vec<Tok>> = named(&names, &x.item);
                if english && n.is_some() {
                    hits += 1;
                }
                let want: Vec<Tok> = compose(n.as_deref().unwrap_or(&mystery(english)), english).unwrap();
                assert_eq!(new.text(&label(&x.scrub.location)).unwrap(), want, "{l} {} {}", x.scrub.location, x.item);
            }
            if english {
                let hook: Vec<Tok> = names.as_ref().unwrap().text("Item_Hookshot_Name").unwrap();
                let t: Vec<Tok> = new.text(&label("Dodongos Cavern Business Scrub")).unwrap();
                assert_eq!(t, compose(&hook, true).unwrap(), "{l}");
                let hover: Vec<Tok> = names.as_ref().unwrap().text("Armor_Adult_HoverBoot_Name").unwrap();
                let t: Vec<Tok> = new.text(&label("Jabu Jabus Belly Deku Scrub")).unwrap();
                assert_eq!(t, compose(&hover, true).unwrap(), "{l}");
                let shield: Vec<Tok> = names.as_ref().unwrap().text("Weapon_Shield_Deku_Name").unwrap();
                let t: Vec<Tok> = new.text(&label("Shadow Temple Business Scrub")).unwrap();
                assert_eq!(t, compose(&shield, true).unwrap(), "{l}");
            }
        }
        let ens: usize = crate::hints::languages(&rf).unwrap().iter().filter(|l| is_english(l)).count();
        assert!(ens > 0);
        assert_eq!(hits, 5 * ens);
    }

    #[test]
    fn every_menu_row_passes_a_sale_msg_that_the_text_stage_wrote() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&MENU);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        let mut files: Vec<StagedFile> = Vec::new();
        crate::scrubs_b::stage_flow(&mut rf, &j, &mut files).unwrap();
        assert_eq!(files.len(), 1);
        let f: crate::bfevfl::Flow = Bf::parse(&rf.zs.decompress(&files[0].z).unwrap()).unwrap().flows.remove(0);
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, false, &j, &mut outs).unwrap();
        for l in crate::hints::languages(&rf).unwrap() {
            let (old, _): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(&l).unwrap());
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, &l));
            let wrote: BS<String> = added(&old, &new);
            for x in &j {
                let en: &crate::bfevfl::Entry = f.entries.iter().find(|e| e.name == x.sale.entry).unwrap();
                let c: &Cont = f.events[usize::from(en.subs[0])].kind.params().unwrap();
                let Some(Val::Str(m)) = c.get("SaleMsg") else { panic!("{} passes no SaleMsg string", x.sale.entry) };
                let lab: &str = m.strip_prefix(&format!("{MSG_ID}:")).unwrap_or_else(|| panic!("{m}"));
                assert!(wrote.contains(lab), "{l} {m} names no line the text stage wrote");
            }
        }
    }

    #[test]
    fn a_menu_scrub_with_its_vanilla_item_gets_no_line() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&[("LW Deku Scrub Grotto Rear", "Deku Seeds (30)"), ("Jabu Jabus Belly Deku Scrub", "Hover Boots")]);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), 1);
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, true, &j, &mut outs).unwrap();
        for l in crate::hints::languages(&rf).unwrap() {
            let (old, _): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(&l).unwrap());
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, &l));
            let got: BS<String> = added(&old, &new);
            assert_eq!(got, BS::from(["OOTRR_Scrub_JabuJabusBellyDekuScrub".to_string()]), "{l}");
        }
    }

    #[test]
    fn no_single_sale_and_no_menu_job_writes_nothing() {
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&[("LW Deku Scrub Grotto Rear", "Deku Seeds (30)"), ("Jabu Jabus Belly Deku Scrub", "Deku Nuts (5)")]);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert!(j.is_empty());
        let mut rf: Romfs = Romfs::bare(std::path::Path::new("."));
        for hint in [false, true] {
            let mut outs: Vec<Out> = Vec::new();
            stage_text(&mut rf, &d, &sf, hint, &j, &mut outs).unwrap();
            assert!(outs.is_empty(), "{hint}");
        }
    }

    #[test]
    fn single_sale_scrubs_alone_keep_their_lines_byte_for_byte() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&SINGLE);
        assert!(crate::scrubs_b::jobs(&d, &sf).unwrap().is_empty());
        let en: String = crate::hints::languages(&rf).unwrap().into_iter().find(|l| is_english(l)).unwrap();
        let (_, en_names): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(&en).unwrap());
        assert!(SINGLE.iter().all(|(_, i)| named(&en_names, i).is_some()));
        for hint in [false, true] {
            let mut outs: Vec<Out> = Vec::new();
            stage_text(&mut rf, &d, &sf, hint, &[], &mut outs).unwrap();
            let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
            assert_eq!(outs.len(), langs.len());
            for l in &langs {
                let english: bool = is_english(l);
                let raw: Vec<u8> = rf.read_zs(l).unwrap();
                let mut es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
                let (mut m, names): (Msbt, Option<Msbt>) = msg_of(&raw);
                for (loc, item) in &sf.placements {
                    let n: Option<Vec<Tok>> = if hint { named(&names, item) } else { None };
                    m.put_tokens(&label(loc), &compose(n.as_deref().unwrap_or(&mystery(english)), english).unwrap()).unwrap();
                }
                sarc::set(&mut es, MSG_FILE, m.write().unwrap());
                let want: Vec<u8> = sarc::write(&es).unwrap();
                assert!(built(&mut rf, &outs, l) == want, "{l} hint {hint}");
                let (new, _): (Msbt, Option<Msbt>) = msg_of(&want);
                let (old, _): (Msbt, Option<Msbt>) = msg_of(&raw);
                assert_eq!(added(&old, &new), SINGLE.iter().map(|(k, _)| label(k)).collect::<BS<String>>(), "{l}");
            }
        }
    }

    const GEAR: [(&str, &str); 6] = [
        ("Jabu Jabus Belly Deku Scrub", "Rupees (5)"),
        ("Dodongos Cavern Business Scrub", "Rupees (20)"),
        ("Bottom of the Well Business Scrub", "Hover Boots"),
        ("LW Theater Business Scrub Potion", "Lens of Truth"),
        ("Shadow Temple Business Scrub", "Boomerang"),
        ("HF Grotto South of LLR Wall Business Scrub Seeds", "Iron Boots"),
    ];

    const KEPT: [(&str, &str); 3] = [("DMC Deku Scrub", "Progressive Hookshot"), ("LW Deku Scrub Near Bridge", "Boomerang"), ("LW Deku Scrub Grotto Front", "Piece of Heart")];

    #[test]
    fn names_offer_the_blue_rupee_the_sale_hands_out_for_five_rupees() {
        let d: Data = Data::load().unwrap();
        let n: Vec<String> = names(&d, "HF Grotto South of LLR Wall Business Scrub Seeds", "Rupees (5)");
        assert_eq!(n.first().map(String::as_str), Some("TBox_Rupee_Blue_Name"), "{n:?}");
        assert!(n.contains(&"Obj_Rupee_Blue_Name".to_string()), "{n:?}");
    }

    #[test]
    fn names_offer_the_worn_label_of_gear_after_the_item_label() {
        let d: Data = Data::load().unwrap();
        for (item, own, worn) in [("Hover Boots", "Item_HoverBoot_Name", "Armor_Adult_HoverBoot_Name"), ("Lens of Truth", "Item_GlassTruth_Name", "Armor_GlassTruth_Name"), ("Iron Boots", "Item_HeavyBoot_Name", "Armor_Adult_HeavyBoot_Name")] {
            let n: Vec<String> = names(&d, "Jabu Jabus Belly Deku Scrub", item);
            assert_eq!(n.first().map(String::as_str), Some(own), "{item} {n:?}");
            assert!(n.contains(&worn.to_string()), "{item} {n:?}");
        }
    }

    #[test]
    fn names_list_each_label_once_with_the_item_label_first() {
        let d: Data = Data::load().unwrap();
        for loc in ["Jabu Jabus Belly Deku Scrub", "DMC Deku Scrub"] {
            let n: Vec<String> = names(&d, loc, "Boomerang");
            assert_eq!(n.first().map(String::as_str), Some("Item_Boomerang_Name"), "{loc} {n:?}");
            let u: BS<String> = n.iter().cloned().collect();
            assert_eq!(u.len(), n.len(), "{loc} {n:?}");
        }
    }

    fn named_in_english(m: &[(&str, &str)]) {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(m);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), m.len());
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, true, &j, &mut outs).unwrap();
        let en: String = crate::hints::languages(&rf).unwrap().into_iter().find(|l| is_english(l)).unwrap();
        let (old, names): (Msbt, Option<Msbt>) = msg_of(&rf.read_zs(&en).unwrap());
        let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, &en));
        kept(&old, &new, &en);
        for (loc, item) in m {
            let k: &str = LABELS.iter().find(|(i, _)| i == item).unwrap().1;
            let t: Vec<Tok> = names.as_ref().unwrap().text(k).unwrap();
            assert!(!t.is_empty(), "{k}");
            let got: Vec<Tok> = new.text(&label(loc)).unwrap();
            assert_eq!(got, compose(&t, true).unwrap(), "{loc} {item}");
            assert!(!msbt::to_markup(&got).contains(MYSTERY), "{loc} {item}");
        }
    }

    #[test]
    fn menu_jobs_with_hint_text_name_rupees_and_gear_by_the_game_label() {
        named_in_english(&GEAR);
    }

    #[test]
    fn menu_jobs_with_hint_text_name_swords_shields_tunics_and_strength_by_the_actor_name_ref() {
        named_in_english(&[
            ("Jabu Jabus Belly Deku Scrub", "Deku Shield"),
            ("Dodongos Cavern Business Scrub", "Kokiri Sword"),
            ("Bottom of the Well Business Scrub", "Hylian Shield"),
            ("LW Theater Business Scrub Potion", "Goron Tunic"),
            ("Shadow Temple Business Scrub", "Progressive Strength Upgrade"),
        ]);
    }

    #[test]
    fn menu_jobs_holding_rupees_and_gear_say_mystery_item_without_hint_text() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&GEAR);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), GEAR.len());
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, false, &j, &mut outs).unwrap();
        for l in crate::hints::languages(&rf).unwrap() {
            let english: bool = is_english(&l);
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, &l));
            for (loc, item) in GEAR {
                assert_eq!(new.text(&label(loc)).unwrap(), compose(&mystery(english), english).unwrap(), "{l} {loc} {item}");
            }
        }
    }

    #[test]
    fn a_menu_job_whose_item_has_no_label_says_mystery_item_with_hint_text() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&[("Jabu Jabus Belly Deku Scrub", "Bombchu Bag")]);
        let j: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert_eq!(j.len(), 1);
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, true, &j, &mut outs).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(langs.iter().any(|l| is_english(l)));
        for l in &langs {
            let english: bool = is_english(l);
            let (new, _): (Msbt, Option<Msbt>) = msg_of(&built(&mut rf, &outs, l));
            let t: Vec<Tok> = new.text(&label("Jabu Jabus Belly Deku Scrub")).unwrap();
            assert_eq!(t, compose(&mystery(english), english).unwrap(), "{l}");
        }
    }

    #[test]
    fn single_sales_whose_item_had_a_name_keep_the_text_they_had_with_hint_text() {
        let Some(mut rf) = game() else { return };
        let d: Data = Data::load().unwrap();
        let sf: SeedFile = seed_of(&KEPT);
        assert!(crate::scrubs_b::jobs(&d, &sf).unwrap().is_empty());
        let mut outs: Vec<Out> = Vec::new();
        stage_text(&mut rf, &d, &sf, true, &[], &mut outs).unwrap();
        let mut en: usize = 0;
        for l in crate::hints::languages(&rf).unwrap() {
            let english: bool = is_english(&l);
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let mut es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
            let (mut m, names): (Msbt, Option<Msbt>) = msg_of(&raw);
            for (loc, item) in &sf.placements {
                let a: String = d.item(item).unwrap().actor.clone().unwrap();
                let n: Option<Vec<Tok>> = names.as_ref().and_then(|x| x.text(&format!("{a}_Name")).ok()).filter(|t| !t.is_empty());
                en += usize::from(english && n.is_some());
                m.put_tokens(&label(loc), &compose(n.as_deref().unwrap_or(&mystery(english)), english).unwrap()).unwrap();
            }
            sarc::set(&mut es, MSG_FILE, m.write().unwrap());
            let want: Vec<u8> = sarc::write(&es).unwrap();
            assert!(built(&mut rf, &outs, &l) == want, "{l}");
        }
        let ens: usize = crate::hints::languages(&rf).unwrap().iter().filter(|l| is_english(l)).count();
        assert!(ens > 0);
        assert_eq!(en, KEPT.len() * ens);
    }

    use crate::wallet_prices::Weights;

    const PRICED: [&str; 6] = ["DMC Deku Scrub", "LW Deku Scrub Near Bridge", "LW Deku Scrub Grotto Front", "HF Paradox Deku Scrub Grotto", "GC Medigoron", "DMT Great Fairy Reward"];
    const CHEAP: [i32; 24] = [55, 35, 60, 40, 45, 15, 60, 15, 80, 20, 0, 35, 30, 60, 15, 15, 15, 85, 20, 40, 25, 40, 40, 0];
    const EVEN: Weights = Weights { w: [25, 25, 25, 25], affordable: false };

    fn roll(seed: &str, loc: &str, k: &str) -> u64 {
        u64::from(crate::murmur::murmur3_32(format!("{seed}|{loc}|{k}").as_bytes(), 0x5c2b))
    }

    #[test]
    fn wallet_prices_are_steps_of_5_up_to_995_cover_every_wallet_and_repeat_for_the_same_seed() {
        let mut seen: [bool; 4] = [false; 4];
        for n in 0..200 {
            let s: String = format!("seed {n}");
            for l in PRICED {
                let p: i32 = price(Mode::Wallet(EVEN), &s, l).unwrap_or_else(|| panic!("{s} {l} has no wallet price"));
                assert!((0..=995).contains(&p) && p % 5 == 0, "{s} {l}: {p}");
                assert_eq!(price(Mode::Wallet(EVEN), &s, l), Some(p), "{s} {l}");
                assert_eq!(p, crate::wallet_prices::price(&EVEN, None, roll(&s, l, "wt"), roll(&s, l, "wp")), "{s} {l}");
                let t: usize = match p {
                    0 => 0,
                    5..=200 => 1,
                    205..=500 => 2,
                    _ => 3,
                };
                seen[t] = true;
            }
        }
        assert_eq!(seen, [true; 4]);
    }

    #[test]
    fn vanilla_cheap_and_fixed_prices_are_the_base_branch_ones() {
        let mut got: Vec<Option<i32>> = Vec::new();
        for s in ["seed 0", "seed 1", "seed 7", "wallet"] {
            for l in PRICED {
                assert_eq!(price(Mode::Vanilla, s, l), None, "{s} {l}");
                assert_eq!(price(Mode::Fixed(25), s, l), Some(25), "{s} {l}");
                got.push(price(Mode::Cheap, s, l));
            }
        }
        let want: Vec<Option<i32>> = CHEAP.iter().map(|x| Some(*x)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn wallet_reads_as_wallet_mode_with_the_scrub_weights() {
        let mut s: Settings = Settings::default();
        crate::wallet_prices::tests::wallet_on(&mut s, &["scrub"], [10, 20, 30, 40]);
        s.set("scrub_wallet_affordable", Value::Bool(true)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), Mode::Wallet(Weights { w: [10, 20, 30, 40], affordable: true }));
        assert!(bad.is_empty(), "{bad:?}");
    }

    fn mix(n: usize) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::open_world::BEANS, Value::Bool(true)).unwrap();
        let (a, b): (bool, bool) = [(false, false), (true, false), (true, true)][(n / 2) % 3];
        s.set(crate::scrubs_a::SETTING, Value::Bool(a)).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(b)).unwrap();
        s.set(crate::flow_extra::MERCHANTS_SETTING, Value::s(["off", "no_beans", "all"][(n / 6) % 3])).unwrap();
        crate::wallet_prices::tests::wallet_on(&mut s, &["scrub", "merchant"], crate::wallet_prices::DEFAULT.w);
        s.set("shuffle_rewards", Value::s(if n % 2 == 0 { "off" } else { "supported" })).unwrap();
        s
    }

    fn written(from: usize) {
        use crate::open_world::skips::BEAN_SALESMAN;
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: Data = Data::load().unwrap();
        for n in from..from + 5 {
            let s: Settings = mix(n);
            let t: String = format!("written {n}");
            let g: Generated = generate_data(&d, &s, &t, &GenOpts::default()).unwrap_or_else(|e| panic!("{n}: {e}"));
            let sf: &SeedFile = &g.seed_file;
            let p: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
            let pr: Vec<(String, i32)> = crate::wallet_prices::priced(&d, &p, &t);
            crate::wallet_prices::check(&d, sf, &pr).unwrap_or_else(|e| panic!("{n}: {e}"));
            let fairies: Vec<&str> = crate::fairy_prices::FOUNTAINS.iter().map(|f| f.loc).collect();
            let got: BM<String, i32> = pr.iter().filter(|(x, _)| !fairies.contains(&x.as_str())).map(|(x, v)| (label(x), *v)).collect();
            let mut want: BM<String, i32> = BM::new();
            for x in sales(&d, sf, p.rewards.scrub_prices) {
                if let Some(v) = x.price {
                    want.insert(x.label, v);
                }
            }
            if p.rewards.on {
                assert!(want.contains_key(&label("HF Paradox Deku Scrub Grotto")), "{n}: the field grotto scrub has no written price");
            }
            let m: Mode = p.rewards.merchant_prices;
            if let Some(v) = price(m, &sf.seed, "GC Medigoron").filter(|_| p.rewards.medigoron) {
                want.insert(label("GC Medigoron"), v);
            }
            if let Some(v) = price(m, &sf.seed, BEAN_SALESMAN).filter(|_| p.rewards.bean_sale && m != Mode::Vanilla) {
                want.insert(label(BEAN_SALESMAN), v);
            }
            if p.rewards.medigoron {
                assert!(want.contains_key(&label("GC Medigoron")), "{n}: Medigoron has no written price");
            }
            assert_eq!(got, want, "{n}");
        }
    }

    parts!(
        written,
        wallet_scrub_and_merchant_prices_of_seeds_0_to_4_are_the_ones_the_stages_write = 0,
        wallet_scrub_and_merchant_prices_of_seeds_5_to_9_are_the_ones_the_stages_write = 5,
        wallet_scrub_and_merchant_prices_of_seeds_10_to_14_are_the_ones_the_stages_write = 10,
        wallet_scrub_and_merchant_prices_of_seeds_15_to_19_are_the_ones_the_stages_write = 15,
    );

    fn flow_in(rf: &mut Romfs, out: &std::path::Path, path: &str) -> crate::bfevfl::Flow {
        let fp: std::path::PathBuf = path.split('/').fold(out.to_path_buf(), |a, x| a.join(x));
        let raw: Vec<u8> = std::fs::read(&fp).unwrap_or_else(|e| panic!("{path} was not written: {e}"));
        Bf::parse(&rf.zs.decompress(&raw).unwrap()).unwrap().flows.remove(0)
    }

    fn ints(f: &crate::bfevfl::Flow, name: &str, key: &str) -> Vec<i32> {
        let i: usize = f.events.iter().position(|e| e.name == name).unwrap_or_else(|| panic!("no event {name}"));
        let at: Vec<usize> = if f.events[i].kind.params().is_some_and(|c| c.get(key).is_some()) { vec![i] } else { wrapped_sales(f, i, key) };
        at.iter()
            .map(|j| match f.events[*j].kind.params().and_then(|c| c.get(key)) {
                Some(Val::Int(x)) => *x,
                v => panic!("{name} {key} is {v:?}"),
            })
            .collect()
    }

    fn said(f: &crate::bfevfl::Flow, msg: &str, says: &str, key: &str) -> Vec<Option<Val>> {
        let m: Val = Val::Str(msg.to_string());
        f.events.iter().filter_map(|e| e.kind.params()).filter(|c| c.get(says) == Some(&m)).map(|c| c.get(key).cloned()).collect()
    }

    #[test]
    fn a_wallet_mod_writes_each_priced_price_keeps_menu_prices_and_passes_flow_loads() {
        let Some(mut rf) = game() else { return };
        let r: std::path::PathBuf = ootrr_game::test_romfs::path();
        let d: Data = Data::load().unwrap();
        let mut s: Settings = crate::wallet_prices::tests::all_wallet(crate::wallet_prices::DEFAULT.w);
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        crate::wallet_prices::tests::wallet_on(&mut s, &["scrub"], [0, 0, 50, 50]);
        let t: &str = "wallet mod";
        let sf: SeedFile = crate::slice::generate::generate_data(&d, &s, t, &crate::slice::generate::GenOpts::default()).unwrap().seed_file;
        let p: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
        let pr: Vec<(String, i32)> = crate::wallet_prices::priced(&d, &p, t);
        let scrubs: Vec<&(String, i32)> = pr.iter().filter(|(n, _)| d.flow.by_name(n).is_some_and(|l| l.cat == CAT)).collect();
        assert!(scrubs.iter().any(|(_, x)| *x > 99), "{pr:?}");
        let load: std::path::PathBuf = std::env::temp_dir().join(format!("wpm_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let out: std::path::PathBuf = crate::slice::edit::build(&sf, &r, &load, "wp").unwrap().root.join("romfs");
        let f: crate::bfevfl::Flow = flow_in(&mut rf, &out, &path_of(FILE));
        for (n, x) in &scrubs {
            let mut got: Vec<Option<Val>> = said(&f, &msg_id(n), SAYS, PRICE);
            got.extend(said(&f, &msg_id(n), "SaleMsg", "SalePrice"));
            assert!(!got.is_empty(), "{n} has no sale in the built flow");
            assert!(got.iter().all(|v| *v == Some(Val::Int(*x))), "{n} at {x}: {got:?}");
        }
        let jobs: Vec<Job> = crate::scrubs_b::jobs(&d, &sf).unwrap();
        assert!(!jobs.is_empty());
        for j in &jobs {
            let got: Vec<Option<Val>> = said(&f, &msg_id(&j.scrub.location), "SaleMsg", "SalePrice");
            assert!(!got.is_empty(), "{} has no row in the built flow", j.scrub.location);
            assert!(got.iter().all(|v| *v == Some(Val::Int(j.scrub.price))), "{} keeps {}: {got:?}", j.scrub.location, j.scrub.price);
        }
        let at = |name: &str| -> i32 { pr.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("{name} is not priced")).1 };
        let medi: crate::bfevfl::Flow = flow_in(&mut rf, &out, &path_of("Npc_Goron_Medigoron_Adult.bfevfl"));
        let mp: i32 = at("GC Medigoron");
        assert!(ints(&medi, "Event11", "Price").iter().all(|v| *v == mp) && !ints(&medi, "Event11", "Price").is_empty(), "Medigoron at {mp}");
        assert!(ints(&medi, "Event29", "Value").iter().all(|v| *v == mp) && !ints(&medi, "Event29", "Value").is_empty(), "Medigoron at {mp}");
        let bean: crate::bfevfl::Flow = flow_in(&mut rf, &out, crate::open_world::skips::BEAN_FILE);
        let bp: i32 = at(crate::open_world::skips::BEAN_SALESMAN);
        for (ev, key) in crate::open_world::skips::BEAN_SALES {
            let v: Vec<i32> = ints(&bean, ev, key);
            assert!(!v.is_empty() && v.iter().all(|x| *x == bp), "bean {ev} at {bp}: {v:?}");
        }
        for fo in &crate::fairy_prices::FOUNTAINS {
            let fp: i32 = at(fo.loc);
            let ff: crate::bfevfl::Flow = flow_in(&mut rf, &out, &format!("Event/EventFlow/{}.bfevfl.zs", fo.flow));
            assert_eq!(ints(&ff, fo.check, "Value"), vec![fp], "{}", fo.loc);
            assert_eq!(ints(&ff, fo.pay, "Value"), vec![-fp], "{}", fo.loc);
        }
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out).unwrap().is_none(), "flow-loads failed on the wallet build");
        let _ = std::fs::remove_dir_all(&load);
    }
}
