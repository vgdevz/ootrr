use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fmt::Write as W;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::Byml;
use crate::chest_slot::LIST;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::{Host, Pack};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, sizes, PACK_DICT};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::shelf::actor::{self, int, Shelf};
use crate::shelf::goods::{self, Edit};
use crate::shelf::banc::Gate;
use crate::shelf::{banc, counters, hook, inner, signs, split, text, view, Job, What, BASE, KEEPER_PACKS};
use crate::staging::{BANC_DICT, MARGIN};
use crate::zs;
use crate::TITLE_ID;

#[derive(Debug, Clone)]
pub struct File {
    pub path: String,
    pub raw: Vec<u8>,
    pub old: usize,
    pub inner: Vec<(String, usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct Done {
    pub root: PB,
    pub files: usize,
    pub shelves: Vec<String>,
    pub report: String,
}

struct Ctx<'a> {
    rf: Romfs,
    base: Option<&'a PB>,
    modded: bool,
}

impl Ctx<'_> {
    fn read(&mut self, path: &str) -> Res<Vec<u8>> {
        start(&mut self.rf, self.base, path)
    }

    fn old(&mut self, path: &str, first: &[u8]) -> Res<usize> {
        if self.modded {
            return Ok(first.len());
        }
        Ok(self.rf.read_zs(path)?.len())
    }

