use std::collections::{BTreeSet as BS, HashMap as HM};
use std::path::Path as P;
use std::time::{SystemTime as ST, UNIX_EPOCH as EPOCH};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::difficulty::ambush::euler;
use ootrr_core::enemy_rando::crowd as ec;
use ootrr_core::enemy_rando::data as ed;
use ootrr_core::difficulty::ground::{self, Ground};
use ootrr_core::difficulty::horde::{self, Ask as HAsk, Plan, SHARES, Spot};
use ootrr_core::difficulty::moving_ground::Movers;
use ootrr_core::difficulty::one_spot::{r3, spot_for};
use ootrr_core::custom_enemies::tektites::worn;
use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::romfs::Romfs;

use crate::cli::{Ask, No, Said, Shelf, said};
use crate::diff::{KINDS, hash_of};
use crate::opts::Opts;
use crate::library::Library;
use crate::maps::{Def, vec3};
use crate::names::Names;
use crate::place::{age_of, base_of};

pub const TIMES: usize = 10;
pub const HORDE: &str = "extra/horde/";
pub const OTHERS: [&str; 2] = ["hand", "special"];
pub const MOST: usize = 100_000;

pub struct Job {
    pub variant: String,
    pub target: Option<usize>,
    pub seed: String,
    pub stamp: String,
}

pub struct Out {
    pub summary: Json,
    pub batch: Json,
}

fn text<'a>(r: &'a Json, k: &str) -> &'a str {
    r.get(k).and_then(Json::as_str).unwrap_or("")
}

fn age(r: &Json) -> &str {
    r.get("age").and_then(Json::as_str).unwrap_or("both")
}

pub fn covers(row: &str, age: &str) -> bool {
    row == age || row == "both" || age == "both"
}

pub fn mine(r: &Json, base: &str, age: &str) -> bool {
    text(r, "origin") == "generated" && text(r, "map") == base && self::age(r) == age
}

pub fn other(r: &Json, base: &str, age: &str) -> bool {
    OTHERS.contains(&text(r, "origin")) && text(r, "map") == base && covers(self::age(r), age)
}

pub fn random_count(target: usize, goal: usize, hand: usize, special: usize) -> usize {
    if goal == 0 { 0 } else { target.saturating_sub(goal + hand + special) }
}

pub fn sides(rows: &[Json], base: &str, age: &str) -> Vec<Vec<String>> {
    let each: Vec<&str> = if age == "both" { vec!["child", "adult"] } else { vec![age] };
    each.iter()
        .map(|s| {
            let mut seen: BS<String> = BS::new();
            for r in rows.iter().filter(|r| text(r, "map") == base && !mine(r, base, age) && (self::age(r) == *s || self::age(r) == "both")) {
                seen.extend(ec::loads(text(r, "kind")).into_iter().filter(|k| !k.is_empty()).map(str::to_string));
            }
            seen.into_iter().collect()
        })
        .collect()
}

pub fn rooms(rows: &[Json], base: &str, age: &str) -> Vec<i32> {
    rows.iter().filter(|r| other(r, base, age)).filter_map(|r| r.get("room").and_then(Json::as_i64)).map(|n| n as i32).collect()
}

pub fn skipped(kept: usize) -> String {
    let mut s: String = "the generator skips this map (a town, a peaceful map, a variant of a map, or no walk mesh), so nothing is deleted and nothing placed".to_string();
    if kept > 0 {
        s += &format!(": its {kept} generated rows stay as they are");
    }
    s
}

pub fn ids(kept: &BS<&str>, variant: &str, n: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while out.len() < n {
        i += 1;
        let id: String = format!("{HORDE}{variant}/{i:04}");
        if !kept.contains(id.as_str()) {
            out.push(id);
        }
    }
    out
}

fn num3(p: [f32; 3]) -> Json {
    Json::Arr(p.iter().map(|v| Json::Num(r3(*v as f64))).collect())
}

pub fn row(id: &str, base: &str, age: &str, s: &Spot, spot: Json, stamp: &str) -> Json {
    Json::obj()
        .with("id", id.into())
        .with("hash", Json::Null)
        .with("source", "extra".into())
        .with("origin", "generated".into())
        .with("setting", "more_enemies".into())
        .with("shuffle", Json::Bool(true))
        .with("map", base.into())
        .with("room", s.room.map_or(Json::Null, |r| Json::Int(r as i64)))
        .with("age", age.into())
        .with("kind", worn(&s.gyaml).into())
        .with("scale", Json::Null)
        .with("scope", "enemy".into())
        .with("pos", num3(s.at))
        .with("rot_y", Json::Num(r3(euler(0.0, s.yaw)[1] as f64)))
        .with("spot", spot)
        .with("drop", Json::obj().with("location", Json::Null))
        .with("can_be_swapped", Json::Bool(true))
        .with("always", Json::Bool(false))
        .with("generated", stamp.into())
}

pub fn batch(version: &str, gone: &[(String, Json)], added: Vec<Json>) -> Json {
    let mut ops: Vec<Json> = gone.iter().map(|(id, rev)| Json::obj().with("op", "delete".into()).with("id", id.as_str().into()).with("rev", rev.clone())).collect();
    ops.extend(added.into_iter().map(|r| Json::obj().with("op", "add".into()).with("record", r)));
    Json::obj().with("op", "batch".into()).with("version", version.into()).with("ops", Json::Arr(ops))
}

pub fn shares(m: [usize; 3]) -> String {
    let n: usize = m.iter().sum();
    let pc: Vec<String> = m.iter().map(|v| if n == 0 { "0".to_string() } else { format!("{}", (*v as f64 * 100.0 / n as f64).round()) }).collect();
    format!("{} %", pc.join("/"))
}

pub fn today() -> String {
    let days: i64 = ST::now().duration_since(EPOCH).map(|d| d.as_secs() as i64 / 86400).unwrap_or(0);
    let (y, m, d): (i64, i64, i64) = civil(days);
    format!("generated-{y:04}-{m:02}-{d:02}")
}

