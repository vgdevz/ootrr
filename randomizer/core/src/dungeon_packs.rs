
use crate::bfevfl::idx16;
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path;

use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind as Ev, Val};
use crate::dungeon_credit::{action_slot, flag, set_bool, DUNGEONS, HOLDER, SET};
use crate::dungeon_grant::struct_of;
use crate::dungeon_text::{compose, is_english, name as text_of, place_label, NAMES, PLACES};
use crate::error::{Error as E, Res};
use crate::hints::languages;
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::{Data, Item};
use crate::slice::key_spots::Pick;
use crate::staging::Out;

pub const GETS: [(&str, usize, &str); 2] = [("Dm_SY_Get", 7, "Event35"), ("Dm_SY_Get_WithoutPlayer", 0, "Event0")];
pub const PICKED: &str = "UI_MessageTargetActorName";
pub const ON_SALE: &str = "Shop_SelectItemName";
pub const SHOP_FLOW: &str = "Event/EventFlow/DisplayShop.bfevfl.zs";
pub const SHOP_GRANTS: usize = 3;
const SHOP_ACTOR: &str = "Npc_EventStarter";
const SHOP_GRANT: &str = "EventTriggerGetItemAtShop";
const ASK: &str = "EventQueryIsGameDataString64";
const ADD_INT: &str = "EventTriggerAddOrSubGameDataInt";
const PREFIX: &str = "OOTRRDungeonPack";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Small,
    Boss,
    Map,
    Compass,
    Soul,
    Tcg,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Small, Kind::Boss, Kind::Map, Kind::Compass];

    pub fn of(kind: &str) -> Option<Kind> {
        match kind {
            "SmallKey" => Some(Kind::Small),
            "BossKey" | "GanonBossKey" => Some(Kind::Boss),
            "Map" => Some(Kind::Map),
            "Compass" => Some(Kind::Compass),
            crate::boss_souls::KIND | crate::enemy_souls::KIND => Some(Kind::Soul),
            crate::slice::tcg_keys::KEY_KIND | crate::slice::tcg_keys::RING_KIND => Some(Kind::Tcg),
            _ => None,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Kind::Small => "SmallKey",
            Kind::Boss => "BossKey",
            Kind::Map => "Map",
            Kind::Compass => "Compass",
            Kind::Soul => "Soul",
            Kind::Tcg => "TCGKey",
        }
    }

    pub fn vanilla(self) -> &'static str {
        match self {
            Kind::Small | Kind::Tcg => "Item_Dungeon_SmallKey",
            Kind::Boss => "Item_Dungeon_BossKey",
            Kind::Map => "Item_Dungeon_Map",
            Kind::Compass | Kind::Soul => "Item_Dungeon_Compass",
        }
    }

    pub fn template(self) -> &'static str {
        match self {
            Kind::Map => Kind::Compass.vanilla(),
            k => k.vanilla(),
        }
    }

    pub fn look(self) -> Option<&'static str> {
        match self {
            Kind::Map => Some(Kind::Map.vanilla()),
            Kind::Soul => Some(crate::soul_model::TOKEN),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pack {
    pub kind: Kind,
    pub dungeon: &'static str,
}

impl Pack {
    pub fn name(&self) -> String {
        format!("Obj_{}_{}", self.kind.tag(), self.dungeon)
    }

    pub fn pick(&self) -> Pick {
        let mut args: Vec<String> = vec!["--name".to_string(), self.name(), "--own".to_string()];
        if let Some(m) = self.kind.look() {
            args.push("--model-from".to_string());
            args.push(m.to_string());
        }
        Pick { content: self.kind.template().to_string(), pack: self.name(), args }
    }
}

pub fn of(d: &Data, item: &str) -> Option<Pack> {
    of_item(d.item(item)?)
}

pub fn of_item(i: &Item) -> Option<Pack> {
    let kind: Kind = Kind::of(&i.kind)?;
    let dungeon: &'static str = match kind {
        Kind::Soul => crate::boss_souls::of_item(&i.name)?.tag,
        Kind::Tcg => crate::slice::tcg_keys::PACK_TAG,
        _ => i.dungeon.as_deref().and_then(struct_of)?,
    };
    Some(Pack { kind, dungeon })
}