    fn file(&mut self, path: &str, edit: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<File> {
        let first: Vec<u8> = self.read(path)?;
        let raw: Vec<u8> = edit(&first)?;
        let old: usize = self.old(path, &first)?;
        Ok(File { path: path.to_string(), raw, old, inner: Vec::new() })
    }
}

fn base_of(base: Option<&P>) -> Res<Option<PB>> {
    let Some(b) = base else {
        return Ok(None);
    };
    if !b.is_dir() {
        return Err(E::Msg(format!("the base folder {} does not exist", b.display())));
    }
    Ok(Some(b.to_path_buf()))
}

fn shelves(c: &mut Ctx, jobs: &[Job]) -> Res<Vec<Shelf>> {
    let mut out: Vec<Shelf> = Vec::new();
    let mut all: Vec<Job> = jobs.to_vec();
    for j in jobs {
        all.extend(view::variants(j)?);
    }
    for j in &all {
        let What::Deal { item, price, model } = &j.what else {
            continue;
        };
        let name: String = j.shelf_actor();
        if out.iter().any(|s| s.name == name) {
            continue;
        }
        out.push(actor::make(&mut c.rf, c.base, item, model.as_deref(), &name, *price).map_err(|e| E::Msg(format!("the shelf actor for {item} cannot be built: {e}")))?);
    }
    Ok(out)
}

fn base_price(t: &Byml, actor: &str) -> Res<i64> {
    rows::find(t, actor).and_then(|r| int(r, "BuyingPrice")).ok_or_else(|| E::Msg(format!("{actor} has no buying price")))
}

fn edits(rf: &mut Romfs, jobs: &[Job]) -> Res<BM<(String, usize), Edit>> {
    let vanilla: Byml = Byml::parse(&rf.read_zs(POUCH_INFO)?)?;
    let mut out: BM<(String, usize), Edit> = BM::new();
    for j in jobs {
        let e: Edit = match &j.what {
            What::Goods { actor, price } | What::Once { actor, price } => {
                let b: i64 = base_price(&vanilla, actor)?;
                Edit { slot: j.slot, actor: actor.clone(), offset: (*price as i64 - b) as i32, stock: if j.once() { 1 } else { -1 } }
            }
            What::Deal { .. } => Edit { slot: j.slot, actor: j.shelf_actor(), offset: 0, stock: 1 },
        };
        for k in &j.keepers {
            match out.get(&(k.clone(), j.slot)) {
                Some(x) if *x != e => return Err(E::Msg(format!("{} slot {} gets two different goods", k, j.slot))),
                _ => {
                    out.insert((k.clone(), j.slot), e.clone());
                }
            }
        }
    }
    Ok(out)
}

fn keeper_files(c: &mut Ctx, jobs: &[Job]) -> Res<(Vec<File>, BM<String, String>)> {
    let per: BM<(String, usize), Edit> = edits(&mut c.rf, jobs)?;
    let mut packs: BM<String, Vec<Entry>> = BM::new();
    for k in KEEPER_PACKS {
        packs.insert(k.to_string(), sarc::parse(&c.read(&pack_of(k))?)?);
    }
    // The Kakariko Potion Shop gets a goods list of its own (shelf::split).
    let parted: bool = per.keys().any(|(k, _)| k == split::KEEPER);
    let mut grown: split::Grown = Vec::new();
    if parted {
        let es: &mut Vec<Entry> = packs.get_mut(split::KEEPER).ok_or_else(|| E::Msg(format!("{} is not a shelf keeper", split::KEEPER)))?;
        grown = split::split(es)?;
    }
    let mut refs: BM<String, String> = BM::new();
    let mut by_file: BM<String, Vec<Edit>> = BM::new();
    for ((k, _), e) in &per {
        let es: &Vec<Entry> = packs.get(k).ok_or_else(|| E::Msg(format!("{k} is not a shelf keeper")))?;
        let f: String = goods::shop_ref(es, k)?;
        refs.insert(k.clone(), f.clone());
        let v: &mut Vec<Edit> = by_file.entry(f).or_default();
        match v.iter().find(|x| x.slot == e.slot) {
            Some(x) if x != e => return Err(E::Msg(format!("two keepers that share a goods list want different goods in slot {}", e.slot))),
            Some(_) => {}
            None => v.push(e.clone()),
        }
    }
    let mut fresh: BM<String, (Vec<u8>, usize)> = BM::new();
    for (f, es) in &by_file {
        let holder: &Vec<Entry> = packs.values().find(|p| sarc::get(p, f).is_some()).ok_or_else(|| E::Msg(format!("no keeper pack holds {f}")))?;
        let raw: Vec<u8> = sarc::get(holder, f).map(|e| e.data.clone()).unwrap_or_default();
        let w: Vec<u8> = goods::edit(&raw, es)?;
        fresh.insert(f.clone(), (w, raw.len()));
    }
    let mut out: Vec<File> = Vec::new();
    let mut sized: BS<String> = BS::new();
    for k in KEEPER_PACKS {
        let es: &Vec<Entry> = &packs[k];
        let hit: Vec<&String> = fresh.keys().filter(|f| sarc::get(es, f).is_some()).collect();
        let parts: bool = parted && k == split::KEEPER;
        if hit.is_empty() && !parts {
            continue;
        }
        let path: String = pack_of(k);
        let mut inner: Vec<(String, usize, usize)> = if parts { grown.clone() } else { Vec::new() };
        let mut file: File = c.file(&path, |r: &[u8]| {
            let mut es: Vec<Entry> = sarc::parse(r)?;
            if parts {
                split::split(&mut es)?;
            }
            for f in &hit {
                let (w, old): &(Vec<u8>, usize) = &fresh[*f];
                sarc::set(&mut es, f, w.clone());
                if sized.insert((*f).clone()) {
                    inner.push(((*f).clone(), *old, w.len()));
                }
            }
            sarc::write(&es)
        })?;
        file.inner = inner;
        out.push(file);
    }
    Ok((out, refs))
}

/// How far each new shelf actor stands above the vanilla shelf spot: its model hangs that far
/// below its origin (lift::below_of), while the shop's own goods start at theirs.
fn seats(c: &mut Ctx, made: &[Shelf]) -> Res<BM<String, f32>> {
    // The mod's table: a pickup it adds (a dungeon's key, another player's item) has no row in the game's.
    let t: Byml = Byml::parse(&c.read(ACTOR_INFO)?)?;
    Ok(made.iter().map(|s| (s.name.clone(), rows::find(&t, &s.look).and_then(crate::pickup_pack::lift::below_of).unwrap_or(0.0))).collect())
}

fn counts(rf: &mut Romfs, jobs: &[Job], made: &[Shelf]) -> Res<BM<String, String>> {
    let pouch: Byml = rf.read_byml(POUCH_INFO)?;
    let mut out: BM<String, String> = BM::new();
    for j in jobs {
        let name: String = j.shelf_actor();
        let who: &str = made.iter().find(|s| s.name == name).map(|s| s.who.as_str()).unwrap_or(&name);
        let Some(sign) = signs::of(&pouch, who) else {
            continue;
        };
        if !rf.has(&pack_of(&sign))? {
            return Err(E::Msg(format!("the game has no {sign} for the count of {who}")));
        }
        out.insert(name, sign);
    }
    Ok(out)
}

fn banc_files(c: &mut Ctx, jobs: &[Job], made: &[Shelf]) -> Res<(Vec<File>, Vec<(Gate, &'static str)>)> {
    let mut bancs: BS<String> = BS::new();
    for j in jobs {
        bancs.extend(j.bancs.iter().cloned());
    }
    let stock: Vec<Byml> = bancs.iter().map(|b| Byml::parse(&c.rf.read_zs(b)?)).collect::<Res<Vec<Byml>>>()?;
    let count: BM<String, String> = counts(&mut c.rf, jobs, made)?;
    let lift: BM<String, f32> = seats(c, made)?;
    let mut hits: BM<(String, usize), usize> = BM::new();
    let mut out: Vec<File> = Vec::new();
    let mut gates: Vec<(Gate, &'static str)> = Vec::new();
    for (b, vanilla) in bancs.iter().zip(&stock) {
        let mut n: usize = 0;
        let file: File = c.file(b, |r: &[u8]| {
            let mut y: Byml = Byml::parse(r)?;
            for j in jobs.iter().filter(|j| j.bancs.contains(b)) {
                for k in &j.keepers {
                    let h: usize = banc::swap(&mut y, k, j.slot, &j.shelf_actor());
                    if let Some(dy) = lift.get(&j.shelf_actor()) {
                        banc::seat(&mut y, vanilla, k, j.slot, *dy);
                    }
                    n += signs::set(&mut y, vanilla, &j.keepers, k, j.slot, count.get(&j.shelf_actor()).map(|s| s.as_str()))?;
                    *hits.entry((k.clone(), j.slot)).or_insert(0) += h;
                    n += h;
                }
            }
            for j in jobs.iter().filter(|j| j.bancs.contains(b)) {
                let Some(f) = j.tiered else {
                    continue;
                };
                let vs: Vec<Job> = view::variants(j)?;
                let ts: Vec<(String, f32)> = vs.iter().map(|v| (v.shelf_actor(), lift.get(&v.shelf_actor()).copied().unwrap_or(0.0))).collect();
                let own: usize = ts.iter().position(|t| t.0 == j.shelf_actor()).ok_or_else(|| E::Msg(format!("{} stands with no tier of {f}", j.label)))?;
                for k in &j.keepers {
                    let gs: Vec<Gate> = banc::spread(&mut y, vanilla, k, j.slot, &ts, own, &view::flag)?;
                    n += gs.len();
                    gates.extend(gs.into_iter().map(|g| (g, f)));
                }
            }
            y.write()
        })?;
        if n > 0 {
            out.push(file);
        }
    }
    for j in jobs {
        for k in &j.keepers {
            if hits.get(&(k.clone(), j.slot)).copied().unwrap_or(0) == 0 {
                return Err(E::Msg(format!("no shelf actor of {k} slot {} was found in its Banc files", j.slot)));
            }
        }
    }
    Ok((out, gates))
}

fn table_files(c: &mut Ctx, made: &[Shelf]) -> Res<Vec<File>> {
    if made.is_empty() {
        return Ok(Vec::new());
    }
    let firsts: Vec<Vec<u8>> = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO].iter().map(|t| c.read(t)).collect::<Res<Vec<Vec<u8>>>>()?;
    let mut ts: [Byml; 3] = [Byml::parse(&firsts[0])?, Byml::parse(&firsts[1])?, Byml::parse(&firsts[2])?];
    for sh in made {
        actor::add_rows(&mut ts, sh)?;
    }
    let mut out: Vec<File> = Vec::new();
    for (i, t) in [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO].iter().enumerate() {
        let old: usize = c.old(t, &firsts[i])?;
        out.push(File { path: t.to_string(), raw: ts[i].write()?, old, inner: Vec::new() });
    }
    Ok(out)
}

fn counter_file(c: &mut Ctx, jobs: &[Job], gates: &[(Gate, &'static str)]) -> Res<Option<File>> {
    let names: Vec<String> = jobs.iter().filter(|j| j.once()).flat_map(|j| j.counters.iter().cloned()).collect();
    if names.is_empty() && gates.is_empty() {
        return Ok(None);
    }
    let f: File = c.file(LIST, |r: &[u8]| {
        let mut y: Byml = Byml::parse(r)?;
        counters::keep(&mut y, &names)?;
        view::formulas(&mut y, gates)?;
        y.write()
    })?;
    Ok(Some(f))
}

fn text_files(c: &mut Ctx, made: &[Shelf]) -> Res<Vec<File>> {
    let mut ids: Vec<String> = made.iter().map(|s| s.who.clone()).collect();
    ids.sort();
    ids.dedup();
    // Every shelf build: the Potion Shop keepers can sell any goods now, so they get the refusal
    // lines of the other shops (text::refusals).
    let mut langs: Vec<String> = c.rf.list("Mals")?.into_iter().filter(|f| f.ends_with(text::ARCHIVE_TAIL)).collect();
    langs.sort();
    if langs.is_empty() {
        return Err(E::Format("the game has no message archives"));
    }
    let mut out: Vec<File> = Vec::new();
    for f in &langs {
        out.push(c.file(f, |r: &[u8]| text::archive_all(r, &ids))?);
    }
    Ok(out)
}

fn size_table(c: &mut Ctx) -> Res<Rst> {
    match c.base.map(|b| b.join(TABLE_PATH)).filter(|p| p.is_file()) {
        Some(p) => {
            c.modded = true;
            Rst::parse(&c.rf.zs.decompress(&fs::read(p)?)?)
        }
        None => rsizetable::load(&mut c.rf),
    }
}

fn dict(rf: &Romfs, path: &str) -> Res<Option<u32>> {
    let id: Option<u32> = dict_id(&rf.read(path)?);
    Ok(if path.starts_with("Banc/") { Some(id.unwrap_or(BANC_DICT)) } else { id })
}

pub fn run(romfs: &P, base: Option<&P>, load: &P, mod_name: &str, host: Host, jobs: &[Job]) -> Res<Done> {
    run_with(romfs, base, load, mod_name, host, jobs, &[])
}

pub fn run_with(romfs: &P, base: Option<&P>, load: &P, mod_name: &str, host: Host, jobs: &[Job], credits: &[hook::Credit]) -> Res<Done> {
    run_hunt(romfs, base, load, mod_name, host, jobs, credits, None)
}

/// [`run_with`], with the seed's Triforce Hunt: a shelf selling a Triforce piece counts it when
/// bought (crate::triforce::patch_shop).
#[allow(clippy::too_many_arguments)]
pub fn run_hunt(romfs: &P, base: Option<&P>, load: &P, mod_name: &str, host: Host, jobs: &[Job], credits: &[hook::Credit], hunt: Option<crate::triforce::Hunt>) -> Res<Done> {
    if jobs.is_empty() {
        return Err(E::Format("no shelf slot to write"));
    }
    let b: Option<PB> = base_of(base)?;
    let mut c: Ctx = Ctx { rf: Romfs::open(romfs)?, base: b.as_ref(), modded: false };
    let mut rst: Rst = size_table(&mut c)?;
    let made: Vec<Shelf> = shelves(&mut c, jobs)?;
    let mut files: Vec<File> = table_files(&mut c, &made)?;
    let (keepers, refs): (Vec<File>, BM<String, String>) = keeper_files(&mut c, jobs)?;
    files.extend(keepers);
    let (bancs, gates): (Vec<File>, Vec<(Gate, &'static str)>) = banc_files(&mut c, jobs, &made)?;
    files.extend(bancs);
    files.extend(counter_file(&mut c, jobs, &gates)?);
    // Every shelf build lets a child buy a tunic, wherever the shuffle puts one.
    let sold: Vec<hook::Sold> = hook::plan(jobs);
    let shared: Vec<Vec<String>> = hook::shared(jobs);
    let keys: std::collections::BTreeSet<crate::dungeon_packs::Pack> = jobs
        .iter()
        .filter_map(|j| match &j.what {
            What::Deal { item, .. } => crate::dungeon_packs::by_name(item),
            _ => None,
        })
        .collect();
    let bottles: Vec<hook::Bottle> = hook::bottles(jobs, &|a: &str| made.iter().find(|s| s.name == a).map(|s| s.who.clone()))?;
    let pieces: Option<(crate::triforce::Hunt, crate::triforce::Ending)> = match hunt {
        Some(h) if jobs.iter().any(|j| matches!(&j.what, What::Deal { item, .. } if item == crate::triforce_look::PACK)) => Some((h, crate::triforce::ending(&mut c.rf)?)),
        _ => None,
    };
    files.push(c.file(hook::FLOW, |r: &[u8]| {
        let out: Vec<u8> = crate::dungeon_packs::shop_file(&hook::edit_with(r, &sold, &shared, credits, &bottles, true)?, &keys)?;
        match &pieces {
            Some((h, end)) => crate::triforce::shop_file(&out, *h, end),
            None => Ok(out),
        }
    })?);
    files.extend(text_files(&mut c, &made)?);
    let mut note: String = String::new();
    let pk: Pack = Pack::create_for(load, TITLE_ID, mod_name, host)?;
    let id: u32 = dict_id(&c.rf.read(&pack_of(BASE))?).unwrap_or(PACK_DICT);
    for sh in &made {
        let path: String = pack_of(&sh.name);
        rst.set_size(&path, sizes::pack_size(sh.pack.len())?)?;
        for (f, len) in &sh.fresh {
            let n: u32 = sizes::file_size(&rst, &sh.peers, f, *len)?;
            rst.set_size(f, n)?;
        }
        pk.write_romfs(&path, &zs::compress_raw(&sh.pack, Some(id))?)?;
        let _ = writeln!(note, "  new shelf actor {} for {} at {} rupees, pouch identity {}, {} bytes", sh.name, sh.item, sh.price, sh.who, sh.pack.len());
    }
    if refs.get(split::KEEPER).is_some_and(|f| f == split::OWN) {
        split::size(&mut rst)?;
    }
    for f in &files {
        pk.write_romfs(&f.path, &zs::compress_raw(&f.raw, dict(&c.rf, &f.path)?)?)?;
        if f.raw.len() > f.old {
            rst.grow(&f.path, f.old as u64, f.raw.len() as u64, MARGIN)?;
        }
        for (p, old, new) in &f.inner {
            let n: u32 = inner::grow(&mut rst, p, *old, *new)?;
            let _ = writeln!(note, "  inner file {p}: {old} -> {new} bytes, size table entry {n}");
        }
    }
    pk.write_romfs(TABLE_PATH, &rst.to_zs()?)?;
    for (k, f) in &refs {
        let _ = writeln!(note, "  keeper {k} reads {f}");
    }
    let shelves: Vec<String> = made.iter().map(|s| s.name.clone()).collect();
    Ok(Done { root: pk.root, files: files.len() + made.len() + 1, shelves, report: note })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::audit;
    use crate::slice::data::Data;

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn jobs(d: &Data, list: &[&str]) -> Vec<Job> {
        list.iter().map(|x| crate::shops::jobs::parse(d, x).unwrap()).collect()
    }

    #[test]
    fn the_verified_kokiri_deal_and_moved_goods_build_and_read_back() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let js: Vec<Job> = jobs(&d, &["KF Shop Right Side Bottom Left=Boomerang@20", "GC Shop Left Side Top Left=Buy Bottle Bug@30", "Market Potion Shop Left Side Top Left=Buy Heart@5", "Kak Potion Shop Left Side Top Left=Buy Heart@5", "Market Bombchu Shop Left Side Top Left=Hover Boots@250"]);
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_stage_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "shelf", Host::Hookshot, &js).unwrap();
        assert_eq!(done.shelves, vec!["Shop_OOTRR_Item_Boomerang_20".to_string(), "Shop_OOTRR_Item_HoverBoot_250".to_string()]);
        let back: PB = done.root.join("romfs");
        let lines: Vec<String> = audit::run(&root, &back, &js).unwrap();
        assert!(lines.iter().any(|l| l.contains("0 problems")), "{lines:?}");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fs::read(back.join(pack_of("Npc_Kokiri_001_Shop_Child_ShortStock"))).unwrap()).unwrap()).unwrap();
        let f: String = goods::shop_ref(&es, "Npc_Kokiri_001_Shop_Child_ShortStock").unwrap();
        let g = goods::goods(&sarc::get(&es, &f).unwrap().data).unwrap();
        assert_eq!(g[6].get("StockNum"), Some(&crate::byml::Node::I32(1)));
        // The Boomerang deal stands its model's depth below the origin above the vanilla spot.
        let kf: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";
        let y_of = |y: &Byml, g: &str| -> Vec<f32> {
            let list = y.root.get("Actors").and_then(|l| l.as_arr()).unwrap();
            list.iter().filter(|n| n.get("Gyaml").and_then(|v| v.as_str()) == Some(g)).filter_map(|n| match n.get("Translate")?.as_arr()?.get(1)? {
                crate::byml::Node::F32(v) => Some(*v),
                _ => None,
            }).collect()
        };
        let built: Byml = Byml::parse(&rf.zs.decompress(&fs::read(back.join(kf)).unwrap()).unwrap()).unwrap();
        let vanilla: Byml = Byml::parse(&rf.read_zs(kf).unwrap()).unwrap();
        let t: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let dy: f32 = rows::find(&t, "Item_Boomerang").and_then(crate::pickup_pack::lift::below_of).unwrap();
        assert!(dy > 0.02, "{dy}");
        let raised: Vec<f32> = y_of(&built, "Shop_OOTRR_Item_Boomerang_20");
        let shield: Vec<f32> = y_of(&vanilla, "Shop_Weapon_Shield_Deku");
        assert!(!raised.is_empty() && raised.len() <= shield.len(), "{raised:?} {shield:?}");
        assert!(raised.iter().all(|r| shield.iter().any(|s| (r - (s + dy)).abs() < 1e-4)), "{raised:?} {shield:?} {dy}");
        assert!(g[6].get("Release").is_none_or(|r| r.get("SoldOutGameData").is_none() || r.get("IsCheckSoldOutGameData") != Some(&crate::byml::Node::Bool(true))));
        // A second pass on a built mod adds a deal whose shop has one keeper: a shop with a keeper
        // per age adds the shared sold out entry (hook::SYNC), which the first pass already wrote.
        let again: Done = run(&root, Some(&back), &load, "shelf", Host::Hookshot, &jobs(&d, &["Market Bazaar Right Side Bottom Left=Iron Boots@60"])).unwrap();
        assert_eq!(again.root, done.root);
        let both: Vec<Job> = jobs(&d, &["KF Shop Right Side Bottom Left=Boomerang@20", "Market Bazaar Right Side Bottom Left=Iron Boots@60"]);
        audit::run(&root, &back, &both).unwrap();
        let _ = fs::remove_dir_all(&load);
    }

    fn signs(rf: &mut Romfs, back: &PB, j: &Job) -> Vec<Vec<String>> {
        let mut out: Vec<Vec<String>> = Vec::new();
        for b in &j.bancs {
            let y: Byml = Byml::parse(&rf.zs.decompress(&fs::read(back.join(b)).unwrap()).unwrap()).unwrap();
            let list: &[crate::byml::Node] = y.root.get("Actors").and_then(|l| l.as_arr()).unwrap();
            let find = |h: u64| list.iter().find(|n| crate::placement::hash_of(n) == Some(h));
            for k in &j.keepers {
                for h in banc::shelves(&y, k, j.slot) {
                    let links: &[crate::byml::Node] = find(h).unwrap().get("Links").and_then(|l| l.as_arr()).unwrap_or(&[]);
                    let mut found: Vec<String> = Vec::new();
                    for l in links {
                        let Some(crate::byml::Node::U64(d)) = l.get("Dst") else {
                            continue;
                        };
                        let n: &crate::byml::Node = find(*d).unwrap_or_else(|| panic!("{} links a missing actor", j.label));
                        let Some(g) = n.get("Gyaml").and_then(|v| v.as_str()).filter(|g| g.starts_with("Shop_Board_Bundle")) else {
                            continue;
                        };
                        found.push(g.to_string());
                        for key in ["FarDeleteGroups", "SimultaneousGroups"] {
                            for group in y.root.get(key).and_then(|l| l.as_arr()).unwrap_or(&[]) {
                                let members: &[crate::byml::Node] = group.as_arr().unwrap();
                                assert_eq!(members.contains(&crate::byml::Node::U64(h)), members.contains(&crate::byml::Node::U64(*d)), "{} {b} {key}", j.label);
                            }
                        }
                    }
                    out.push(found);
                }
            }
        }
        out
    }

    #[test]
    fn a_shelf_shows_the_count_of_what_it_sells_and_none_for_a_single_item() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let cases: [(&str, Option<u8>); 13] = [
            ("KF Shop Right Side Top Right=Bottle@85", None),
            ("KF Shop Right Side Top Left=Buy Heart@5", None),
            ("KF Shop Left Side Top Right=Buy Deku Nut (5)@15", Some(5)),
            ("GC Shop Left Side Top Right=Buy Deku Seeds (10)@15", Some(10)),
            ("Kak Potion Shop Right Side Bottom Left=Bombs (20)@30", Some(20)),
            ("Market Bombchu Shop Right Side Top Right=Bombchus (20)@5", Some(20)),
            ("Market Bazaar Right Side Bottom Right=Deku Nuts (5)@30", Some(5)),
            ("ZD Shop Right Side Top Right=Rupee (1)@50", None),
            ("ZD Shop Right Side Top Left=Rupees (20)@40", None),
            ("Market Bazaar Left Side Bottom Left=Buy Deku Seeds (10)@15", Some(10)),
            ("KF Shop Right Side Bottom Left=Piece of Heart@80", None),
            ("Market Bombchu Shop Left Side Top Left=Buy Bombchu (3)@45", Some(3)),
            ("KF Shop Left Side Bottom Right=Buy Deku Nut (10)@30", Some(10)),
        ];
        let js: Vec<Job> = jobs(&d, &cases.map(|c| c.0));
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_signs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "signs", Host::Hookshot, &js).unwrap();
        let back: PB = done.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for (j, (spec, count)) in js.iter().zip(cases) {
            let want: Vec<String> = count.map(|n| format!("Shop_Board_Bundle_{n:02}")).into_iter().collect();
            let got: Vec<Vec<String>> = signs(&mut rf, &back, j);
            assert!(!got.is_empty(), "{spec}");
            if got.iter().any(|g| *g != want) {
                bad.push(format!("{spec}: shows {got:?}, wants {want:?}"));
            }
        }
        println!("{} of {} shelves show a wrong count", bad.len(), cases.len());
        assert!(bad.is_empty(), "{bad:#?}");
        audit::run(&root, &back, &js).unwrap();
        for b in js.iter().flat_map(|j| j.bancs.iter()) {
            let hashes = |y: &Byml| -> std::collections::BTreeSet<u64> { y.root.get("Actors").and_then(|l| l.as_arr()).unwrap().iter().filter_map(crate::placement::hash_of).collect() };
            let built: Byml = Byml::parse(&rf.zs.decompress(&fs::read(back.join(b)).unwrap()).unwrap()).unwrap();
            let gone: Vec<u64> = hashes(&Byml::parse(&rf.read_zs(b).unwrap()).unwrap()).difference(&hashes(&built)).copied().collect();
            for key in ["FarDeleteGroups", "SimultaneousGroups"] {
                for group in built.root.get(key).and_then(|l| l.as_arr()).unwrap_or(&[]) {
                    assert!(!gone.iter().any(|h| group.as_arr().unwrap().contains(&crate::byml::Node::U64(*h))), "{b} {key}");
                }
            }
        }
        let home: Vec<Job> = jobs(&d, &["KF Shop Right Side Top Right=Buy Deku Stick (5)@20"]);
        run(&root, Some(&back), &load, "signs", Host::Hookshot, &home).unwrap();
        let again: Vec<Vec<String>> = signs(&mut rf, &back, &home[0]);
        assert!(again.iter().filter(|g| **g == vec!["Shop_Board_Bundle_05".to_string()]).count() >= 2, "{again:?}");
        let _ = fs::remove_dir_all(&load);
    }