pub fn civil(days: i64) -> (i64, i64, i64) {
    let z: i64 = days + 719_468;
    let era: i64 = z.div_euclid(146_097);
    let doe: i64 = z - era * 146_097;
    let yoe: i64 = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy: i64 = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp: i64 = (5 * doy + 2) / 153;
    let d: i64 = doy - (153 * mp + 2) / 5 + 1;
    let m: i64 = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn seed() -> String {
    let t: u128 = ST::now().duration_since(EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("reshuffle-{}", t ^ std::process::id() as u128)
}

fn pos(r: &Json) -> Option<[f32; 3]> {
    let a: &[Json] = r.get("pos").and_then(Json::as_arr).filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
}

pub fn goal(lib: &mut Library, variant: &str, rows: &[Json], not_goal: &BS<String>) -> Res<Vec<[f32; 3]>> {
    let d: Def = lib.def(variant)?;
    let by: HM<String, &Json> = rows.iter().filter_map(|r| Some((r.get("hash").and_then(Json::as_str)?.to_lowercase(), r))).collect();
    let mut out: Vec<[f32; 3]> = Vec::new();
    for k in KINDS {
        let Some(b) = lib.fs.read_opt(&d.banc_rel(k))? else {
            continue;
        };
        let doc: Node = Byml::view(&lib.fs.unpack(&b)?)?;
        for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            let Some(gy) = a.get("Gyaml").and_then(Node::as_str) else {
                continue;
            };
            if !gy.starts_with("Enemy_") {
                continue;
            }
            let hex: String = format!("{:016x}", hash_of(a).unwrap_or(0));
            if crate::tables::in_goal(by.get(&hex).copied(), gy, not_goal) {
                let p: [f64; 3] = vec3(a.get("Translate")).unwrap_or([0.0; 3]);
                out.push(p.map(|v| v as f32));
            }
        }
    }
    Ok(out)
}

pub fn short_why(count: usize, room: usize, short: usize) -> Option<&'static str> {
    if short == 0 {
        None
    } else if room < count {
        Some("the generator's caps are full (its area caps and 900 a map)")
    } else {
        Some("no free spot was found in the generator's tries (its spot rules, normal spacing and area-scaled room cap, min 12)")
    }
}

fn floor_pt(s: &Spot) -> [f64; 3] {
    [s.at[0] as f64, s.floor as f64, s.at[2] as f64]
}