pub fn by_name(name: &str) -> Option<Pack> {
    let rest: &str = name.strip_prefix("Obj_")?;
    if let Some(t) = rest.strip_prefix(Kind::Soul.tag()).and_then(|r| r.strip_prefix('_')) {
        return crate::boss_souls::of_tag(t).map(|b| Pack { kind: Kind::Soul, dungeon: b.tag });
    }
    if rest.strip_prefix(Kind::Tcg.tag()).and_then(|r| r.strip_prefix('_')) == Some(crate::slice::tcg_keys::PACK_TAG) {
        return Some(Pack { kind: Kind::Tcg, dungeon: crate::slice::tcg_keys::PACK_TAG });
    }
    Kind::ALL.iter().find_map(|k| {
        let d: &str = rest.strip_prefix(k.tag())?.strip_prefix('_')?;
        DUNGEONS.iter().find(|x| **x == d).map(|x| Pack { kind: *k, dungeon: x })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Ground,
    Holder,
    Shelf,
}

pub fn spot(d: &Data, loc: &str) -> Option<Spot> {
    if crate::shops::data::is_loc(loc) {
        Some(Spot::Shelf)
    } else if crate::slice::skulls::is_skull(d, loc) {
        None
    } else if crate::pot_slice::targets::is_loc(d, loc) {
        Some(Spot::Holder)
    } else if d.cat.by_name(loc).is_some_and(crate::slice::pickups::on_ground) {
        Some(Spot::Ground)
    } else {
        None
    }
}

pub fn stays(d: &Data, loc: &str, item: &str) -> bool {
    d.vanilla_of(loc) == Some(item) && !d.cat.by_name(loc).is_some_and(crate::slice::pickups::is_key_spot)
}

pub fn placed(d: &Data, seed: &SeedFile) -> BS<Pack> {
    seed.placements
        .iter()
        .filter(|(loc, item)| !stays(d, loc, item) && spot(d, loc).is_some())
        .filter_map(|(_, item)| of(d, item))
        .collect()
}

pub fn picked_up(d: &Data, seed: &SeedFile) -> BS<Pack> {
    seed.placements
        .iter()
        .filter(|(loc, item)| !stays(d, loc, item) && matches!(spot(d, loc), Some(Spot::Ground | Spot::Holder)))
        .filter_map(|(_, item)| of(d, item))
        .collect()
}

pub fn credits(d: &Data, seed: &SeedFile) -> BM<String, Pack> {
    let mut out: BM<String, Pack> = picked_up(d, seed).into_iter().map(|p| (p.name(), p)).collect();
    for c in crate::dungeon_credit::gets::key_credits(d, seed) {
        if let Some(p) = c.pack {
            for n in c.names {
                out.insert(n, p);
            }
        }
    }
    out
}

pub fn handed(d: &Data, loc: &str, item: &str) -> bool {
    !stays(d, loc, item) && spot(d, loc).is_some() && of(d, item).is_some()
}

fn push(f: &mut Flow, kind: Ev) -> Res<u16> {
    let i: u16 = idx16(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

pub fn credit(f: &mut Flow, p: Pack, end: u16) -> Res<u16> {
    let (a, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let d: &str = p.dungeon;
    match p.kind {
        Kind::Small => {
            let (_, add): (u16, u16) = action_slot(f, HOLDER, ADD_INT)?;
            let once: u16 = push(f, Ev::Action { next: end, actor: a, act: set, params: Some(set_bool(flag(d, "IsGetSmallKeyOnce"))) })?;
            let total: u16 = push(f, Ev::Action { next: once, actor: a, act: add, params: Some(crate::dungeon_credit::add_keys(d, "SmallKeyTotalNum")) })?;
            push(f, Ev::Action { next: total, actor: a, act: add, params: Some(crate::dungeon_credit::add_keys(d, "SmallKeyNum")) })
        }
        Kind::Tcg => crate::slice::tcg_keys::doors(f, end),
        Kind::Soul => {
            let b: &crate::boss_souls::Boss = crate::boss_souls::of_tag(d).ok_or_else(|| E::Msg(format!("dungeon packs: {d} is not a boss soul")))?;
            push(f, Ev::Action { next: end, actor: a, act: set, params: Some(set_bool(b.flag.to_string())) })
        }
        k => {
            let g: crate::dungeon_grant::Kind = match k {
                Kind::Boss => crate::dungeon_grant::Kind::Boss,
                Kind::Map => crate::dungeon_grant::Kind::Map,
                _ => crate::dungeon_grant::Kind::Compass,
            };
            push(f, Ev::Action { next: end, actor: a, act: set, params: Some(set_bool(flag(d, g.member()))) })
        }
    }
}

fn ask(f: &mut Flow, data: &str, value: &str, hit: u16, miss: u16) -> Res<u16> {
    let (a, q): (u16, u16) = crate::progressive::ensure(f, HOLDER, ASK)?;
    let c: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(data.to_string())), ("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Str(value.to_string()))] };
    push(f, Ev::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: hit }, Case { val: 1, ev: miss }], params: Some(c) })
}

pub fn named(packs: &BS<Pack>) -> BM<String, Pack> {
    packs.iter().map(|p| (p.name(), *p)).collect()
}

pub fn chain(f: &mut Flow, data: &str, packs: &BM<String, Pack>, then: u16) -> Res<u16> {
    let mut miss: u16 = then;
    for (n, p) in packs.iter().rev() {
        let hit: u16 = credit(f, *p, then)?;
        miss = ask(f, data, n, hit, miss)?;
    }
    Ok(miss)
}

fn next_of(k: &Ev) -> Option<u16> {
    match k {
        Ev::Action { next, .. } | Ev::Sub { next, .. } => Some(*next),
        _ => None,
    }
}

fn set_next(k: &mut Ev, to: u16) {
    if let Ev::Action { next, .. } | Ev::Sub { next, .. } = k {
        *next = to;
    }
}

fn hooked(f: &Flow) -> bool {
    f.events.iter().any(|e| e.name.starts_with(PREFIX))
}

pub fn patch_get(f: &mut Flow, i: usize, name: &str, packs: &BM<String, Pack>) -> Res<()> {
    let then: u16 = match f.events.get(i) {
        Some(e) if e.name == name => next_of(&e.kind).ok_or_else(|| E::Msg(format!("dungeon packs: {name} of {} is not an action", f.name)))?,
        _ => return Err(E::Msg(format!("dungeon packs: event {i} of {} is not the pouch add {name}, the game files differ", f.name))),
    };
    if packs.is_empty() || hooked(f) {
        return Ok(());
    }
    let first: u16 = chain(f, PICKED, packs, then)?;
    set_next(&mut f.events[i].kind, first);
    Ok(())
}

fn is_shop_grant(f: &Flow, e: &Event) -> bool {
    match &e.kind {
        Ev::Action { actor, act, .. } => f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == SHOP_ACTOR && a.actions.get(usize::from(*act)).is_some_and(|x| x == SHOP_GRANT)),
        _ => false,
    }
}

/// The shop flow's item grants, in event order.
pub fn shop_grants(f: &Flow) -> Vec<usize> {
    (0..f.events.len()).filter(|&i| is_shop_grant(f, &f.events[i])).collect()
}

pub fn patch_shop(f: &mut Flow, packs: &BS<Pack>) -> Res<()> {
    let grants: Vec<usize> = shop_grants(f);
    if grants.len() != SHOP_GRANTS {
        return Err(E::Msg(format!("dungeon packs: the shop flow grants {} times and not {SHOP_GRANTS}, the game files differ", grants.len())));
    }
    if packs.is_empty() || hooked(f) {
        return Ok(());
    }
    for g in grants {
        let then: u16 = next_of(&f.events[g].kind).ok_or(E::Format("dungeon packs: a shop grant has no next"))?;
        let first: u16 = chain(f, ON_SALE, &named(packs), then)?;
        set_next(&mut f.events[g].kind, first);
    }
    Ok(())
}

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| E::Msg(format!("dungeon packs: no {name} flow")))
}