    fn without_new(mut y: Byml, stock: &Byml) -> (Byml, Vec<String>) {
        use crate::byml::Node;
        let old: std::collections::BTreeSet<u64> = banc::actors(stock).iter().filter_map(crate::placement::hash_of).collect();
        let new: Vec<(u64, String)> = banc::actors(&y).iter().filter_map(|n| Some((crate::placement::hash_of(n)?, banc::gyaml(n).to_string()))).filter(|(h, _)| !old.contains(h)).collect();
        let gone = |n: &Node| new.iter().any(|(h, _)| *n == Node::U64(*h));
        for a in y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).unwrap().iter_mut() {
            if let Some(Node::Arr(l)) = a.get_mut("Links") {
                l.retain(|x| !x.get("Dst").is_some_and(gone));
                if l.is_empty() {
                    a.remove("Links");
                }
            }
        }
        y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).unwrap().retain(|n| !crate::placement::hash_of(n).is_some_and(|h| gone(&Node::U64(h))));
        for key in ["FarDeleteGroups", "SimultaneousGroups"] {
            for group in y.root.get_mut(key).and_then(|l| l.as_arr_mut()).unwrap().iter_mut() {
                group.as_arr_mut().unwrap().retain(|n| !gone(n));
            }
        }
        (y, new.into_iter().map(|x| x.1).collect())
    }

    #[test]
    fn own_goods_keep_the_stock_maps_but_for_the_four_bare_bundles_of_the_early_kokiri_shop() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let t: &crate::shops::Table = crate::shops::table().unwrap();
        let js: Vec<Job> = crate::shops::jobs::of(&d, &crate::shops::layout::home().unwrap(), &std::collections::BTreeMap::new()).unwrap();
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_home_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "home", Host::Hookshot, &js).unwrap();
        let back: PB = done.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut seen: usize = 0;
        for b in t.shops.iter().flat_map(|s| s.bancs.iter()) {
            let built: Byml = Byml::parse(&rf.zs.decompress(&fs::read(back.join(b)).unwrap()).unwrap()).unwrap();
            let stock: Byml = Byml::parse(&rf.read_zs(b).unwrap()).unwrap();
            if b.ends_with("KokiriForest_Child_Static.bcett.byml.zs") {
                let (rest, mut added): (Byml, Vec<String>) = without_new(built, &stock);
                added.sort();
                assert_eq!(added, ["05", "10", "10", "30"].map(|n| format!("Shop_Board_Bundle_{n}")).to_vec());
                assert!(rest == stock, "{b} changed beyond its new signs");
            } else {
                assert!(built == stock, "{b} changed");
            }
            seen += 1;
        }
        assert!(seen > 8, "{seen}");
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn strength_deals_build_at_every_tier_and_the_bracelet_reports_its_saved_name() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let js: Vec<Job> = jobs(&d, &["GC Shop Left Side Bottom Right=Item_Gauntlet_Goron@10", "GC Shop Left Side Top Left=Item_Gauntlet_Silver@10", "GC Shop Left Side Top Right=Item_Gauntlet_Gold@10"]);
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_strength_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "strength", Host::Hookshot, &js).unwrap();
        for who in ["pouch identity Armor_Child_Gauntlet_Goron", "pouch identity Armor_Adult_Gauntlet_Silver", "pouch identity Armor_Adult_Gauntlet_Gold"] {
            assert!(done.report.contains(who), "{who}: {}", done.report);
        }
        let back: PB = done.root.join("romfs");
        let lines: Vec<String> = audit::run(&root, &back, &js).unwrap();
        assert!(lines.iter().any(|l| l.contains("0 problems")), "{lines:?}");
        assert!(back.join("Event/EventFlow/DisplayShop.bfevfl.zs").exists(), "the child tunic edit is always written");
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn the_two_potion_shops_sell_different_goods_in_one_slot() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let js: Vec<Job> = jobs(&d, &["Market Potion Shop Left Side Top Left=Buy Heart@5", "Kak Potion Shop Left Side Top Left=Buy Fish@50", "Kak Potion Shop Left Side Top Right=Hover Boots@40"]);
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_stage_two_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "shelf", Host::Hookshot, &js).unwrap();
        assert!(done.report.contains(&format!("keeper {} reads {}", split::KEEPER, split::OWN)), "{}", done.report);
        let back: PB = done.root.join("romfs");
        let lines: Vec<String> = audit::run(&root, &back, &js).unwrap();
        assert!(lines.iter().any(|l| l.contains("0 problems")), "{lines:?}");
        let rst: Rst = Rst::parse(&Romfs::open(&root).unwrap().zs.decompress(&fs::read(back.join(TABLE_PATH)).unwrap()).unwrap()).unwrap();
        assert!(rst.get(split::OWN).is_some());
        let again: Done = run(&root, Some(&back), &load, "shelf", Host::Hookshot, &jobs(&d, &["Kak Potion Shop Left Side Top Left=Buy Heart@5"])).unwrap();
        assert_eq!(again.root, done.root);
        audit::run(&root, &back, &jobs(&d, &["Kak Potion Shop Left Side Top Left=Buy Heart@5", "Market Potion Shop Left Side Top Left=Buy Heart@5"])).unwrap();
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn every_item_class_that_may_stand_on_a_shelf_builds_its_shelf_actor() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let t = crate::shops::table().unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut want: Vec<(String, Option<String>)> = Vec::new();
        let mut packs: BS<crate::dungeon_packs::Pack> = BS::new();
        for i in d.items.iter().filter(|i| crate::shops::rules::class(&d, &i.name).is_some() && i.name != crate::bombchu_bag::ITEM && i.name != crate::master_sword::ITEM) {
            if let Some(p) = crate::dungeon_packs::of(&d, &i.name) {
                match crate::shops::jobs::deal(&d, &i.name, None, 10).unwrap() {
                    What::Deal { item, model, .. } => {
                        assert_eq!(item, p.name(), "{}", i.name);
                        want.push((item, model));
                    }
                    w => panic!("{} sells as {w:?}", i.name),
                }
                packs.insert(p);
                continue;
            }
            match crate::shops::rules::class(&d, &i.name).unwrap() {
                crate::shops::rules::Class::Upgrade => want.extend(i.tiers.iter().map(|a| (a.clone(), crate::shops::jobs::donor(t, a)))),
                crate::shops::rules::Class::Song => want.push((i.actor.clone().unwrap(), t.song_models.first().cloned())),
                crate::shops::rules::Class::Stack => assert!(rf.has(&pack_of(&t.stack.iter().find(|s| s.0 == i.name).unwrap().1)).unwrap(), "{}", i.name),
                _ => want.push((i.actor.clone().unwrap(), None)),
            }
        }
        want.sort();
        want.dedup();
        let mut bad: Vec<String> = Vec::new();
        for m in t.song_models.iter().skip(1) {
            want.push(("Item_Melody_SariaSong".to_string(), Some(m.clone())));
        }
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_classes_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let base: PB = load.join("romfs");
        let builds: Vec<crate::pickup_pack::batch::Job> = packs
            .iter()
            .map(|p| {
                let k: crate::slice::key_spots::Pick = p.pick();
                let (spec, mut layers): (crate::pickup_pack::Spec, crate::pickup_pack::Layers) = crate::pickup_pack::catalog::spec(&k.content, &k.args).unwrap();
                layers.spin = true;
                crate::pickup_pack::batch::Job { spec, layers, kit: false }
            })
            .collect();
        crate::pickup_pack::batch::run(&root, Some(&base), &builds).unwrap();
        let mut langs: Vec<String> = rf.list("Mals").unwrap().into_iter().filter(|f| f.ends_with(text::ARCHIVE_TAIL)).collect();
        langs.sort();
        let stock: Vec<u8> = rf.read_zs(&langs[0]).unwrap();
        let mals: Vec<u8> = crate::dungeon_packs::text_file(&stock, &packs, crate::dungeon_text::is_english(&langs[0])).unwrap();
        for (a, m) in &want {
            let from: Option<&PB> = crate::dungeon_packs::by_name(a).map(|_| &base);
            match actor::make(&mut rf, from, a, m.as_deref(), &crate::shelf::shelf_name(a, 10), 10) {
                Ok(sh) => {
                    if let Err(e) = text::archive(&mals, &[sh.who.clone()]) {
                        bad.push(format!("{a}: {e}"));
                    }
                }
                Err(e) => bad.push(format!("{a}: {e}")),
            }
        }
        let _ = fs::remove_dir_all(&load);
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(want.len() > 30, "{}", want.len());
        assert!(want.iter().any(|(a, m)| a == "Obj_TCGKey_Market" && m.is_none()), "the Treasure Chest Game key does not stand on a shelf as its pack");
        assert!(!want.iter().any(|(a, _)| a == "Obj_MiniGame_SmallKey"), "the Treasure Chest Game key stands on a shelf as its own actor");
    }

    fn built(rf: &mut Romfs, back: &PB, path: &str) -> Byml {
        Byml::parse(&rf.zs.decompress(&fs::read(back.join(path)).unwrap()).unwrap()).unwrap()
    }

    fn deal_at(loc: &str, item: &str, price: i32, f: &'static str) -> Job {
        let t: &crate::shops::Table = crate::shops::table().unwrap();
        let mut j: Job = crate::shops::jobs::job(t, t.slot(loc).unwrap(), What::Deal { item: item.into(), price, model: crate::shops::jobs::donor(t, item) }).unwrap();
        j.tiered = Some(f);
        j
    }

    fn presence_of(y: &Byml, h: u64) -> Option<crate::byml::Node> {
        banc::actors(y).iter().find(|n| crate::placement::hash_of(n) == Some(h)).and_then(|n| n.get("Presence")).cloned()
    }

    fn holds(db: &crate::flow_sim::db::Db, s: &crate::flow_sim::state::State, p: &crate::byml::Node) -> Option<bool> {
        let name: &str = p.get("FlagName").and_then(|v| v.as_str())?;
        let neg: bool = p.get("IsNegation") == Some(&crate::byml::Node::Bool(true));
        crate::flow_sim::expr::truth(db, s, crate::flags::hash_name(name), 0).map(|v| v != neg)
    }

    fn shows_next(rf: &mut Romfs, back: &PB, js: &[Job]) -> (usize, usize, Vec<String>) {
        use crate::flow_sim::db::Db;
        use crate::flow_sim::state::{State, V};
        let db: Db = Db::from_list(&built(rf, back, LIST)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let mut slots: usize = 0;
        let mut lit: usize = 0;
        for j in js.iter().filter(|j| j.tiered.is_some()) {
            let f: &'static str = j.tiered.unwrap();
            let vs: Vec<String> = view::variants(j).unwrap().iter().map(Job::shelf_actor).collect();
            let o: &[&str] = crate::progressive::owners(f).unwrap();
            assert_eq!(o.len(), vs.len(), "{f}");
            for b in &j.bancs {
                let y: Byml = built(rf, back, b);
                let v: Byml = Byml::parse(&rf.read_zs(b).unwrap()).unwrap();
                for k in &j.keepers {
                    let orig: Vec<u64> = banc::shelves(&v, k, j.slot);
                    let now: Vec<u64> = banc::shelves(&y, k, j.slot);
                    if orig.is_empty() {
                        continue;
                    }
                    slots += 1;
                    if now.len() != orig.len() * vs.len() {
                        bad.push(format!("{} {k} {b}: {} shelf placements for {} vanilla ones and {} tiers", j.label, now.len(), orig.len(), vs.len()));
                    }
                    for h in &orig {
                        let base: Option<crate::byml::Node> = presence_of(&v, *h);
                        if banc::actors(&y).iter().find(|n| crate::placement::hash_of(n) == Some(*h)).map(banc::gyaml) != Some(j.shelf_actor().as_str()) {
                            bad.push(format!("{} {k} {b}: placement {h:x} no longer stands with {}", j.label, j.shelf_actor()));
                        }
                        let mut group: Vec<(String, String)> = Vec::new();
                        for t in 0..vs.len() {
                            let fl: String = view::flag(*h, t);
                            let hits: Vec<&crate::byml::Node> = banc::actors(&y).iter().filter(|n| n.get("Presence").and_then(|p| p.get("FlagName")).and_then(|v| v.as_str()) == Some(fl.as_str())).collect();
                            if hits.len() != 1 || !crate::placement::hash_of(hits[0]).is_some_and(|x| now.contains(&x)) || banc::gyaml(hits[0]) != vs[t] {
                                bad.push(format!("{} {k} {b}: tier {t} of {h:x} stands as {:?}", j.label, hits.iter().map(|n| banc::gyaml(n)).collect::<Vec<&str>>()));
                                continue;
                            }
                            group.push((fl, vs[t].clone()));
                        }
                        for mask in 0..(1usize << o.len()) {
                            let own: Vec<bool> = (0..o.len()).map(|t| mask & (1 << t) != 0).collect();
                            let n: usize = own.iter().take_while(|x| **x).count();
                            let in_order: bool = own.iter().filter(|x| **x).count() == n;
                            let mut s: State = State::new();
                            for (x, has) in o.iter().zip(&own) {
                                s.v.insert(crate::flags::hash_name(&format!("IsGet.{x}")), V::B(*has));
                            }
                            let up: Option<bool> = base.as_ref().map_or(Some(true), |p| holds(&db, &s, p));
                            let Some(up) = up else {
                                bad.push(format!("{} {k} {b}: the old presence of {h:x} cannot be evaluated", j.label));
                                continue;
                            };
                            let mut shown: Vec<String> = Vec::new();
                            for (fl, a) in &group {
                                match crate::flow_sim::expr::truth(&db, &s, crate::flags::hash_name(fl), 0) {
                                    Some(true) => shown.push(a.clone()),
                                    Some(false) => {}
                                    None => bad.push(format!("{} {k} {b}: {fl} has no formula the game can read", j.label)),
                                }
                            }
                            let tier: usize = if in_order { n.min(vs.len() - 1) } else { crate::tier_chain::resolve(&crate::tier_chain::of(f, o.len()), &own).unwrap() };
                            let want: Vec<String> = if up { vec![vs[tier].clone()] } else { Vec::new() };
                            if up {
                                lit += 1;
                            }
                            if shown != want {
                                bad.push(format!("{} {k} {b} {h:x} with {own:?} of {f} owned: shows {shown:?}, want {want:?}", j.label));
                            }
                        }
                    }
                }
            }
        }
        (slots, lit, bad)
    }

    #[test]
    fn tiered_deals_stand_a_copy_per_tier_and_the_game_shows_exactly_the_next_tier_you_lack() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut js: Vec<Job> = vec![deal_at("GC Shop Left Side Top Left", "Item_Gauntlet_Silver", 10, "Strength"), deal_at("KF Shop Right Side Top Left", "Item_Wallet_Large", 55, "Wallet")];
        js.extend(jobs(&d, &["KF Shop Right Side Bottom Left=Boomerang@20"]));
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_tiers_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "tiers", Host::Hookshot, &js).unwrap();
        for a in ["Shop_OOTRR_Item_Gauntlet_Goron_10", "Shop_OOTRR_Item_Gauntlet_Silver_10", "Shop_OOTRR_Item_Gauntlet_Gold_10", "Shop_OOTRR_Item_Wallet_Medium_55", "Shop_OOTRR_Item_Wallet_Large_55"] {
            assert!(done.shelves.iter().any(|s| s == a), "{a}: {:?}", done.shelves);
        }
        let back: PB = done.root.join("romfs");
        let lines: Vec<String> = audit::run(&root, &back, &js).unwrap();
        assert!(lines.iter().any(|l| l.contains("0 problems")), "{lines:?}");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (slots, lit, bad): (usize, usize, Vec<String>) = shows_next(&mut rf, &back, &js);
        println!("{slots} tiered keeper slots, {lit} lit states, {} problems", bad.len());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(slots >= 2 && lit > 0, "{slots} {lit}");
        let gdl: Byml = built(&mut rf, &back, LIST);
        for cn in js.iter().filter(|j| j.once()).flat_map(|j| j.counters.iter()) {
            assert_eq!(counters::reset_of(&gdl, cn), Some(counters::KEPT as i64), "{cn}");
        }
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn a_build_with_no_tiered_deal_adds_no_tier_copies_and_no_formulas() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let js: Vec<Job> = jobs(&d, &["KF Shop Right Side Bottom Left=Boomerang@20", "GC Shop Left Side Top Left=Item_Gauntlet_Silver@10", "Market Bombchu Shop Left Side Top Left=Hover Boots@250"]);
        assert!(js.iter().all(|j| j.tiered.is_none()));
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_untiered_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "untiered", Host::Hookshot, &js).unwrap();
        let back: PB = done.root.join("romfs");
        audit::run(&root, &back, &js).unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let exps = |y: &Byml| -> Vec<crate::byml::Node> { y.root.get("Data").and_then(|d| d.get("BoolExp")).and_then(|v| v.as_arr()).unwrap().to_vec() };
        assert!(exps(&built(&mut rf, &back, LIST)) == exps(&Byml::parse(&rf.read_zs(LIST).unwrap()).unwrap()), "the formulas changed");
        for j in &js {
            for b in &j.bancs {
                let y: Byml = built(&mut rf, &back, b);
                let v: Byml = Byml::parse(&rf.read_zs(b).unwrap()).unwrap();
                assert!(!banc::actors(&y).iter().any(|n| n.get("Presence").and_then(|p| p.get("FlagName")).and_then(|v| v.as_str()).is_some_and(|f| f.starts_with("OOTRR_Shelf_"))), "{b}");
                for k in &j.keepers {
                    assert_eq!(banc::shelves(&y, k, j.slot), banc::shelves(&v, k, j.slot), "{} {k} {b}", j.label);
                    for h in banc::shelves(&v, k, j.slot) {
                        assert_eq!(presence_of(&y, h), presence_of(&v, h), "{} {k} {b} {h:x}", j.label);
                    }
                }
            }
        }
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn a_deals_seed_with_upgrade_deals_shows_exactly_the_next_tier_you_lack_in_every_tiered_slot() {
        use crate::settings::seed::SeedFile;
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for (k, v) in [("shuffle_shops", "deals_4"), ("shuffle_chests", "all"), ("shopsanity_prices", "adult")] {
            s.set(k, Value::s(v)).unwrap();
        }
        let mut js: Vec<Job> = Vec::new();
        for n in 0..6 {
            let g: Generated = generate_data(&d, &s, &format!("upgrades {n}"), &GenOpts::default()).unwrap();
            let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
            let l: crate::shops::layout::Layout = crate::shops::seed::layout(&back).unwrap().unwrap();
            js = crate::shops::jobs::of(&d, &l, &crate::slice::tier_order::shelf_views(&d, &back).unwrap()).unwrap();
            if js.iter().filter(|j| j.tiered.is_some()).count() >= 2 {
                break;
            }
        }
        let tiered: Vec<String> = js.iter().filter(|j| j.tiered.is_some()).map(|j| format!("{} {}", j.label, j.shelf_actor())).collect();
        assert!(!tiered.is_empty(), "no seed held a tiered deal");
        let load: PB = std::env::temp_dir().join(format!("ootrr_shelf_tier_seed_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let done: Done = run(&root, None, &load, "tierseed", Host::Hookshot, &js).unwrap();
        let back: PB = done.root.join("romfs");
        let lines: Vec<String> = audit::run(&root, &back, &js).unwrap();
        assert!(lines.iter().any(|l| l.contains("0 problems")), "{lines:?}");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (slots, lit, bad): (usize, usize, Vec<String>) = shows_next(&mut rf, &back, &js);
        println!("tiered deals {tiered:?}: {slots} keeper slots, {lit} lit states, {} problems", bad.len());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(slots > 0 && lit > 0, "{slots} {lit}");
        let _ = fs::remove_dir_all(&load);
    }
}