pub fn plan(lib: &mut Library, names: &Names, rf: &mut Romfs, data: &P, listed: &Json, job: &Job) -> Res<Out> {
    let rows: &[Json] = listed.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
    let version: &str = listed.get("version").and_then(Json::as_str).unwrap_or("");
    let revs: Option<&Json> = listed.get("revs");
    let v: &str = job.variant.as_str();
    let (base, age): (&str, &str) = (base_of(v), age_of(v));
    let not_goal: BS<String> = crate::tables::not_goal(data);
    let goal: Vec<[f32; 3]> = goal(lib, v, rows, &not_goal)?;
    let hand: usize = rows.iter().filter(|r| other(r, base, age) && text(r, "origin") == "hand").count();
    let special: usize = rows.iter().filter(|r| other(r, base, age) && text(r, "origin") == "special").count();
    let others: Vec<[f32; 3]> = rows.iter().filter(|r| other(r, base, age)).filter_map(pos).collect();
    let gone: Vec<(String, Json)> = rows.iter().filter(|r| mine(r, base, age)).map(|r| (text(r, "id").to_string(), revs.and_then(|x| x.get(text(r, "id"))).cloned().unwrap_or(Json::Null))).collect();
    let target: usize = job.target.unwrap_or(TIMES * goal.len());
    let count: usize = random_count(target, goal.len(), hand, special);
    let mut notes: Vec<String> = Vec::new();
    let mut moving_checked: bool = false;
    let mut water_checked: bool = false;
    let mut skips: bool = false;
    let p: Option<Plan> = if count == 0 {
        if goal.is_empty() {
            notes.push("no vanilla enemy of this map and age is in the goal, so it gets no generated enemies".to_string());
        } else {
            let probe: HAsk = HAsk { count: 1, goal: goal.clone(), others: Vec::new(), rooms: rooms(rows, base, age), sides: sides(rows, base, age), water: Vec::new() };
            let none = |_: &str| -> Option<Vec<u8>> { None };
            skips = horde::reshuffle(rf, &none, v, &job.seed, &probe, None, None)?.is_none();
        }
        None
    } else {
        let mv: Option<Movers> = match crate::movers::of_map(lib, v) {
            Ok((m, _)) => {
                moving_checked = true;
                Some(m)
            }
            Err(e) => {
                notes.push(format!("{} ({e})", crate::movers::NOT_CHECKED));
                None
            }
        };
        let pool: Option<crate::water::Pool> = match crate::water::pool(lib, v) {
            Ok(w) => {
                water_checked = true;
                Some(w)
            }
            Err(e) => {
                notes.push(format!("water was not checked ({e})"));
                None
            }
        };
        let water: Vec<[f32; 3]> = pool.as_ref().map_or_else(Vec::new, crate::water::Pool::surface_samples);
        let ask: HAsk = HAsk { count, goal: goal.clone(), others, rooms: rooms(rows, base, age), sides: sides(rows, base, age), water };
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let under = |p: [f32; 3]| -> bool { pool.as_ref().is_some_and(|w| w.under_water([p[0] as f64, p[1] as f64, p[2] as f64])) };
        let under_fn: Option<&horde::UnderWater> = pool.as_ref().map(|_| &under as &horde::UnderWater);
        horde::reshuffle(rf, &none, v, &job.seed, &ask, mv.as_ref(), under_fn)?
    };
    let skip_kept: usize = gone.len();
    let skips: bool = skips || (p.is_none() && count > 0);
    let gone: Vec<(String, Json)> = if skips { Vec::new() } else { gone };
    let g: Option<Ground> = if p.is_some() { ground::load(rf, v)? } else { None };
    let d: &ed::Data = ed::data()?;
    let gone_ids: BS<&str> = gone.iter().map(|x| x.0.as_str()).collect();
    let kept: BS<&str> = rows.iter().map(|r| text(r, "id")).filter(|id| !gone_ids.contains(id)).collect();
    let spots: Vec<&Spot> = p.as_ref().map(|p| p.spots.iter().collect()).unwrap_or_default();
    let mut fit: Vec<(&Spot, Json)> = Vec::new();
    let mut no_spot: usize = 0;
    for s in spots {
        match d.kind(&s.gyaml).and_then(|k| spot_for(k, s.at, g.as_ref())) {
            Some(j) => fit.push((s, j)),
            None => no_spot += 1,
        }
    }
    let names_of: Vec<String> = ids(&kept, v, fit.len());
    let mut placed: [usize; 3] = [0; 3];
    let mut added: Vec<Json> = Vec::new();
    for ((s, spot), id) in fit.iter().zip(&names_of) {
        placed[horde::share_of(s.class)] += 1;
        added.push(row(id, base, age, s, spot.clone(), &job.stamp));
    }
    let dry: Vec<[f64; 3]> = fit.iter().filter(|(s, _)| horde::share_of(s.class) != 2).map(|(s, _)| floor_pt(s)).collect();
    let mut refused: Json = Json::obj();
    let mut refused_n: usize = 0;
    if !dry.is_empty() {
        match crate::spots::refusals(lib, names, v, &dry) {
            Ok(by) => {
                for (why, n) in by {
                    refused_n += n;
                    refused.put(why, Json::Int(n as i64));
                }
            }
            Err(e) => notes.push(format!("the spot check could not run: {e}")),
        }
    }
    let moving: usize = p.as_ref().map_or(0, |p| p.moving);
    let underwater: usize = p.as_ref().map_or(0, |p| p.underwater);
    let van: [usize; 3] = p.as_ref().map(|p| p.mix.vanilla).unwrap_or([0; 3]);
    let mut line: String = format!("{v}: deleted {}, placed {} of {count}", gone.len(), added.len());
    line += &format!(" (target {target}, minus {} in goal, {hand} hand, {special} special)", goal.len());
    if p.is_some() {
        line += &if moving_checked { format!(". {moving} tries refused by the moving-surface rule on the 1 map checked") } else { format!(". {}", crate::movers::NOT_CHECKED) };
        if water_checked {
            line += &format!(", {underwater} underwater");
        }
        line += &format!(". Vanilla {}, placed {} ({})", shares(van), shares(placed), SHARES.join("/"));
    }
    let room: usize = p.as_ref().map_or(0, |p| p.target);
    let short: usize = count.saturating_sub(added.len() + no_spot);
    if let Some(why) = short_why(count, room, short).filter(|_| p.is_some()) {
        line += &format!(". {short} not placed, {why}");
    }
    if no_spot > 0 {
        line += &format!(". {no_spot} left out, no spot could be measured");
    }
    if refused_n > 0 {
        line += &format!(". The spot rule of Place would refuse {refused_n} of the {} floor points placed", dry.len());
    }
    if skips {
        line += &format!(". {}", skipped(skip_kept));
    }
    let mut caps: Json = Json::obj();
    if let Some(p) = &p {
        for (r, c) in &p.room_caps {
            caps.put(&r.to_string(), Json::Int(*c as i64));
        }
    }
    let mix: Json = Json::obj().with("vanilla", Json::Arr(van.iter().map(|n| Json::Int(*n as i64)).collect())).with("placed", Json::Arr(placed.iter().map(|n| Json::Int(*n as i64)).collect())).with("closed", Json::Arr(p.as_ref().map(|p| p.mix.closed).unwrap_or([false; 3]).iter().map(|b| Json::Bool(*b)).collect()));
    let summary: Json = Json::obj()
        .with("map", v.into())
        .with("base", base.into())
        .with("age", age.into())
        .with("target", Json::Int(target as i64))
        .with("in_goal", Json::Int(goal.len() as i64))
        .with("hand", Json::Int(hand as i64))
        .with("special", Json::Int(special as i64))
        .with("random", Json::Int(count as i64))
        .with("deleted", Json::Int(gone.len() as i64))
        .with("placed", Json::Int(added.len() as i64))
        .with("room", Json::Int(room as i64))
        .with("room_caps", caps)
        .with("moving_checked", moving_checked.into())
        .with("refused_moving", Json::Int(moving as i64))
        .with("water_checked", water_checked.into())
        .with("refused_underwater", Json::Int(underwater as i64))
        .with("no_spot", Json::Int(no_spot as i64))
        .with("mix", mix)
        .with("spot_refused", Json::obj().with("checked", Json::Int(dry.len() as i64)).with("refused", Json::Int(refused_n as i64)).with("why", refused))
        .with("seed", job.seed.as_str().into())
        .with("line", line.as_str().into())
        .with("notes", Json::strs(notes.iter().map(String::as_str)));
    Ok(Out { summary, batch: batch(version, &gone, added) })
}

pub fn variants(defs: &[Def]) -> Vec<String> {
    let mut by: HM<(&str, &str), &str> = HM::new();
    for d in defs {
        let k: (&str, &str) = (base_of(&d.base), age_of(&d.base));
        let e: &mut &str = by.entry(k).or_insert(d.base.as_str());
        if (d.base.len(), d.base.as_str()) < (e.len(), *e) {
            *e = d.base.as_str();
        }
    }
    let aged: BS<&str> = by.keys().filter(|k| k.1 != "both").map(|k| k.0).collect();
    let mut out: Vec<String> = by.iter().filter(|(k, _)| k.1 != "both" || !aged.contains(k.0)).map(|(_, v)| v.to_string()).collect();
    out.sort();
    out
}

fn num(j: &Json, k: &str) -> usize {
    j.get(k).and_then(Json::as_i64).unwrap_or(0).max(0) as usize
}

pub const SUMS: [&str; 10] = ["in_goal", "hand", "special", "random", "deleted", "placed", "refused_moving", "refused_underwater", "no_spot", "spot_refused"];

pub fn left(rows: &[Json], maps: &[String]) -> usize {
    let seen: BS<(&str, &str)> = maps.iter().map(|v| (base_of(v), age_of(v))).collect();
    rows.iter().filter(|r| text(r, "origin") == "generated" && !seen.contains(&(text(r, "map"), age(r)))).count()
}