pub fn shop_file(raw: &[u8], packs: &BS<Pack>) -> Res<Vec<u8>> {
    if packs.is_empty() {
        return Ok(raw.to_vec());
    }
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("dungeon packs: the shop flow file holds no flow"))?;
    patch_shop(f, packs)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &Path, packs: &BM<String, Pack>) -> Res<()> {
    if packs.is_empty() {
        return Ok(());
    }
    for (flow, i, name) in GETS {
        crate::story_skip::stage_late(rf, late, work, flow, |b| patch_get(flow_mut(b, flow)?, i, name, packs))?;
    }
    Ok(())
}

pub fn name_label(p: &Pack) -> String {
    format!("{}_Name", p.name())
}

fn lit(s: &str) -> Res<Vec<Tok>> {
    msbt::from_markup(s)
}

pub fn title(item: &[Tok], place: &[Tok]) -> Res<Vec<Tok>> {
    let mut out: Vec<Tok> = item.to_vec();
    out.extend(lit(" (")?);
    out.extend(place.iter().cloned());
    out.extend(lit(")")?);
    Ok(out)
}

fn msbt_of(es: &[sarc::Entry], name: &str) -> Res<Msbt> {
    let e: &sarc::Entry = sarc::get(es, name).ok_or_else(|| E::Msg(format!("the language archive has no {name}")))?;
    msbt::parse(&e.data)
}

pub fn text_file(raw: &[u8], packs: &BS<Pack>, english: bool) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let places: Msbt = msbt_of(&es, PLACES)?;
    let mut m: Msbt = msbt_of(&es, NAMES)?;
    for p in packs {
        put_texts(&mut m, &places, &p.name(), *p, english)?;
    }
    sarc::set(&mut es, NAMES, m.write()?);
    sarc::write(&es)
}

fn shelf_name(b: &crate::boss_souls::Boss, english: bool) -> String {
    if !english {
        return b.shown();
    }
    b.shown().split(' ').map(|w| if w == "Soul" { w.to_string() } else { format!("{{201.13}}{w}") }).collect::<Vec<String>>().join(" ")
}

fn soul_text(m: &mut Msbt, p: &Pack, own: &str, english: bool) -> Res<()> {
    let b: &crate::boss_souls::Boss = crate::boss_souls::of_tag(p.dungeon).ok_or_else(|| E::Msg(format!("dungeon packs: {} is not a boss soul", p.dungeon)))?;
    m.put_markup(&format!("{own}_Name"), &shelf_name(b, english))?;
    m.put_markup(&format!("{own}_GetMessage"), b.text)?;
    m.put_markup(&crate::shelf::text::caption(own), &shop_text(b))?;
    Ok(())
}

fn tcg_text(m: &mut Msbt, own: &str, english: bool) -> Res<()> {
    let (name, get): (Vec<Tok>, Vec<Tok>) = crate::slice::tcg_keys::key_texts(m, english, false)?;
    m.put_tokens(&format!("{own}_Name"), &name)?;
    m.put_tokens(&format!("{own}_GetMessage"), &get)?;
    Ok(())
}

pub fn shop_text(b: &crate::boss_souls::Boss) -> String {
    b.text.replacen("You found the soul of", "The soul of", 1).replacen(" can now be ", " can be ", 1)
}

pub fn put_texts(m: &mut Msbt, places: &Msbt, own: &str, p: Pack, english: bool) -> Res<()> {
    let v: &str = p.kind.vanilla();
    if p.kind == Kind::Soul {
        soul_text(m, &p, own, english)?;
    } else if p.kind == Kind::Tcg {
        tcg_text(m, own, english)?;
    } else {
        let plain: Vec<Tok> = text_of(m, &format!("{v}_Name"))?;
        let item: Vec<Tok> = if p.kind == Kind::Small { crate::dungeon_text::ring_item(&plain, crate::key_rings::amount(p.dungeon), english)? } else { plain };
        let place: Vec<Tok> = text_of(places, place_label(p.dungeon))?;
        m.put_tokens(&format!("{own}_Name"), &title(&item, &place)?)?;
        m.put_tokens(&format!("{own}_GetMessage"), &compose(p.dungeon, &item, &place, english, false)?)?;
    }
    let cap: Vec<u8> = m.raw(&format!("{v}_GetCaption")).map(|b| b.to_vec()).ok_or_else(|| E::Msg(format!("{v} has no get caption")))?;
    let label: String = format!("{own}_GetCaption");
    if m.raw(&label).is_none() {
        m.add_raw(&label, cap)?;
    }
    Ok(())
}

pub fn places_of(es: &[sarc::Entry]) -> Res<Msbt> {
    msbt_of(es, PLACES)
}

