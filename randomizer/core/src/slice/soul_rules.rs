use crate::error::{Error as E, Res as R};
use crate::logic_json::Json as JS;

pub const CALL: &str = "has_soul(";
pub const BABA: &str = "Deku_Baba_Soul";
pub const SKULLTULA: &str = "Skulltula_Soul";
pub const POE: &str = "Poe_Soul";
pub const SKULL_KID: &str = "Skull_Kid_Soul";
pub const EVENTS: [&str; 2] = ["Deku Baba Sticks", "Deku Baba Nuts"];
pub const REGIONS: [&str; 4] = ["Deku Tree Lobby", "Forest Temple NW Outdoors", "Forest Temple NE Outdoors", "KF Outside Deku Tree"];
pub const EXTRA_LOCS: [(&str, &str, &str); 2] = [("Market Guard House", "Market 5 Big Poes", POE), ("Lost Woods", "LW Skull Kid", SKULL_KID)];

pub fn token(kind: &str) -> String {
    format!("{kind}_Soul")
}

pub fn text(t: &str, on: bool) -> R<String> {
    if !on {
        return Ok(t.to_string());
    }
    let mut out: String = String::with_capacity(t.len());
    let mut rest: &str = t;
    while let Some(i) = rest.find(CALL) {
        out.push_str(&rest[..i]);
        let tail: &str = &rest[i + CALL.len()..];
        let Some(j) = tail.find(')') else {
            return Err(E::Msg("enemy souls: a has_soul call is not closed".to_string()));
        };
        let arg: &str = tail[..j].trim();
        if arg.is_empty() || !arg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(E::Msg(format!("enemy souls: has_soul({arg}) is not a kind name")));
        }
        out.push_str(&token(arg));
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn region_name(fields: &[(String, JS)]) -> &str {
    fields.iter().find(|(k, _)| k == "region_name").and_then(|(_, v)| v.as_str()).unwrap_or("")
}

fn is_gs(name: &str) -> bool {
    name.contains(" GS ") || name.ends_with(" GS")
}

fn wrap(files: &mut [JS], region: &str, event: &str, soul: &str) -> usize {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let JS::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            if region_name(fields) != region {
                continue;
            }
            for (k, v) in fields.iter_mut() {
                if k != "locations" && k != "events" {
                    continue;
                }
                let JS::Obj(evs) = v else {
                    continue;
                };
                for (name, rule) in evs.iter_mut() {
                    if name != event {
                        continue;
                    }
                    if let JS::Str(r) = rule {
                        *rule = JS::Str(format!("({}) and {soul}", r.trim()));
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

fn wrap_gs(files: &mut [JS]) -> usize {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let JS::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            for (k, v) in fields.iter_mut() {
                if k != "locations" {
                    continue;
                }
                let JS::Obj(locs) = v else {
                    continue;
                };
                for (name, rule) in locs.iter_mut() {
                    if !is_gs(name) {
                        continue;
                    }
                    if let JS::Str(r) = rule {
                        *rule = JS::Str(format!("({}) and {SKULLTULA}", r.trim()));
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

pub fn apply(files: &mut [JS], on: bool) -> R<usize> {
    if !on {
        return Ok(0);
    }
    let mut done: usize = 0;
    for region in REGIONS {
        for event in EVENTS {
            match wrap(files, region, event, BABA) {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy souls: the logic {event} in {region} was found {n} times instead of once"))),
            }
        }
    }
    for (region, loc, soul) in EXTRA_LOCS {
        match wrap(files, region, loc, soul) {
            1 => done += 1,
            n => return Err(E::Msg(format!("enemy souls: the logic {loc} in {region} was found {n} times instead of once"))),
        }
    }
    let gs: usize = wrap_gs(files);
    if gs == 0 {
        return Err(E::Msg("enemy souls: no Gold Skulltula locations were found in logic".to_string()));
    }
    done += gs;
    Ok(done)
}

fn region_token_of(area: &str) -> Option<String> {
    crate::enemy_souls::souls::region_for_area(area).map(crate::enemy_souls::souls::region_token)
}

fn area_for_region_name(reg: &str) -> Option<&'static str> {
    crate::hints::area::of_text(reg)
        .or_else(|| reg.split(" -> ").next().and_then(crate::hints::area::of_text))
        .or_else(|| {
            if reg.starts_with("KF ") {
                Some("Kokiri Forest")
            } else if reg.starts_with("LW ") {
                Some("the Lost Woods")
            } else if reg.starts_with("SFM ") {
                Some("the Sacred Forest Meadow")
            } else if reg.starts_with("HF ") {
                Some("Hyrule Field")
            } else if reg.starts_with("LH ") {
                Some("Lake Hylia")
            } else if reg.starts_with("GV ") {
                Some("Gerudo Valley")
            } else if reg.starts_with("GF ") || reg.starts_with("Hideout ") {
                Some("the Gerudo Fortress")
            } else if reg.starts_with("HC ") {
                Some("Hyrule Castle")
            } else if reg.starts_with("OGC ") || reg.starts_with("Ganons ") {
                Some("Ganon's Castle")
            } else if reg.starts_with("Kak ") {
                Some("Kakariko Village")
            } else if reg.starts_with("DMT ") {
                Some("Death Mountain Trail")
            } else if reg.starts_with("DMC ") {
                Some("Death Mountain Crater")
            } else if reg.starts_with("GC ") {
                Some("Goron City")
            } else if reg.starts_with("ZR ") {
                Some("Zora's River")
            } else if reg.starts_with("ZD ") {
                Some("Zora's Domain")
            } else if reg.starts_with("ZF ") {
                Some("Zora's Fountain")
            } else if reg.starts_with("LLR ") {
                Some("Lon Lon Ranch")
            } else {
                None
            }
        })
}

pub fn apply_mode(files: &mut [JS], d: &crate::slice::data::Data, mode: crate::enemy_souls::Mode) -> R<usize> {
    match mode {
        crate::enemy_souls::Mode::Off => Ok(0),
        crate::enemy_souls::Mode::Enemies => apply(files, true),
        crate::enemy_souls::Mode::Regional => apply_regional(files, d),
    }
}

fn needs_regional_kill(r: &str) -> bool {
    r.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|t| t.starts_with("can_kill_") && t != "can_kill_scrub")
}

fn apply_regional(files: &mut [JS], d: &crate::slice::data::Data) -> R<usize> {
    let mut done: usize = 0;
    let baba_regions: [(&str, &str); 4] = [
        ("Deku Tree Lobby", "Deku_Tree_Soul"),
        ("Forest Temple NW Outdoors", "Forest_Temple_Soul"),
        ("Forest Temple NE Outdoors", "Forest_Temple_Soul"),
        ("KF Outside Deku Tree", "Kokiri_Forest_Soul"),
    ];
    for (region, soul) in baba_regions {
        for event in EVENTS {
            match wrap(files, region, event, soul) {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy souls: the logic {event} in {region} was found {n} times instead of once"))),
            }
        }
    }
    let extra_reg: [(&str, &str, &str); 2] = [
        ("Market Guard House", "Market 5 Big Poes", "Hyrule_Field_Soul"),
        ("Lost Woods", "LW Skull Kid", "Lost_Woods_Soul"),
    ];
    for (region, loc, soul) in extra_reg {
        match wrap(files, region, loc, soul) {
            1 => done += 1,
            n => return Err(E::Msg(format!("enemy souls: the logic {loc} in {region} was found {n} times instead of once"))),
        }
    }
    let mut gs: usize = 0;
    for f in files.iter_mut() {
        let JS::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            let rname: String = region_name(fields).to_string();
            let reg_soul: Option<String> = area_for_region_name(&rname).and_then(region_token_of);
            for (k, v) in fields.iter_mut() {
                let JS::Obj(entries) = v else {
                    continue;
                };
                if k == "locations" {
                    for (name, rule) in entries.iter_mut() {
                        if is_gs(name) {
                            let area: Option<String> = crate::hints::area::area_of(d, name).or_else(|| area_for_region_name(&rname).map(str::to_string));
                            let Some(tok) = area.as_deref().and_then(region_token_of) else {
                                return Err(E::Msg(format!("enemy souls: Gold Skulltula location '{name}' in '{rname}' has no mapped region soul")));
                            };
                            if let JS::Str(r) = rule {
                                *rule = JS::Str(format!("({}) and {tok}", r.trim()));
                                gs += 1;
                            }
                            continue;
                        }
                        if let JS::Str(r) = rule
                            && needs_regional_kill(r)
                        {
                            let Some(tok) = reg_soul.as_deref() else {
                                return Err(E::Msg(format!("enemy souls: logic region '{rname}' location '{name}' has a kill rule with no mapped region soul")));
                            };
                            *r = format!("({}) and {tok}", r.trim());
                            done += 1;
                        }
                    }
                } else if k == "events" || k == "exits" {
                    for (name, rule) in entries.iter_mut() {
                        if let JS::Str(r) = rule
                            && needs_regional_kill(r)
                        {
                            let Some(tok) = reg_soul.as_deref() else {
                                return Err(E::Msg(format!("enemy souls: logic region '{rname}' {k} '{name}' has a kill rule with no mapped region soul")));
                            };
                            *r = format!("({}) and {tok}", r.trim());
                            done += 1;
                        }
                    }
                }
            }
        }
    }
    if gs == 0 {
        return Err(E::Msg("enemy souls: no Gold Skulltula locations were found in logic".to_string()));
    }
    done += gs;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic_items::ItemId as II;
    use crate::rules::{eval as ev, Age as Ag, Ctx as Cx, Rule as Ru};
    use crate::slice::data::Data as D;
    use crate::slice::logic::{spec_with as sw, world_from as wf, world_with as ww};
    use crate::world::{Spec as Sp, World as WO};

    const HELPERS: &str = include_str!("../../../../data/logic/LogicHelpers.json");
    const ON: [(&str, &str); 1] = [(crate::enemy_souls::LOGIC, "true")];
    const KILLS: [(&str, &str); 2] = [(crate::enemy_souls::LOGIC, "true"), (crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];

    fn files() -> Vec<JS> {
        crate::slice::world_files::all().iter().map(|t| crate::logic_json::parse(t).unwrap()).collect()
    }

    fn dump(w: &WO) -> Vec<String> {
        w.locs.iter().map(|l| format!("{} {:?}", l.name, l.rule.node)).chain(w.exits.iter().map(|x| format!("{} {:?}", x.name, x.rule.node))).collect()
    }

    fn holds(r: &Ru, c: &Cx) -> bool {
        r.always || (!r.never && ev(&r.node, c))
    }

    fn soul_helpers(over: &[(&str, &str)]) -> Vec<(String, String)> {
        let raw: String = if crate::enemy_rando::kill_gen::wanted(over) {
            crate::enemy_rando::kill_gen::helpers().unwrap()
        } else {
            HELPERS.to_string()
        };
        let JS::Obj(fields) = crate::logic_json::parse(&raw).unwrap() else {
            panic!("helpers are not an object");
        };
        let mut out: Vec<(String, String)> = Vec::new();
        for (k, v) in fields {
            let Some(body) = v.as_str() else {
                continue;
            };
            if !k.starts_with("can_kill_") {
                continue;
            }
            let Some(i) = body.find(CALL) else {
                continue;
            };
            let arg: &str = body[i + CALL.len()..].split(')').next().unwrap();
            out.push((k, format!("{} Soul", arg.replace('_', " "))));
        }
        out
    }

    fn kill_world(d: &D, over: &[(&str, &str)], hs: &[(String, String)]) -> WO {
        let mut s: Sp = sw(d, over, &[]).unwrap();
        let locs: Vec<String> = hs.iter().map(|(h, _)| format!("\"ZZ test {h}\": \"{h}\"")).collect();
        s.add_regions(&format!("[{{\"region_name\": \"ZZ Soul Test\", \"locations\": {{{}}}}}]", locs.join(","))).unwrap();
        wf(s).unwrap()
    }

    fn passes(w: &WO, name: &str, a: Ag, have: &[u32]) -> bool {
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Cx = Cx { cnt: have, age: Some(a), tod: 0, region: l.region, q: None };
        holds(&l.rule, &c)
    }

    #[test]
    fn soul_rules_off_leaves_the_logic_world_and_the_helper_texts_identical() {
        let d: D = D::load().unwrap();
        let none: WO = ww(&d, &[]).unwrap();
        let off: WO = ww(&d, &[(crate::enemy_souls::LOGIC, "false")]).unwrap();
        assert_eq!(dump(&none), dump(&off));
        let h: &str = HELPERS;
        assert!(h.contains(CALL));
        assert_eq!(text(h, false).unwrap(), h);
        let mut f: Vec<JS> = files();
        let before: Vec<JS> = f.clone();
        assert_eq!(apply(&mut f, false).unwrap(), 0);
        assert_eq!(f, before);
        let on: WO = ww(&d, &ON).unwrap();
        assert_ne!(dump(&none), dump(&on));
    }

    #[test]
    fn soul_rules_every_can_kill_with_a_soul_fails_without_it_and_passes_with_it_and_a_weapon() {
        let d: D = D::load().unwrap();
        for (over, least) in [(&ON[..], 20usize), (&KILLS[..], 20usize)] {
            let hs: Vec<(String, String)> = soul_helpers(over);
            assert!(hs.len() >= least, "{} helpers", hs.len());
            let w: WO = kill_world(&d, over, &hs);
            let all: Vec<II> = d.items.iter().filter(|i| !crate::enemy_souls::is_item(&i.name) && !crate::boss_souls::is_item(&i.name)).filter_map(|i| w.item(&i.name)).collect();
            for (h, soul) in &hs {
                let it: II = w.item(soul).unwrap_or_else(|| panic!("no item {soul}"));
                let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
                for i in &all {
                    cnt[*i] = 3;
                }
                let name: String = format!("ZZ test {h}");
                let ok: bool = [Ag::Child, Ag::Adult].iter().any(|a| {
                    let mut with: Vec<u32> = cnt.clone();
                    with[it] = 1;
                    passes(&w, &name, *a, &with)
                });
                assert!(ok, "{h} fails with {soul} and every weapon");
                for a in [Ag::Child, Ag::Adult] {
                    assert!(!passes(&w, &name, a, &cnt), "{h} passes without {soul}");
                }
            }
        }
    }

    #[test]
    fn soul_rules_text_turns_each_call_into_its_item_and_refuses_a_broken_one() {
        assert_eq!(text("has_soul(Keese) and (Bombs or has_soul(Octorok))", true).unwrap(), "Keese_Soul and (Bombs or Octorok_Soul)");
        assert!(text("has_soul(Keese", true).is_err());
        assert!(text("has_soul(Kee se)", true).is_err());
        assert!(!text(HELPERS, true).unwrap().contains(CALL));
    }

    #[test]
    fn soul_rules_each_deku_baba_event_is_rewritten_exactly_once() {
        let mut f: Vec<JS> = files();
        let got: usize = apply(&mut f, true).unwrap();
        let a: String = format!("{f:?}");
        assert_eq!(a.matches(BABA).count(), 8);
        assert_eq!(a.matches(POE).count(), 1);
        assert_eq!(a.matches(SKULL_KID).count(), 1);
        let gs: usize = a.matches(SKULLTULA).count();
        assert!(gs >= 96, "{gs}");
        assert_eq!(got, 10 + gs);
        let d: D = D::load().unwrap();
        let none: WO = ww(&d, &[]).unwrap();
        let on: WO = ww(&d, &ON).unwrap();
        for n in EVENTS.into_iter().chain(["Market 5 Big Poes", "LW Skull Kid", "KF GS Know It All House"]) {
            let i: usize = none.loc(n).unwrap();
            let j: usize = on.loc(n).unwrap();
            assert_ne!(format!("{:?}", none.locs[i].rule.node), format!("{:?}", on.locs[j].rule.node), "{n}");
        }
    }

    #[test]
    fn soul_rules_a_missing_or_doubled_deku_baba_match_is_an_error() {
        let mut empty: Vec<JS> = Vec::new();
        assert!(apply(&mut empty, true).is_err());
        let mut f: Vec<JS> = files();
        let twin: Vec<JS> = f.clone();
        f.extend(twin);
        assert!(apply(&mut f, true).is_err());
        let mut g: Vec<JS> = files();
        assert!(apply(&mut g, true).unwrap() >= 106);
    }

    #[test]
    fn soul_rules_regional_gates_areas_and_skips_exempt_scrubs() {
        let d: D = D::load().unwrap();
        let mut f: Vec<JS> = files();
        let total_kill_rules: usize = f
            .iter()
            .filter_map(|file| match file {
                JS::Arr(regions) => Some(regions.as_slice()),
                _ => None,
            })
            .flatten()
            .filter_map(|reg| match reg {
                JS::Obj(fields) => Some(fields.as_slice()),
                _ => None,
            })
            .flat_map(|fields| fields.iter())
            .filter(|(k, _)| matches!(k.as_str(), "locations" | "events" | "exits"))
            .filter_map(|(_, v)| match v {
                JS::Obj(entries) => Some(entries.as_slice()),
                _ => None,
            })
            .flatten()
            .filter(|(name, rule)| !is_gs(name) && matches!(rule, JS::Str(r) if needs_regional_kill(r)))
            .count();
        let got: usize = apply_mode(&mut f, &d, crate::enemy_souls::Mode::Regional).unwrap();
        assert!(got >= 110 + total_kill_rules, "got={got} expected at least {}", 110 + total_kill_rules);
        let reg_on: [(&str, &str); 1] = [(crate::enemy_souls::LOGIC, crate::enemy_souls::MODE_REGIONAL)];
        let none: WO = ww(&d, &[]).unwrap();
        let reg: WO = ww(&d, &reg_on).unwrap();
        for (loc, same) in [
            ("Market 5 Big Poes", false),
            ("LW Skull Kid", false),
            ("KF GS Know It All House", false),
            ("DMC Hammer Grotto Chest", false),
            ("Colossus Grotto Beamos Chest", false),
            ("GV Octorok Grotto Chest", false),
            ("HF Storms Grotto Near Kakariko Redead Chest", false),
            ("SFM Wolfos Grotto Chest", false),
            ("KF Storms Grotto Chest", true),
        ] {
            let i: usize = none.loc(loc).unwrap();
            let j: usize = reg.loc(loc).unwrap();
            let eq: bool = format!("{:?}", none.locs[i].rule.node) == format!("{:?}", reg.locs[j].rule.node);
            assert_eq!(eq, same, "{loc}");
        }
        let mut unmapped: Vec<JS> = vec![JS::Arr(vec![JS::Obj(vec![
            ("region_name".to_string(), JS::Str("Mystery Unmapped Room".to_string())),
            ("locations".to_string(), JS::Obj(vec![("Mystery Check".to_string(), JS::Str("can_kill_keese".to_string()))])),
        ])])];
        assert!(apply_mode(&mut unmapped, &d, crate::enemy_souls::Mode::Regional).is_err());
    }
}
