use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Event, Flow, Kind};
use crate::error::{Error, Res};

pub const SETTING: &str = "free_scarecrow";
pub const NUM: u16 = 163;
pub const LOGIC_KEY: &str = "scarecrow_behavior";
pub const LOGIC_ON: &str = "free";
pub const FLOW: &str = "Dm_SY_Ocarina";
pub const COVER_FLOW: &str = "GimmickFlow_Common";
const START: &str = "EntryPoint0";
const FREE: &str = "PlayOcarinaFree";
const COVER: &str = "HidingHoleCoverDisappearStrom_Disappear";
const CALL: &str = "Event109";
const APPEAR: &str = "AppearPierreEventTransition";
const SYSTEM: &str = "GameSystemActor";
const IN_AREA: &str = "EventQueryCheckContactAreaCanCallPierre";
const NO_AREA: u32 = 0;
const LAST_AREA: u32 = 16;
const GATE: &str = "OOTRRFreeScarecrow";
const COVER_CALL: &str = "OOTRRFreeScarecrowCall";

pub const NOTE: &str = "Free Scarecrow's Song: taking out the Ocarina in one of Pierre's call areas makes him appear there at once, with no song to record or play. The Ocarina's own event (EntryPoint0 in Dm_SY_Ocarina) starts with a copy of the Scarecrow's Song area check (Event109): in a call area it moves to that spot's AppearPierre event, anywhere else the Ocarina plays as usual. Events that wait for a song call PlayOcarinaFree, which stays vanilla, so they only go on once that song is played. The Song of Storms grotto cover by Pierre's spot in the Sacred Forest Meadow takes over the Ocarina with its own event, so that event checks for the call area first and ends once Pierre is out. A call area goes once its Pierre is out. The logic treats the Scarecrow's Song as known (OoTR's Free Scarecrow's Song). Bonooru and the adult Pierre at Lake Hylia still talk as usual.";

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| Error::Msg(format!("free scarecrow: {name} has no flow of its name")))?;
    if f.events.iter().any(|e| e.name == GATE) {
        return Err(Error::Msg(format!("free scarecrow: {name} is already patched")));
    }
    Ok(f)
}

fn entry(f: &Flow, name: &str) -> Res<usize> {
    f.entries.iter().position(|e| e.name == name).ok_or_else(|| Error::Msg(format!("free scarecrow: no {name} entry in {}", f.name)))
}

fn plays(f: &Flow, name: &str) -> Res<(usize, u16)> {
    let e: usize = entry(f, name)?;
    let main: u16 = f.entries[e].main;
    let ok: bool = match f.events.get(main as usize).map(|x| &x.kind) {
        Some(Kind::Sub { flow, entry, .. }) => entry == FREE && (flow == FLOW || flow.is_empty() && f.name == FLOW),
        _ => false,
    };
    if !ok {
        return Err(Error::Msg(format!("free scarecrow: {name} in {} no longer starts with {FREE}", f.name)));
    }
    Ok((e, main))
}

pub fn patch_flow(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, FLOW)?;
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name == CALL).collect();
    let [call] = hits.as_slice() else {
        return Err(Error::Msg(format!("free scarecrow: expected one {CALL} in {FLOW}, found {}", hits.len())));
    };
    let call: usize = *call;
    let asks: bool = match &f.events[call].kind {
        Kind::Switch { actor, query, cases, .. } => cases.iter().map(|c| c.val).eq(NO_AREA + 1..=LAST_AREA) && f.actors.get(*actor as usize).is_some_and(|a| a.name == SYSTEM && a.queries.get(*query as usize).is_some_and(|q| q == IN_AREA)),
        _ => false,
    };
    if !asks || f.entries[entry(f, APPEAR)?].main as usize != call {
        return Err(Error::Format("free scarecrow: AppearPierreEventTransition no longer asks for the Pierre call area in Event109"));
    }
    let (e, play): (usize, u16) = plays(f, START)?;
    let at: u16 = crate::bfevfl::idx16(f.events.len())?;
    let mut gate: Event = f.events[call].clone();
    gate.name = GATE.to_string();
    if let Kind::Switch { cases, .. } = &mut gate.kind {
        cases.insert(0, Case { val: NO_AREA, ev: play });
    }
    f.events.push(gate);
    f.entries[e].main = at;
    Ok(())
}