pub fn stage_text(rf: &mut Romfs, more: &mut Vec<Out>, packs: &BS<Pack>) -> Res<()> {
    if packs.is_empty() {
        return Ok(());
    }
    for l in languages(rf)? {
        let english: bool = is_english(&l);
        crate::dungeon_grant::merge(rf, more, &l, |raw: &[u8]| text_file(raw, packs, english))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::Actor;

    fn d() -> Data {
        Data::load().unwrap()
    }

    #[test]
    fn every_dungeon_item_has_a_pack_named_for_its_kind_and_dungeon() {
        let d: Data = d();
        let fire: Pack = of(&d, "Small Key (Fire Temple)").unwrap();
        assert_eq!(fire, Pack { kind: Kind::Small, dungeon: "FireTemple" });
        assert_eq!(fire.name(), "Obj_SmallKey_FireTemple");
        assert_eq!(of(&d, "Boss Key (Ganons Castle)").unwrap().name(), "Obj_BossKey_InsideGanonCastle");
        assert_eq!(of(&d, "Map (Deku Tree)").unwrap().name(), "Obj_Map_InsideTheDekuTree");
        assert_eq!(of(&d, "Compass (Ice Cavern)").unwrap().name(), "Obj_Compass_IceCavern");
        assert!(of(&d, "Progressive Hookshot").is_none());
        assert!(of(&d, "Small Key (Thieves Hideout)").is_none());
        let mut n: usize = 0;
        for i in &d.items {
            let Some(p) = of_item(i) else { continue };
            n += 1;
            assert_eq!(by_name(&p.name()), Some(p), "{}", i.name);
            assert!(crate::pickup_pack::is_actor_name(&p.name()), "{}", i.name);
        }
        assert!(n >= 30, "{n}");
        assert_eq!(by_name("Obj_SmallKey_Nowhere"), None);
        assert_eq!(by_name("Obj_Hookshot"), None);
    }

    #[test]
    fn the_pick_builds_its_own_identity_and_the_map_wears_the_map_model() {
        let p: Pick = Pack { kind: Kind::Map, dungeon: "FireTemple" }.pick();
        let (s, l) = p.spec().unwrap();
        assert_eq!(s.item, "Item_Dungeon_Compass");
        assert_eq!(s.name, "Obj_Map_FireTemple");
        assert!(l.own);
        assert_eq!(l.model.as_deref(), Some("Item_Dungeon_Map"));
        let (s, l) = Pack { kind: Kind::Small, dungeon: "WaterTemple" }.pick().spec().unwrap();
        assert_eq!((s.item.as_str(), s.name.as_str(), l.own, l.model), ("Item_Dungeon_SmallKey", "Obj_SmallKey_WaterTemple", true, None));
    }

    #[test]
    fn skulltula_drops_keep_the_sweep_and_the_rest_take_packs() {
        let d: Data = d();
        let skull: &str = d.cat.locs.iter().find(|l| l.kind == "gs").map(|l| l.name.as_str()).unwrap();
        assert_eq!(spot(&d, skull), None);
        assert_eq!(spot(&d, "KF Shop Right Side Top Left"), Some(Spot::Shelf));
        let heart: &str = d.cat.locs.iter().find(|l| l.kind == "bossheart").map(|l| l.name.as_str()).unwrap();
        assert_eq!(spot(&d, heart), Some(Spot::Ground));
        assert_eq!(spot(&d, "Hyrule Field Enemy 4"), Some(Spot::Holder));
    }

    #[test]
    fn an_enemy_check_with_a_dungeon_item_gets_its_pack_and_credit() {
        let d: Data = d();
        let mut m: BM<String, String> = BM::new();
        m.insert("Forest Temple Bow Region Enemy 2".to_string(), "Small Key (Forest Temple)".to_string());
        m.insert("Forest Temple Bow Region Enemy 3".to_string(), "Boss Key (Forest Temple)".to_string());
        let s: SeedFile = SeedFile::new("s", &crate::settings::Settings::default(), "g", m).unwrap();
        let small: Pack = Pack { kind: Kind::Small, dungeon: "ForestTemple" };
        let boss: Pack = Pack { kind: Kind::Boss, dungeon: "ForestTemple" };
        assert!(placed(&d, &s).contains(&small) && placed(&d, &s).contains(&boss));
        assert!(picked_up(&d, &s).contains(&small) && picked_up(&d, &s).contains(&boss));
        let cs: BM<String, Pack> = credits(&d, &s);
        assert_eq!(cs.get("Obj_SmallKey_ForestTemple"), Some(&small));
        assert_eq!(cs.get("Obj_BossKey_ForestTemple"), Some(&boss));
    }

    fn actor(name: &str, acts: &[&str], queries: &[&str]) -> Actor {
        Actor { name: name.to_string(), sub: String::new(), arg: String::new(), actions: acts.iter().map(|s| s.to_string()).collect(), queries: queries.iter().map(|s| s.to_string()).collect(), params: None, ep: 0xFFFF, cut: 1 }
    }

    fn get_flow() -> Flow {
        Flow {
            name: "Dm_SY_Get".to_string(),
            actors: vec![actor("PouchContentGuestPerformer", &["EventTriggerAddOwnToPouch"], &[]), actor(HOLDER, &[], &["EventQueryIsGameDataBool"])],
            events: vec![
                Event { name: "Event35".to_string(), kind: Ev::Action { next: 1, actor: 0, act: 0, params: None } },
                Event { name: "Event36".to_string(), kind: Ev::Action { next: NONE, actor: 0, act: 0, params: None } },
            ],
            entries: Vec::new(),
        }
    }

    fn text(c: &Option<Cont>, k: &str) -> Option<String> {
        c.as_ref()?.items.iter().find(|(x, _)| x == k).and_then(|(_, v)| match v {
            Val::Str(s) => Some(s.clone()),
            _ => None,
        })
    }

    fn walk(f: &Flow, from: u16, picked: &str) -> (Vec<String>, u16) {
        let mut at: u16 = from;
        let mut out: Vec<String> = Vec::new();
        for _ in 0..64 {
            let e: &Event = &f.events[usize::from(at)];
            if !e.name.starts_with(PREFIX) {
                return (out, at);
            }
            match &e.kind {
                Ev::Switch { cases, params, .. } => {
                    let yes: bool = text(params, "Value").as_deref() == Some(picked);
                    at = cases.iter().find(|c| c.val == if yes { 0 } else { 1 }).unwrap().ev;
                }
                Ev::Action { next, params, .. } => {
                    out.push(text(params, "GameDataName").unwrap());
                    at = *next;
                }
                _ => panic!("unexpected event"),
            }
        }
        panic!("loop")
    }

    #[test]
    fn the_pickup_get_credits_only_the_pack_it_names_then_goes_on() {
        let mut f: Flow = get_flow();
        let mut packs: BM<String, Pack> = named(&[Pack { kind: Kind::Small, dungeon: "FireTemple" }, Pack { kind: Kind::Boss, dungeon: "WaterTemple" }].into_iter().collect());
        packs.insert("Obj_OOTRR_BossKey_WaterTemple_GH".to_string(), Pack { kind: Kind::Boss, dungeon: "WaterTemple" });
        patch_get(&mut f, 0, "Event35", &packs).unwrap();
        let Ev::Action { next, .. } = f.events[0].kind else { panic!() };
        let (w, end) = walk(&f, next, "Obj_SmallKey_FireTemple");
        assert_eq!(w, vec!["DungeonInfo.FireTemple.SmallKeyNum", "DungeonInfo.FireTemple.SmallKeyTotalNum", "DungeonInfo.FireTemple.IsGetSmallKeyOnce"]);
        assert_eq!(end, 1);
        assert_eq!(walk(&f, next, "Obj_BossKey_WaterTemple"), (vec!["DungeonInfo.WaterTemple.IsGetBossKey".to_string()], 1));
        assert_eq!(walk(&f, next, "Obj_OOTRR_BossKey_WaterTemple_GH"), (vec!["DungeonInfo.WaterTemple.IsGetBossKey".to_string()], 1));
        assert_eq!(walk(&f, next, "Item_Dungeon_BossKey"), (Vec::new(), 1));
        assert_eq!(walk(&f, next, "Item_Hookshot"), (Vec::new(), 1));
        let n: usize = f.events.len();
        patch_get(&mut f, 0, "Event35", &packs).unwrap();
        assert_eq!(f.events.len(), n, "a second patch changes nothing");
        assert!(patch_get(&mut get_flow(), 1, "Event35", &packs).is_err());
    }

    #[test]
    fn the_title_wraps_the_place_in_brackets() {
        let t: Vec<Tok> = title(&lit("Small Key").unwrap(), &lit("Fire Temple").unwrap()).unwrap();
        assert_eq!(msbt::to_markup(&t), "Small Key (Fire Temple)");
    }

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Romfs::open(&p).ok()
    }

    #[test]
    fn the_real_flows_take_both_credits() {
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = [Pack { kind: Kind::Small, dungeon: "FireTemple" }, Pack { kind: Kind::Map, dungeon: "IceCavern" }].into_iter().collect();
        for (flow, i, name) in GETS {
            let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap();
            let mut b: Bf = Bf::parse(&raw).unwrap();
            let f: &mut Flow = flow_mut(&mut b, flow).unwrap();
            let then: u16 = next_of(&f.events[i].kind).unwrap();
            patch_get(f, i, name, &named(&packs)).unwrap();
            let first: u16 = next_of(&f.events[i].kind).unwrap();
            assert_eq!(walk(f, first, "Obj_Map_IceCavern"), (vec!["DungeonInfo.IceCavern.IsGetMap".to_string()], then), "{flow}");
            let out: Vec<u8> = b.write().unwrap();
            assert_eq!(Bf::parse(&out).unwrap(), b);
        }
        let raw: Vec<u8> = rf.read_zs(SHOP_FLOW).unwrap();
        let shop: Vec<u8> = shop_file(&raw, &packs).unwrap();
        let b: Bf = Bf::parse(&shop).unwrap();
        let f: &Flow = &b.flows[0];
        let grants: Vec<usize> = (0..f.events.len()).filter(|&i| is_shop_grant(f, &f.events[i])).collect();
        assert_eq!(grants.len(), SHOP_GRANTS);
        let vanilla: Bf = Bf::parse(&raw).unwrap();
        for g in grants {
            let then: u16 = next_of(&vanilla.flows[0].events[g].kind).unwrap();
            let first: u16 = next_of(&f.events[g].kind).unwrap();
            let (w, end) = walk(f, first, "Obj_SmallKey_FireTemple");
            assert_eq!(end, then);
            assert_eq!(w.len(), 3);
        }
        assert_eq!(shop_file(&raw, &BS::new()).unwrap(), raw);
    }

    #[test]
    fn a_soul_on_a_shelf_describes_the_soul_not_the_compass() {
        for b in crate::boss_souls::Mode::All.bosses() {
            let t: String = shop_text(b);
            assert!(t.starts_with("The soul of "), "{t}");
            assert!(!t.contains("You found") && !t.contains(" now "), "{t}");
        }
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = ["Phantom", "Barinade"].iter().map(|t| Pack { kind: Kind::Soul, dungeon: t }).collect();
        for l in languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = text_file(&raw, &packs, is_english(&l)).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&out).unwrap();
            let mut m: Msbt = msbt_of(&es, NAMES).unwrap();
            for p in &packs {
                let b: &crate::boss_souls::Boss = crate::boss_souls::of_tag(p.dungeon).unwrap();
                assert!(!crate::shelf::text::add(&mut m, &p.name()).unwrap(), "{l} {}: the shelf keeps the soul's own caption", p.name());
                let shown: String = msbt::to_markup(&m.text(&crate::shelf::text::caption(&p.name())).unwrap());
                assert_eq!(shown, shop_text(b), "{l} {}", p.name());
                let compass: String = msbt::to_markup(&m.text(&format!("{}_GetCaption", Kind::Soul.vanilla())).unwrap());
                assert_ne!(shown, compass, "{l} {}", p.name());
            }
        }
    }

    #[test]
    fn an_english_shelf_keeps_the_capitals_of_a_soul_name() {
        let Some(mut rf) = real() else { return };
        let bosses: &[crate::boss_souls::Boss] = crate::boss_souls::Mode::All.bosses();
        let packs: BS<Pack> = bosses.iter().map(|b| Pack { kind: Kind::Soul, dungeon: b.tag }).collect();
        let keep: Tok = msbt::from_markup("{201.13}").unwrap().remove(0);
        let mut english: usize = 0;
        for l in languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = text_file(&raw, &packs, is_english(&l)).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&out).unwrap();
            let m: Msbt = msbt_of(&es, NAMES).unwrap();
            if is_english(&l) {
                english += 1;
                assert_eq!(m.text("Armor_Adult_Zora_Name").unwrap().first(), Some(&keep), "{l}: the game's own Zora Tunic");
            }
            for b in bosses {
                let p: Pack = Pack { kind: Kind::Soul, dungeon: b.tag };
                let said: String = msbt::to_markup(&m.text(&name_label(&p)).unwrap());
                let words: &str = b.item.strip_suffix(" Soul").unwrap();
                let want: String = if is_english(&l) { format!("{{201.13}}{} Soul", words.replace(' ', " {201.13}")) } else { b.item.to_string() };
                assert_eq!(said, want, "{l} {}", p.name());
            }
        }
        assert!(english > 0);
    }

    #[test]
    fn every_language_names_the_dungeon_of_the_pack() {
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = Kind::ALL.iter().map(|k| Pack { kind: *k, dungeon: "FireTemple" }).chain([Pack { kind: Kind::Boss, dungeon: "InsideGanonCastle" }, Pack { kind: Kind::Small, dungeon: "GerudoTrainingGround" }, Pack { kind: Kind::Map, dungeon: "InsideJabuJabuBelly" }]).collect();
        for l in languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = text_file(&raw, &packs, is_english(&l)).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&out).unwrap();
            let m: Msbt = msbt_of(&es, NAMES).unwrap();
            for p in &packs {
                for sfx in ["_Name", "_GetMessage", "_GetCaption"] {
                    assert!(m.raw(&format!("{}{sfx}", p.name())).is_some(), "{l} {} {sfx}", p.name());
                }
            }
            if is_english(&l) && l.contains("USen") {
                assert_eq!(msbt::to_markup(&m.text("Obj_SmallKey_FireTemple_Name").unwrap()), "Small Key (Fire Temple)");
                assert_eq!(msbt::to_markup(&m.text("Obj_Map_FireTemple_Name").unwrap()), "Dungeon Map (Fire Temple)");
            }
        }
    }

    const TCG_NAME: &str = "Obj_TCGKey_Market";

    fn tcg() -> Pack {
        Pack { kind: Kind::Tcg, dungeon: crate::slice::tcg_keys::PACK_TAG }
    }

    #[test]
    fn the_tcg_key_kind_has_its_own_market_pack() {
        let d: Data = d();
        assert_eq!(Kind::of("TCGSmallKey"), Some(Kind::Tcg));
        assert_eq!(Kind::of(crate::slice::tcg_keys::KEY_KIND), Some(Kind::Tcg));
        assert_eq!(Kind::Tcg.tag(), "TCGKey");
        assert_eq!(Kind::Tcg.vanilla(), "Item_Dungeon_SmallKey");
        assert_eq!(Kind::Tcg.template(), "Item_Dungeon_SmallKey");
        assert_eq!(Kind::Tcg.look(), None);
        assert_eq!(tcg().name(), TCG_NAME);
        let p: Pack = of(&d, crate::slice::tcg_keys::KEY_ITEM).unwrap();
        assert_eq!(p, tcg());
        assert_eq!(p.name(), TCG_NAME);
        assert_eq!(by_name(TCG_NAME), Some(tcg()));
        assert!(crate::pickup_pack::is_actor_name(TCG_NAME));
        assert_eq!(of(&d, "Piece of Heart (Treasure Chest Game)"), None);
        assert!(!Kind::ALL.contains(&Kind::Tcg));
    }

    #[test]
    fn the_tcg_key_pick_is_its_own_small_key_with_no_model() {
        let p: Pick = tcg().pick();
        assert_eq!(p.content, "Item_Dungeon_SmallKey");
        assert_eq!(p.pack, TCG_NAME);
        assert!(p.args.iter().any(|a| a == "--own"), "{:?}", p.args);
        assert!(!p.args.iter().any(|a| a == "--model-from"), "{:?}", p.args);
        let (s, l) = p.spec().unwrap();
        assert_eq!((s.item.as_str(), s.name.as_str(), l.own, l.model), ("Item_Dungeon_SmallKey", TCG_NAME, true, None));
    }

    fn door_trail(f: &Flow, base: usize, from: u16, data: &str, picked: &str, open: usize) -> (BS<String>, u16) {
        let mut at: u16 = from;
        let mut out: BS<String> = BS::new();
        for _ in 0..512 {
            if usize::from(at) < base {
                return (out, at);
            }
            let e: &Event = &f.events[usize::from(at)];
            match &e.kind {
                Ev::Switch { cases, params, .. } => {
                    let n: String = text(params, "GameDataName").unwrap();
                    let yes: bool = if n == data {
                        text(params, "Value").as_deref() == Some(picked)
                    } else {
                        (1..=open).any(|i| crate::slice::tcg_keys::door_flag(i) == n)
                    };
                    at = cases.iter().find(|c| c.val == if yes { 0 } else { 1 }).unwrap().ev;
                }
                Ev::Action { next, params, .. } => {
                    let n: String = text(params, "GameDataName").unwrap();
                    let v: Option<&Val> = params.as_ref().and_then(|c| c.items.iter().find(|(k, _)| k == "Value")).map(|(_, v)| v);
                    match v {
                        Some(Val::Int(x)) => out.insert(format!("{n}={x}")),
                        _ => out.insert(n),
                    };
                    at = *next;
                }
                k => panic!("unexpected event {k:?}"),
            }
        }
        panic!("the chain loops")
    }

    fn door_want(open: usize) -> BS<String> {
        if open >= 6 {
            return BS::new();
        }
        [crate::slice::tcg_keys::door_flag(open + 1), format!("{}={}", crate::slice::tcg_keys::COUNT, open + 1)].into_iter().collect()
    }

    fn is_door(s: &str) -> bool {
        s.starts_with("OOTRR_TCG_Door_") || s.starts_with(crate::slice::tcg_keys::COUNT)
    }

    #[test]
    fn the_pickup_get_opens_the_next_tcg_door_for_the_key_pack_and_nothing_for_others() {
        let mut f: Flow = get_flow();
        let base: usize = f.events.len();
        let packs: BM<String, Pack> = named(&[tcg(), Pack { kind: Kind::Small, dungeon: "FireTemple" }].into_iter().collect());
        patch_get(&mut f, 0, "Event35", &packs).unwrap();
        let Ev::Action { next, .. } = f.events[0].kind else { panic!() };
        assert_eq!(door_trail(&f, base, next, PICKED, TCG_NAME, 0), (door_want(0), 1));
        assert_eq!(door_trail(&f, base, next, PICKED, TCG_NAME, 2), (door_want(2), 1));
        assert_eq!(door_trail(&f, base, next, PICKED, TCG_NAME, 6), (BS::new(), 1));
        for open in 0..=6 {
            let (w, end): (BS<String>, u16) = door_trail(&f, base, next, PICKED, TCG_NAME, open);
            assert_eq!(w, door_want(open), "{open} doors open before");
            assert_eq!(end, 1, "{open} doors open before");
        }
        let (fire, end): (BS<String>, u16) = door_trail(&f, base, next, PICKED, "Obj_SmallKey_FireTemple", 0);
        assert_eq!(end, 1);
        assert!(!fire.iter().any(|s| is_door(s)), "{fire:?}");
        let names: BS<String> = fire.iter().map(|s| s.split('=').next().unwrap().to_string()).collect();
        let want: BS<String> = ["DungeonInfo.FireTemple.SmallKeyNum", "DungeonInfo.FireTemple.SmallKeyTotalNum", "DungeonInfo.FireTemple.IsGetSmallKeyOnce"].iter().map(|s| s.to_string()).collect();
        assert_eq!(names, want);
        assert_eq!(door_trail(&f, base, next, PICKED, "Item_Hookshot", 0), (BS::new(), 1));
        assert_eq!(door_trail(&f, base, next, PICKED, crate::slice::tcg_keys::KEY_ACTOR, 0), (BS::new(), 1));
    }

    #[test]
    fn the_real_flows_open_one_tcg_door_for_the_key_pack_and_rewrite_to_the_edited_model() {
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = [tcg(), Pack { kind: Kind::Small, dungeon: "FireTemple" }].into_iter().collect();
        for (flow, i, name) in GETS {
            let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap();
            let mut b: Bf = Bf::parse(&raw).unwrap();
            let f: &mut Flow = flow_mut(&mut b, flow).unwrap();
            let base: usize = f.events.len();
            let then: u16 = next_of(&f.events[i].kind).unwrap();
            patch_get(f, i, name, &named(&packs)).unwrap();
            let first: u16 = next_of(&f.events[i].kind).unwrap();
            for open in 0..=6 {
                assert_eq!(door_trail(f, base, first, PICKED, TCG_NAME, open), (door_want(open), then), "{flow} {open}");
            }
            let (fire, end): (BS<String>, u16) = door_trail(f, base, first, PICKED, "Obj_SmallKey_FireTemple", 0);
            assert_eq!(end, then, "{flow}");
            assert!(!fire.is_empty() && !fire.iter().any(|s| is_door(s)), "{flow} {fire:?}");
            assert_eq!(door_trail(f, base, first, PICKED, "Item_Hookshot", 0), (BS::new(), then), "{flow}");
            let out: Vec<u8> = b.write().unwrap();
            assert_eq!(Bf::parse(&out).unwrap(), b, "{flow}");
        }
        let raw: Vec<u8> = rf.read_zs(SHOP_FLOW).unwrap();
        let shop: Vec<u8> = shop_file(&raw, &packs).unwrap();
        let b: Bf = Bf::parse(&shop).unwrap();
        let f: &Flow = &b.flows[0];
        let vanilla: Bf = Bf::parse(&raw).unwrap();
        let base: usize = vanilla.flows[0].events.len();
        let grants: Vec<usize> = (0..f.events.len()).filter(|&i| is_shop_grant(f, &f.events[i])).collect();
        assert_eq!(grants.len(), SHOP_GRANTS);
        for g in grants {
            let then: u16 = next_of(&vanilla.flows[0].events[g].kind).unwrap();
            let first: u16 = next_of(&f.events[g].kind).unwrap();
            for open in [0usize, 2, 6] {
                assert_eq!(door_trail(f, base, first, ON_SALE, TCG_NAME, open), (door_want(open), then), "grant {g} {open}");
            }
            assert_eq!(door_trail(f, base, first, ON_SALE, "Item_Hookshot", 0), (BS::new(), then), "grant {g}");
        }
    }

    #[test]
    fn the_tcg_key_pack_has_its_own_name_message_and_captions_in_every_language() {
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = [tcg()].into_iter().collect();
        let mut n: usize = 0;
        for l in languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = text_file(&raw, &packs, is_english(&l)).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&out).unwrap();
            let m: Msbt = msbt_of(&es, NAMES).unwrap();
            for sfx in ["_Name", "_GetMessage", "_GetCaption"] {
                assert!(m.raw(&format!("{TCG_NAME}{sfx}")).is_some(), "{l} {sfx}");
            }
            let vm: Msbt = msbt_of(&sarc::parse(&raw).unwrap(), NAMES).unwrap();
            let (name, get): (Vec<Tok>, Vec<Tok>) = crate::slice::tcg_keys::key_texts(&vm, is_english(&l), false).unwrap();
            assert_eq!(msbt::to_markup(&m.text(&format!("{TCG_NAME}_Name")).unwrap()), msbt::to_markup(&name), "{l}");
            assert_eq!(msbt::to_markup(&m.text(&format!("{TCG_NAME}_GetMessage")).unwrap()), msbt::to_markup(&get), "{l}");
            if is_english(&l) {
                assert_eq!(msbt::to_markup(&name), "Small Key (Treasure Chest Game)", "{l}");
            }
            let cap: String = msbt::to_markup(&m.text(&format!("{TCG_NAME}_GetCaption")).unwrap());
            let small: String = msbt::to_markup(&m.text("Item_Dungeon_SmallKey_GetCaption").unwrap());
            assert_eq!(cap, small, "{l}: the get caption is not the dungeon small key's");
            n += 1;
        }
        assert!(n > 0);
    }

    #[test]
    fn the_tcg_key_pack_builds_from_the_game_and_stays_collected_once_taken() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let pick: Pick = tcg().pick();
        let (s, _) = crate::pickup_pack::catalog::spec(&pick.content, &pick.args).unwrap();
        assert_eq!(s.name, TCG_NAME);
        let w: crate::slice::seed_packs::Want = crate::slice::seed_packs::Want { name: TCG_NAME.to_string(), pick, kind: crate::slice::seed_packs::Kind::Free, spots: Vec::new(), named: false };
        let wants: BM<String, crate::slice::seed_packs::Want> = [(TCG_NAME.to_string(), w)].into_iter().collect();
        let x: crate::pickup_persist::Extra = crate::slice::seed_packs::pool(&p, crate::modpack::Host::Hookshot, &wants).unwrap();
        assert!(x.has(TCG_NAME));
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let flags: std::collections::HashMap<String, bool> = crate::pickup_persist::respawn_flags(&mut rf).unwrap();
        let v: crate::pickup_persist::Verdict = crate::pickup_persist::verdict_with(&mut rf, &flags, &x, TCG_NAME).unwrap();
        assert!(v.stays(), "{}", v.why());
    }

    #[test]
    fn the_tcg_key_and_its_ring_resolve_to_the_same_market_pack() {
        let d: Data = d();
        assert_eq!(of(&d, "Small Key (Treasure Chest Game)"), Some(tcg()));
        assert_eq!(of(&d, "Small Key Ring (Treasure Chest Game)"), Some(tcg()));
    }

    const TCG_RING: &str = "Small Key Ring (Treasure Chest Game)";

    fn scope_seed(item: &str) -> SeedFile {
        let mut s: SeedFile = SeedFile::new("x", &crate::settings::Settings::default(), "g", Default::default()).unwrap();
        s.placements.insert("A".to_string(), item.to_string());
        s
    }

    fn all_six() -> BS<String> {
        (1..=6).map(crate::slice::tcg_keys::door_flag).chain([format!("{}=6", crate::slice::tcg_keys::COUNT)]).collect()
    }

    #[test]
    fn inside_the_ring_scope_the_credit_arm_of_the_tcg_key_pack_sets_all_six_door_flags_and_the_count_to_six() {
        let _on: crate::key_rings::Scope = crate::key_rings::enter(&scope_seed(TCG_RING));
        let mut f: Flow = get_flow();
        let base: usize = f.events.len();
        let first: u16 = credit(&mut f, tcg(), 1).unwrap();
        for open in [0usize, 2, 6] {
            let (w, end): (BS<String>, u16) = door_trail(&f, base, first, PICKED, TCG_NAME, open);
            assert!(all_six().is_subset(&w), "{open} doors open before: {w:?}");
            assert_eq!(end, 1, "{open} doors open before");
        }
        let mut g: Flow = get_flow();
        let packs: BM<String, Pack> = named(&[tcg(), Pack { kind: Kind::Small, dungeon: "FireTemple" }].into_iter().collect());
        patch_get(&mut g, 0, "Event35", &packs).unwrap();
        let Ev::Action { next, .. } = g.events[0].kind else { panic!() };
        for open in [0usize, 2, 6] {
            let (w, end): (BS<String>, u16) = door_trail(&g, base, next, PICKED, TCG_NAME, open);
            assert!(all_six().is_subset(&w), "the pickup get, {open} doors open before: {w:?}");
            assert_eq!(end, 1, "the pickup get, {open} doors open before");
        }
        let (fire, end): (BS<String>, u16) = door_trail(&g, base, next, PICKED, "Obj_SmallKey_FireTemple", 0);
        assert_eq!(end, 1);
        assert!(!fire.is_empty() && !fire.iter().any(|s| is_door(s)), "{fire:?}");
        assert_eq!(door_trail(&g, base, next, PICKED, "Item_Hookshot", 0), (BS::new(), 1));
    }

    #[test]
    fn inside_a_scope_with_only_a_dungeon_ring_the_credit_arm_of_the_tcg_key_pack_opens_one_door() {
        let _on: crate::key_rings::Scope = crate::key_rings::enter(&scope_seed("Small Key Ring (Fire Temple)"));
        assert_eq!(crate::key_rings::amount("FireTemple"), 8);
        let mut f: Flow = get_flow();
        let base: usize = f.events.len();
        let first: u16 = credit(&mut f, tcg(), 1).unwrap();
        for open in 0..=6 {
            assert_eq!(door_trail(&f, base, first, PICKED, TCG_NAME, open), (door_want(open), 1), "{open} doors open before");
        }
    }

    #[test]
    fn inside_the_ring_scope_the_tcg_key_pack_shows_the_ring_name_and_get_message_in_every_language_and_keeps_its_caption() {
        let Some(mut rf) = real() else { return };
        let packs: BS<Pack> = [tcg()].into_iter().collect();
        let place: &str = crate::slice::tcg_keys::PLACE;
        let mut n: usize = 0;
        for l in languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let english: bool = is_english(&l);
            let vm: Msbt = msbt_of(&sarc::parse(&raw).unwrap(), NAMES).unwrap();
            let off: Msbt = msbt_of(&sarc::parse(&text_file(&raw, &packs, english).unwrap()).unwrap(), NAMES).unwrap();
            let on: crate::key_rings::Scope = crate::key_rings::enter(&scope_seed(TCG_RING));
            let m: Msbt = msbt_of(&sarc::parse(&text_file(&raw, &packs, english).unwrap()).unwrap(), NAMES).unwrap();
            let (name, get): (Vec<Tok>, Vec<Tok>) = crate::slice::tcg_keys::key_texts(&vm, english, false).unwrap();
            drop(on);
            let shown: String = msbt::to_markup(&m.text(&format!("{TCG_NAME}_Name")).unwrap());
            let said: String = msbt::to_markup(&m.text(&format!("{TCG_NAME}_GetMessage")).unwrap());
            assert_eq!(shown, msbt::to_markup(&name), "{l}");
            assert_eq!(said, msbt::to_markup(&get), "{l}");
            let item: String = if english { "Small Key Ring".to_string() } else { format!("{} x6", msbt::to_markup(&text_of(&vm, "Item_Dungeon_SmallKey_Name").unwrap())) };
            assert!(shown.contains(&item) && shown.contains(place), "{l}: {shown}");
            assert!(said.contains(&item) && said.contains(place), "{l}: {said}");
            let cap: String = format!("{TCG_NAME}_GetCaption");
            assert!(m.raw(&cap).is_some(), "{l}");
            assert_eq!(m.raw(&cap), off.raw(&cap), "{l}: the caption changed");
            assert_eq!(m.raw(&cap), vm.raw("Item_Dungeon_SmallKey_GetCaption"), "{l}: the caption is not the dungeon small key's");
            n += 1;
        }
        assert!(n > 0);
    }
}