pub fn every(lib: &mut Library, names: &Names, rf: &mut Romfs, data: &P, listed: &Json, maps: &[String], seed: &str, stamp: &str) -> Res<Out> {
    let rows: &[Json] = listed.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
    let version: &str = listed.get("version").and_then(Json::as_str).unwrap_or("");
    let mut ops: Vec<Json> = Vec::new();
    let mut each: Vec<Json> = Vec::new();
    let mut sums: [usize; 10] = [0; 10];
    let mut mix: [[usize; 3]; 2] = [[0; 3]; 2];
    let mut unchecked: Vec<String> = Vec::new();
    for v in maps {
        let job: Job = Job { variant: v.clone(), target: None, seed: format!("{seed}/{v}"), stamp: stamp.to_string() };
        let out: Out = plan(lib, names, rf, data, listed, &job)?;
        ops.extend(out.batch.get("ops").and_then(Json::as_arr).unwrap_or(&[]).iter().cloned());
        let sm: &Json = &out.summary;
        for (i, k) in SUMS.iter().enumerate() {
            sums[i] += if *k == "spot_refused" { sm.get(k).map_or(0, |x| num(x, "refused")) } else { num(sm, k) };
        }
        for (i, k) in ["vanilla", "placed"].iter().enumerate() {
            let m: &[Json] = sm.get("mix").and_then(|x| x.get(k)).and_then(Json::as_arr).unwrap_or(&[]);
            for (j, n) in m.iter().take(3).enumerate() {
                mix[i][j] += n.as_i64().unwrap_or(0).max(0) as usize;
            }
        }
        if num(sm, "placed") > 0 && (sm.get("moving_checked") != Some(&Json::Bool(true)) || sm.get("water_checked") != Some(&Json::Bool(true))) {
            unchecked.push(v.clone());
        }
        each.push(out.summary);
    }
    let kept: usize = left(rows, maps);
    let mut line: String = format!("{} maps and ages: deleted {}, placed {} of {}", maps.len(), sums[4], sums[5], sums[3]);
    line += &format!(". {} tries refused by the moving-surface rule, {} underwater", sums[6], sums[7]);
    if !unchecked.is_empty() {
        line += &format!(", not checked on {}", unchecked.join(", "));
    }
    line += &format!(". Vanilla {}, placed {} ({})", shares(mix[0]), shares(mix[1]), SHARES.join("/"));
    if kept > 0 {
        line += &format!(". {kept} generated rows left alone, their map and age is none of these");
    }
    let mut total: Json = Json::obj();
    for (i, k) in SUMS.iter().enumerate() {
        total.put(k, Json::Int(sums[i] as i64));
    }
    let summary: Json = Json::obj()
        .with("line", line.as_str().into())
        .with("seed", seed.into())
        .with("total", total.with("left", Json::Int(kept as i64)))
        .with("unchecked", Json::strs(unchecked.iter().map(String::as_str)))
        .with("maps", Json::Arr(each));
    Ok(Out { summary, batch: Json::obj().with("op", "batch".into()).with("version", version.into()).with("ops", Json::Arr(ops)) })
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let f: &P = o.placements.as_deref().ok_or_else(|| No::from("reshuffle needs --placements <enemy_placements.json>, the file it changes".to_string()))?;
    if o.update.is_some() {
        return Err(No::from("reshuffle reads the game from one folder or package: leave out --update".to_string()));
    }
    if o.all == !o.words.is_empty() {
        return Err(No::from("usage: reshuffle <map>, or reshuffle --all".to_string()));
    }
    if o.all && o.target.is_some() {
        return Err(No::from("reshuffle --all gives every map its default target: leave out --target".to_string()));
    }
    let data: &P = f.parent().ok_or_else(|| No::from(format!("{} has no folder", f.display())))?;
    let listed: Json = crate::placements::list(f, None).map_err(|e| No::from(e.msg))?;
    let mut rf: Romfs = Romfs::open(&o.home().map_err(No::from)?)?;
    let sd: String = o.seed.clone().unwrap_or_else(seed);
    let out: Out = if o.all {
        let maps: Vec<String> = variants(&s.lib.defs);
        every(&mut s.lib, &s.names, &mut rf, data, &listed, &maps, &sd, &today())?
    } else {
        let job: Job = Job { variant: s.map(&o.words[0])?, target: o.target, seed: sd, stamp: today() };
        plan(&mut s.lib, &s.names, &mut rf, data, &listed, &job)?
    };
    let checked: Json = crate::origin::batch(f, &out.batch).map_err(|e| No::from(e.msg))?;
    let done: Json = crate::placements::edit(f, &checked).map_err(|e| No::from(e.msg))?;
    said(out.summary.with("version", done.get("version").cloned().unwrap_or(Json::Null)).with("file", f.display().to_string().as_str().into()), true)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as BM;
    use std::fs;
    use std::path::PathBuf as PB;

    use ootrr_core::difficulty::horde::Class;
    use ootrr_core::json;

    use super::*;
    use crate::placements;

    fn counts(rows: &[Json]) -> BM<String, usize> {
        let mut by: BM<String, usize> = BM::new();
        for r in rows {
            *by.entry(format!("{}|{}|{}", text(r, "origin"), text(r, "map"), age(r))).or_insert(0) += 1;
        }
        by
    }

    fn rec(s: &str) -> Json {
        json::parse(s).unwrap()
    }

    fn r(id: &str, origin: &str, map: &str, age: &str, kind: &str) -> Json {
        rec(&format!(r#"{{"id":"{id}","origin":"{origin}","map":"{map}","age":"{age}","kind":"{kind}","pos":[1.5,2.0,3.0]}}"#))
    }

    fn rows() -> Vec<Json> {
        vec![
            r("v1", "vanilla", "LostWood", "adult", "Enemy_Wolfos"),
            r("extra/horde/LostWood_Adult/0001", "generated", "LostWood", "adult", "Enemy_Keese"),
            r("extra/horde/LostWood_Adult/0002", "hand", "LostWood", "adult", "Enemy_Stalfos"),
            r("extra/horde/LostWood_Adult/0003", "generated", "LostWood", "adult", "Enemy_Octorok"),
            r("extra/horde/LostWood_Child/0001", "generated", "LostWood", "child", "Enemy_Keese"),
            r("s1", "special", "LostWood", "both", "Enemy_DeadHand"),
            r("extra/horde/Graveyard_Adult/0001", "generated", "Graveyard", "adult", "Enemy_Keese"),
        ]
    }

    fn spot(at: [f32; 3]) -> Spot {
        Spot { map: "LostWood_Adult".into(), file: String::new(), gyaml: "Enemy_Wolfos".into(), class: Class::Flat, at, yaw: 1.0, room: Some(3), floor: at[1], safe: 9.0, area: 0, why: "open ground (own kind)", hash: 7 }
    }

    #[test]
    fn reshuffle_counts_the_target_minus_in_goal_hand_and_special_and_none_without_in_goal() {
        assert_eq!(random_count(860, 86, 3, 1), 770);
        assert_eq!(random_count(10, 86, 3, 1), 0);
        assert_eq!(random_count(500, 0, 0, 0), 0);
        assert_eq!(random_count(0, 0, 4, 2), 0);
        assert_eq!(short_why(333, 270, 63), Some("the generator's caps are full (its area caps and 900 a map)"));
        assert_eq!(short_why(333, 333, 2), Some("no free spot was found in the generator's tries (its spot rules, normal spacing and area-scaled room cap, min 12)"));
        assert_eq!(short_why(333, 270, 0), None);
        let rs: Vec<Json> = rows();
        assert_eq!(rs.iter().filter(|x| other(x, "LostWood", "adult")).count(), 2);
        assert_eq!(rs.iter().filter(|x| other(x, "LostWood", "child")).count(), 1);
    }

    #[test]
    fn reshuffle_touches_only_the_generated_rows_of_its_own_map_and_age() {
        let rs: Vec<Json> = rows();
        let mut mov: Vec<Json> = rows();
        mov[1].put("origin", "hand".into());
        let ids: Vec<&str> = rs.iter().filter(|x| mine(x, "LostWood", "adult")).map(|x| text(x, "id")).collect();
        assert_eq!(ids, ["extra/horde/LostWood_Adult/0001", "extra/horde/LostWood_Adult/0003"]);
        assert!(rs.iter().filter(|x| mine(x, "LostWood", "adult")).all(|x| text(x, "origin") == "generated" && age(x) == "adult" && text(x, "map") == "LostWood"));
        assert_eq!(mov.iter().filter(|x| mine(x, "LostWood", "adult")).count(), 1);
        let kept: BS<&str> = rs.iter().map(|x| text(x, "id")).filter(|i| !ids.contains(i)).collect();
        assert_eq!(super::ids(&kept, "LostWood_Adult", 3), ["extra/horde/LostWood_Adult/0001", "extra/horde/LostWood_Adult/0003", "extra/horde/LostWood_Adult/0004"]);
        let sides: Vec<Vec<String>> = sides(&rs, "LostWood", "adult");
        assert_eq!(sides.len(), 1);
        assert!(sides[0].contains(&"Enemy_Stalfos".to_string()) && sides[0].contains(&"Enemy_DeadHand_Hand".to_string()));
        assert!(!sides[0].contains(&"Enemy_Octorok".to_string()), "a row the reshuffle deletes holds no kind");
        assert_eq!(super::sides(&rs, "DodongoCavern", "both").len(), 2);
    }

    #[test]
    fn reshuffle_rows_are_written_the_way_gen_extra_enemies_writes_them() {
        let j: Json = row("extra/horde/LostWood_Adult/0001", "LostWood", "adult", &spot([1.23456, 2.0, -3.0]), rec(r#"{"offers":[],"offers_from":"point"}"#), "generated-2026-12-10");
        let keys: Vec<&str> = j.as_obj().unwrap().iter().map(|e| e.0.as_str()).collect();
        assert_eq!(keys, ["id", "hash", "source", "origin", "setting", "shuffle", "map", "room", "age", "kind", "scale", "scope", "pos", "rot_y", "spot", "drop", "can_be_swapped", "always", "generated"]);
        assert_eq!(j.get("pos"), Some(&Json::Arr(vec![Json::Num(1.235), Json::Num(2.0), Json::Num(-3.0)])));
        assert_eq!((text(&j, "origin"), text(&j, "source"), j.get("room")), ("generated", "extra", Some(&Json::Int(3))));
        assert!(text(&j, "id").starts_with(HORDE));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_797), (2026, 12, 10));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(shares([70, 25, 5]), "70/25/5 %");
        assert_eq!(shares([0, 0, 0]), "0/0/0 %");
    }

    fn def(base: &str, body: &str, variant: bool) -> Def {
        Def { base: base.into(), area: "A".into(), body: body.into(), tiles: BS::new(), variant }
    }

    #[test]
    fn reshuffle_all_takes_each_age_of_a_map_once_and_never_its_shared_body() {
        let defs: Vec<Def> = vec![
            def("DodongoCavern", "DodongoCavern", false),
            def("HyruleField_Adult", "HyruleField_Adult", false),
            def("HyruleField_Adult_WithLakeHyliaDrained", "HyruleField_Adult", true),
            def("GerudoValley_Adult_FixedBridge", "GerudoValley_Adult", true),
            def("GerudoValley_Adult", "GerudoValley_Adult", false),
            def("LostWood", "LostWood", false),
            def("LostWood_Adult", "LostWood", true),
            def("LostWood_Child", "LostWood", true),
        ];
        let maps: Vec<String> = variants(&defs);
        assert_eq!(maps, ["DodongoCavern", "GerudoValley_Adult", "HyruleField_Adult", "LostWood_Adult", "LostWood_Child"], "one map per map and age, the plain name, the way the generator names its rows");
        let rs: Vec<Json> = rows();
        assert_eq!(left(&rs, &maps), 1, "Graveyard's generated row is no map of the list");
        let mut more: Vec<Json> = rows();
        more.push(r("x", "generated", "LostWood", "both", "Enemy_Keese"));
        assert_eq!(left(&more, &maps), 2, "a row of age both on a map with an age each is left");
        assert_eq!(left(&rs, &["LostWood_Adult".to_string(), "LostWood_Child".to_string(), "Graveyard_Adult".to_string()]), 0);
    }

    fn file(rs: &[Json]) -> String {
        let body: Vec<String> = rs.iter().map(|x| format!(" {}", crate::records::record_text(x, "\r\n"))).collect();
        format!("[\r\n{}\r\n]\r\n", body.join(",\r\n"))
    }

    fn dir(n: &str, text: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-reshuffle-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(placements::path(&d), text).unwrap();
        d
    }

    fn undo(done: &Json, version: &str) -> Json {
        let mut ops: Vec<Json> = done.get("added").and_then(Json::as_arr).unwrap().iter().map(|a| Json::obj().with("op", "delete".into()).with("id", a.get("id").unwrap().clone()).with("rev", a.get("rev").unwrap().clone())).collect();
        for g in done.get("deleted").and_then(Json::as_arr).unwrap().iter().rev() {
            ops.push(Json::obj().with("op", "add".into()).with("index", g.get("index").unwrap().clone()).with("raw", g.get("text").unwrap().clone()));
        }
        Json::obj().with("op", "batch".into()).with("version", version.into()).with("ops", Json::Arr(ops))
    }

    #[test]
    fn reshuffle_is_one_batch_write_and_one_undo_restores_the_file_byte_for_byte() {
        let rs: Vec<Json> = rows();
        let t: String = file(&rs);
        let d: PB = dir("batch", &t);
        let p: PB = placements::path(&d);
        let listed: Json = placements::list(&p, None).unwrap();
        let rv = |id: &str| listed.get("revs").and_then(|x| x.get(id)).cloned().unwrap();
        let gone: Vec<(String, Json)> = rs.iter().filter(|x| mine(x, "LostWood", "adult")).map(|x| (text(x, "id").to_string(), rv(text(x, "id")))).collect();
        let kept: BS<&str> = rs.iter().map(|x| text(x, "id")).filter(|i| !gone.iter().any(|g| g.0 == *i)).collect();
        let new: Vec<Json> = super::ids(&kept, "LostWood_Adult", 3).iter().enumerate().map(|(i, id)| row(id, "LostWood", "adult", &spot([i as f32, 1.0, 2.0]), rec(r#"{"offers_from":"point"}"#), "generated-2026-12-10")).collect();
        let body: Json = batch(listed.get("version").and_then(Json::as_str).unwrap(), &gone, new);
        let before: BM<String, usize> = counts(&rs);
        let done: Json = placements::edit(&p, &body).unwrap();
        let after: Json = placements::list(&p, None).unwrap();
        let now: &[Json] = after.get("placements").and_then(Json::as_arr).unwrap();
        let moved: BM<String, usize> = counts(now);
        for (k, n) in &before {
            if k != "generated|LostWood|adult" {
                assert_eq!(moved.get(k), Some(n), "{k}");
            }
        }
        assert_eq!(moved.get("generated|LostWood|adult"), Some(&3));
        for x in rs.iter().filter(|x| !mine(x, "LostWood", "adult")) {
            assert!(now.contains(x), "{} was changed", text(x, "id"));
        }
        assert_eq!(done.get("deleted").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        let v: &str = after.get("version").and_then(Json::as_str).unwrap();
        let back: Json = placements::edit(&p, &undo(&done, v)).unwrap();
        assert_eq!(back.get("changed"), Some(&Json::Bool(true)));
        assert_eq!(fs::read_to_string(&p).unwrap(), t);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn reshuffle_a_batch_is_refused_whole_when_one_edit_fails() {
        let rs: Vec<Json> = rows();
        let t: String = file(&rs);
        let d: PB = dir("refused", &t);
        let p: PB = placements::path(&d);
        let v: String = placements::list(&p, None).unwrap().get("version").and_then(Json::as_str).unwrap().to_string();
        let bad: Json = batch(&v, &[("extra/horde/LostWood_Adult/0001".to_string(), Json::Null), ("nope".to_string(), Json::Null)], Vec::new());
        let f = placements::edit(&p, &bad).unwrap_err();
        assert!(f.status == 404 && f.msg.contains("edit 2 of the batch"), "{f:?}");
        let dup: Json = batch(&v, &[], vec![rec(r#"{"id":"s1"}"#)]);
        assert_eq!(placements::edit(&p, &dup).unwrap_err().status, 409);
        let upd: Json = rec(&format!(r#"{{"op":"batch","version":"{v}","ops":[{{"op":"update","id":"s1"}}]}}"#));
        assert_eq!(placements::edit(&p, &upd).unwrap_err().status, 400);
        assert_eq!(fs::read_to_string(&p).unwrap(), t);
        fs::write(&p, t.replace(",\r\n {", ",\r\n\r\n {")).unwrap();
        assert_eq!(placements::edit(&p, &batch(&v, &[], Vec::new())).unwrap_err().status, 422);
        fs::remove_dir_all(&d).unwrap();
    }

    struct Game {
        lib: Library,
        names: Names,
        rf: Romfs,
    }

    fn game() -> Option<Game> {
        let root: String = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty())?;
        let home: &P = P::new(&root);
        let lib: Library = Library::open(crate::files::Files::folder(home).unwrap(), Vec::new()).unwrap();
        Some(Game { lib, names: Names::load().unwrap(), rf: Romfs::open(home).unwrap() })
    }

    fn at(id: &str, origin: &str, map: &str, age: &str, room: Option<i64>, p: &Json) -> Json {
        let mut x: Json = r(id, origin, map, age, "Enemy_Stalfos");
        x.put("pos", p.clone());
        x.put("room", room.map_or(Json::Null, Json::Int));
        x
    }

    fn planned(g: &mut Game, rs: &[Json], tag: &str, variant: &str) -> Out {
        planned_to(g, rs, tag, variant, None)
    }

    fn planned_to(g: &mut Game, rs: &[Json], tag: &str, variant: &str, target: Option<usize>) -> Out {
        let d: PB = dir(tag, &file(rs));
        let listed: Json = placements::list(&placements::path(&d), None).unwrap();
        let job: Job = Job { variant: variant.to_string(), target, seed: format!("test/{variant}"), stamp: "generated-2026-12-10".to_string() };
        let out: Out = plan(&mut g.lib, &g.names, &mut g.rf, &d.join("data"), &listed, &job).unwrap();
        fs::remove_dir_all(&d).unwrap();
        out
    }

    fn ops<'a>(b: &'a Json, op: &str) -> Vec<&'a Json> {
        b.get("ops").and_then(Json::as_arr).unwrap().iter().filter(|o| text(o, "op") == op).collect()
    }

    fn xyz(r: &Json) -> [f32; 3] {
        pos(r).unwrap()
    }

    fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn per_room(rows: &[&Json]) -> BM<(String, i64), usize> {
        let mut by: BM<(String, i64), usize> = BM::new();
        for x in rows {
            if let Some(n) = x.get("room").and_then(Json::as_i64) {
                *by.entry((text(x, "map").to_string(), n)).or_insert(0) += 1;
            }
        }
        by
    }

    fn cap_of(summary: &Json, room: i64) -> usize {
        summary.get("room_caps").and_then(|c| c.get(&room.to_string())).and_then(Json::as_i64).map_or(horde::ROOM_CAP, |n| n as usize)
    }

    #[test]
    fn reshuffle_deletes_nothing_on_a_map_the_generator_skips_and_says_why() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        for (v, base, age) in [("HyruleField_Adult_WithLakeHyliaDrained", "HyruleField", "adult"), ("GerudoValley_Adult_FixedBridge", "GerudoValley", "adult"), ("GerudoTrainingGround", "GerudoTrainingGround", "both")] {
            let rs: Vec<Json> = vec![r("g1", "generated", base, age, "Enemy_Keese"), r("g2", "generated", base, age, "Enemy_Wolfos"), r("h1", "hand", base, age, "Enemy_Stalfos")];
            let out: Out = planned(&mut g, &rs, "skip", v);
            let line: &str = text(&out.summary, "line");
            println!("{line}");
            assert!(num(&out.summary, "random") > 0, "{v}: the test needs a map that asks for enemies");
            assert!(ops(&out.batch, "delete").is_empty() && ops(&out.batch, "add").is_empty(), "{v}: {line}");
            assert_eq!(num(&out.summary, "deleted"), 0, "{v}");
            assert!(line.contains("the generator skips this map") && line.contains("nothing is deleted") && line.contains("its 2 generated rows stay"), "{v}: {line}");
            let full: Out = planned_to(&mut g, &rs, "skip0", v, Some(1));
            let line0: &str = text(&full.summary, "line");
            println!("{line0}");
            assert_eq!(num(&full.summary, "random"), 0, "{v}: the test needs a map with nothing left to ask for");
            assert!(ops(&full.batch, "delete").is_empty() && ops(&full.batch, "add").is_empty(), "{v}: {line0}");
            assert_eq!(num(&full.summary, "deleted"), 0, "{v}");
            assert!(line0.contains("the generator skips this map") && line0.contains("its 2 generated rows stay"), "{v}: {line0}");
        }
    }

    #[test]
    fn reshuffle_plan_deletes_only_its_own_generated_rows_and_keeps_room_caps_and_spacing() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let map: &str = "FireTemple";
        let mut rs: Vec<Json> = vec![r("extra/horde/FireTemple/0001", "generated", map, "both", "Enemy_Keese"), r("extra/horde/FireTemple/0002", "generated", map, "both", "Enemy_Keese"), r("v1", "vanilla", map, "both", "Enemy_Keese"), r("extra/horde/LostWood_Adult/0001", "generated", "LostWood", "adult", "Enemy_Keese")];
        let first: Out = planned(&mut g, &rs, "plan1", map);
        let added: Vec<Json> = ops(&first.batch, "add").iter().map(|o| o.get("record").unwrap().clone()).collect();
        let busy: BM<(String, i64), usize> = per_room(&added.iter().collect::<Vec<&Json>>());
        let (room, n): (i64, usize) = busy.iter().map(|(k, n)| (k.1, *n)).max_by_key(|x| x.1).unwrap();
        println!("{map}: first plan placed {}, busiest room {room} holds {n}", added.len());
        let fixed: Vec<&Json> = added.iter().filter(|x| x.get("room").and_then(Json::as_i64) == Some(room)).take(8).collect();
        for (i, x) in fixed.iter().enumerate() {
            let origin: &str = if i % 2 == 0 { "hand" } else { "special" };
            rs.push(at(&format!("{origin}{i}"), origin, map, "both", Some(room), x.get("pos").unwrap()));
        }
        let out: Out = planned(&mut g, &rs, "plan2", map);
        let gone: BS<&str> = ops(&out.batch, "delete").iter().map(|o| text(o, "id")).collect();
        let mine: BS<&str> = rs.iter().filter(|x| text(x, "origin") == "generated" && text(x, "map") == map).map(|x| text(x, "id")).collect();
        assert_eq!(gone, mine, "deletes are exactly the generated rows of {map} and its age");
        let adds: Vec<&Json> = ops(&out.batch, "add").iter().map(|o| o.get("record").unwrap()).collect();
        assert!(!adds.is_empty());
        let kept: BS<&str> = rs.iter().map(|x| text(x, "id")).filter(|i| !gone.contains(i)).collect();
        for a in &adds {
            assert_eq!((text(a, "map"), age(a), text(a, "origin")), (map, "both", "generated"), "{}", text(a, "id"));
            assert!(!kept.contains(text(a, "id")), "{} takes a kept id", text(a, "id"));
        }
        let min_gap: f32 = horde::SPREAD_STAGES.last().unwrap().0;
        let others: Vec<&Json> = rs.iter().filter(|x| OTHERS.contains(&text(x, "origin"))).collect();
        let near: usize = adds.iter().filter(|a| others.iter().any(|o| far(xyz(a), xyz(o)) < min_gap)).count();
        let all: Vec<&Json> = adds.iter().copied().chain(others.iter().copied()).collect();
        let full: Vec<((String, i64), usize)> = per_room(&all).into_iter().filter(|x| x.1 > cap_of(&out.summary, x.0.1)).collect();
        println!("{map}: placed {}, {} hand and special in room {room}, rooms over cap: {full:?}, new rows within {min_gap} u of a hand or special row: {near}", adds.len(), others.len());
        assert!(out.summary.get("room_caps").and_then(Json::as_obj).is_some_and(|c| c.iter().any(|(_, v)| v.as_i64().is_some_and(|x| x as usize > horde::ROOM_CAP))));
        assert!(full.is_empty(), "{map}: rooms over cap counting hand and special: {full:?}");
        assert_eq!(near, 0, "{map}: new rows within {min_gap} u of a hand or special row");
        assert!(text(&out.summary, "line").contains(&format!("{} hand, {} special", 4, 4)));
    }

    #[test]
    fn reshuffle_every_map_touches_only_generated_rows_of_the_maps_it_runs() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let maps: Vec<String> = variants(&g.lib.defs);
        let pt: Json = json::parse("[0.0, 0.0, 0.0]").unwrap();
        let mut rs: Vec<Json> = Vec::new();
        for (i, v) in maps.iter().enumerate() {
            let (b, a): (&str, &str) = (base_of(v), age_of(v));
            rs.push(r(&format!("extra/horde/{v}/0001"), "generated", b, a, "Enemy_Keese"));
            rs.push(r(&format!("v{i}"), "vanilla", b, a, "Enemy_Keese"));
            rs.push(at(&format!("h{i}"), "hand", b, a, Some(0), &pt));
        }
        rs.push(r("odd", "generated", "NoSuchMap", "adult", "Enemy_Keese"));
        let d: PB = dir("every", &file(&rs));
        let listed: Json = placements::list(&placements::path(&d), None).unwrap();
        let out: Out = every(&mut g.lib, &g.names, &mut g.rf, &d.join("data"), &listed, &maps, "test-every", "generated-2026-12-10").unwrap();
        fs::remove_dir_all(&d).unwrap();
        let run: BS<(&str, &str)> = maps.iter().map(|v| (base_of(v), age_of(v))).collect();
        let skipped: BS<&str> = out.summary.get("maps").and_then(Json::as_arr).unwrap().iter().filter(|m| text(m, "line").contains("the generator skips this map")).map(|m| text(m, "map")).collect();
        let gone: BS<&str> = ops(&out.batch, "delete").iter().map(|o| text(o, "id")).collect();
        let want: BS<&str> = rs.iter().filter(|x| text(x, "origin") == "generated" && run.contains(&(text(x, "map"), age(x)))).filter(|x| !skipped.iter().any(|v| (base_of(v), age_of(v)) == (text(x, "map"), age(x)))).map(|x| text(x, "id")).collect();
        println!("{} maps, {} skipped, {} deleted, {} added", maps.len(), skipped.len(), gone.len(), ops(&out.batch, "add").len());
        assert_eq!(gone, want, "deletes are the generated rows of the maps run, less the maps the generator skips");
        let adds: Vec<&Json> = ops(&out.batch, "add").iter().map(|o| o.get("record").unwrap()).collect();
        let mut ids: BS<&str> = rs.iter().map(|x| text(x, "id")).filter(|i| !gone.contains(i)).collect();
        for a in &adds {
            assert_eq!(text(a, "origin"), "generated");
            assert!(run.contains(&(text(a, "map"), age(a))), "{} is on no map of the run", text(a, "id"));
            assert!(ids.insert(text(a, "id")), "{} repeats an id", text(a, "id"));
        }
        let mut caps: BM<(String, i64), usize> = BM::new();
        for m in out.summary.get("maps").and_then(Json::as_arr).unwrap() {
            let b: String = text(m, "base").to_string();
            if let Some(rc) = m.get("room_caps").and_then(Json::as_obj) {
                for (k, v) in rc {
                    if let (Ok(rm), Some(n)) = (k.parse::<i64>(), v.as_i64()) {
                        caps.insert((b.clone(), rm), n as usize);
                    }
                }
            }
        }
        assert!(caps.values().any(|c| *c > horde::ROOM_CAP));
        let min_gap: f32 = horde::SPREAD_STAGES.last().unwrap().0;
        let others: Vec<&Json> = rs.iter().filter(|x| OTHERS.contains(&text(x, "origin"))).collect();
        let near: usize = adds.iter().filter(|a| others.iter().any(|o| text(o, "map") == text(a, "map") && covers(age(o), age(a)) && far(xyz(a), xyz(o)) < min_gap)).count();
        assert_eq!(near, 0, "new rows within {min_gap} u of a hand or special row");
        let all: Vec<&Json> = adds.iter().copied().chain(others).collect();
        let full: Vec<((String, i64), usize)> = per_room(&all).into_iter().filter(|x| x.1 > caps.get(&x.0).copied().unwrap_or(horde::ROOM_CAP)).collect();
        assert!(full.is_empty(), "rooms over cap: {full:?}");
    }

    #[test]
    fn reshuffle_places_no_ground_enemy_under_water_on_water_maps() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        for map in ["ZoraRiver_Child", "ZoraFountain_Child", "WaterTemple", "HyruleField_Child"] {
            let out: Out = planned(&mut g, &[], "water-check", map);
            let pool: crate::water::Pool = crate::water::pool(&mut g.lib, map).unwrap();
            let adds: Vec<&Json> = ops(&out.batch, "add").iter().map(|o| o.get("record").unwrap()).collect();
            for a in &adds {
                let Some(k) = horde::kind(text(a, "kind")) else {
                    continue;
                };
                if horde::share_of(k.class) == 0 {
                    let p: [f32; 3] = xyz(a);
                    assert!(!pool.under_water([p[0] as f64, p[1] as f64, p[2] as f64]), "{map}: ground {} placed underwater at {p:?}", text(a, "kind"));
                }
            }
        }
    }
}