pub fn patch_cover(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, COVER_FLOW)?;
    let (e, play): (usize, u16) = plays(f, COVER)?;
    let (actor, query): (u16, u16) = crate::start_state::query_slot(f, SYSTEM, IN_AREA)?;
    let call: u16 = crate::bfevfl::idx16(f.events.len())?;
    f.events.push(Event { name: COVER_CALL.to_string(), kind: Kind::Sub { next: NONE, params: None, flow: FLOW.to_string(), entry: APPEAR.to_string() } });
    let at: u16 = crate::bfevfl::idx16(f.events.len())?;
    let cases: Vec<Case> = (NO_AREA..=LAST_AREA).map(|val| Case { val, ev: if val == NO_AREA { play } else { call } }).collect();
    f.events.push(Event { name: GATE.to_string(), kind: Kind::Switch { actor, query, cases, params: None } });
    f.entries[e].main = at;
    f.entries[e].subs.push(call);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::Entry;
    use crate::romfs::Romfs;
    use crate::teleport_flow::calls_from;

    fn load(name: &str) -> Option<Bf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS");
            return None;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        Some(Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{name}.bfevfl.zs")).unwrap()).unwrap())
    }

    fn one<'a>(b: &'a Bf, name: &str) -> &'a Flow {
        b.flows.iter().find(|f| f.name == name).unwrap()
    }

    fn at<'a>(f: &'a Flow, name: &str) -> &'a Entry {
        &f.entries[entry(f, name).unwrap()]
    }

    fn cases(f: &Flow, name: &str) -> Vec<(u32, u16)> {
        match &f.events[at(f, name).main as usize].kind {
            Kind::Switch { actor, query, cases, .. } => {
                assert_eq!(f.actors[*actor as usize].name, SYSTEM);
                assert_eq!(f.actors[*actor as usize].queries[*query as usize], IN_AREA);
                cases.iter().map(|c| (c.val, c.ev)).collect()
            }
            k => panic!("{name} starts with {k:?}"),
        }
    }

    fn only(new: &Flow, old: &Flow, name: &str) {
        assert_eq!(new.entries.len(), old.entries.len());
        for (n, o) in new.entries.iter().zip(&old.entries) {
            assert!(n.name == name || n == o, "{}", n.name);
        }
        assert_eq!(new.events[..old.events.len()], old.events[..]);
        let mut want: Vec<u16> = calls_from(new, at(new, name).main);
        let mut have: Vec<u16> = at(new, name).subs.clone();
        want.sort_unstable();
        have.sort_unstable();
        assert_eq!(have, want, "{name} does not preload the calls it reaches");
    }

    #[test]
    fn only_the_ocarinas_own_event_calls_pierre_and_song_checks_stay_vanilla() {
        let Some(old) = load(FLOW) else { return };
        let mut new: Bf = old.clone();
        patch_flow(&mut new).unwrap();
        let (f, o): (&Flow, &Flow) = (one(&new, FLOW), one(&old, FLOW));
        only(f, o, START);
        let c: Vec<(u32, u16)> = cases(f, START);
        assert_eq!(c[0], (NO_AREA, at(o, START).main));
        assert_eq!(c[1..], cases(o, APPEAR)[..]);
        assert_eq!(Bf::parse(&new.write().unwrap()).unwrap(), new);
        assert!(patch_flow(&mut new).is_err());
    }

    #[test]
    fn the_storms_cover_calls_pierre_and_ends_before_its_song_check() {
        let Some(old) = load(COVER_FLOW) else { return };
        let mut new: Bf = old.clone();
        patch_cover(&mut new).unwrap();
        let (f, o): (&Flow, &Flow) = (one(&new, COVER_FLOW), one(&old, COVER_FLOW));
        only(f, o, COVER);
        let c: Vec<(u32, u16)> = cases(f, COVER);
        assert!(c.iter().map(|x| x.0).eq(NO_AREA..=LAST_AREA));
        assert_eq!(c[0].1, at(o, COVER).main);
        for (_, ev) in &c[1..] {
            let k: &Kind = &f.events[*ev as usize].kind;
            assert!(matches!(k, Kind::Sub { next: NONE, flow, entry, .. } if flow == FLOW && entry == APPEAR), "{k:?}");
        }
        assert_eq!(Bf::parse(&new.write().unwrap()).unwrap(), new);
        assert!(patch_cover(&mut new).is_err());
    }
}
