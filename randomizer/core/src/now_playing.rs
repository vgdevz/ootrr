//! The song card: when the music of an area starts, a small card in the corner names the song,
//! like the game's own card that names a place when Link walks into it.
//!
//! Link's scheduler graph (`AI/Player.scheduler.root.ainb`, the same file in the child, adult
//! and base player packs) runs on every frame, so it watches the music. For each title the seed plays, a
//! bool selector reads whether any area music event playing that title is active
//! (`QuerySoundIsActiveBgm`). When one starts, its branch waits a little, so the place card
//! goes first, then asks for the small location card (`OneShotRequestOpenLocationUI`) of a
//! location made for that title, and then idles, so the card shows once until that music stops
//! and starts again. Each title is a row of the location table and a text of
//! `LocationMsg/Location.msbt` in every language, named `OOTRR_Music_<n>`.
//!
//! Not yet seen in game: whether the card shows for a location the game does not know as a
//! place, and whether music that stops for an item fanfare or a cutscene brings the card back.

use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::ainb::build::Spec;
use crate::ainb::graft::{root, set_root, SEQUENTIAL, SIMULTANEOUS};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::cosmetic::{self, Cosmetics, Heard};
use crate::error::{Error as E, Res};
use crate::msbt::{self, Tok};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::zs;

pub const SCHEDULER: &str = "AI/Player.scheduler.root.ainb";
/// Every pack holding the scheduler graph; the copies must stay the same, so all are edited.
pub const PACKS: [&str; 3] = ["Pack/Actor/Player_Adult.pack.zs", "Pack/Actor/Player_Base.pack.zs", "Pack/Actor/Player_Child.pack.zs"];
pub const TABLE: &str = "RSDB/Location.Product.111.rstbl.byml.zs";
pub const TEXT: &str = "LocationMsg/Location.msbt";
pub const PREFIX: &str = "OOTRR_Music_";
const ACTIVE: &str = "QuerySoundIsActiveBgm";
const EITHER: &str = "QueryLogicalDisjunction";
const OPEN: &str = "OneShotRequestOpenLocationUI";
const COUNTER: &str = "ExecuteGenericCounterByPlug";
const IDLE: &str = "ExecuteGenericDummyAction";
const SELECTOR: u16 = 7;
const ROW: &str = "__RowId";
/// Frames from the music starting to the card, so the place card goes first.
pub const WAIT: f32 = 120.0;
/// The characters the card fits at the game's own text size. It clips a longer line (seen in
/// game: 30 fit, the 34th was cut), so a longer title gets smaller text.
pub const FIT: usize = 30;
/// The smallest text size, in percent of the game's own, a long title is shown at.
pub const SMALLEST: usize = 55;
/// The longest title shown, in characters: what fits at `SMALLEST`. A longer one loses a closing
/// note in brackets, then is cut.
pub const MOST: usize = FIT * 100 / SMALLEST;
/// The text size control of the game's messages (`{0.2:5000}` is 80 percent).
const SIZE_GROUP: u16 = 0;
const SIZE_KIND: u16 = 2;
const MARGIN: u32 = 0x400;
const S32: usize = 0;
const BOOL: usize = 1;
const F32: usize = 2;
const STR: usize = 3;

/// One card: the location it is shown as, its text, its text size in percent, and the music
/// events that bring it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub text: String,
    pub size: u16,
    pub events: Vec<String>,
}

/// A trailing note in brackets, like " (Remix)" or " [Beta]", that a too long title can lose.
fn without_last_note(t: &str) -> Option<&str> {
    let (open, close): (char, char) = match t.chars().last()? {
        ')' => ('(', ')'),
        ']' => ('[', ']'),
        _ => return None,
    };
    let at: usize = t.trim_end_matches(close).rfind(open)?;
    let rest: &str = t[..at].trim_end();
    (!rest.is_empty()).then_some(rest)
}

/// The title as the card shows it: characters the game's font draws (the music note is not one:
/// it shows as a box), spaces run together, at most `MOST` characters.
pub fn clean(title: &str) -> String {
    let kept: String = title.chars().map(|c| if (' '..='~').contains(&c) || ('\u{a0}'..='\u{17f}').contains(&c) { c } else { ' ' }).collect();
    let mut words: String = kept.split_whitespace().collect::<Vec<&str>>().join(" ");
    while words.chars().count() > MOST {
        match without_last_note(&words) {
            Some(shorter) => words = shorter.to_string(),
            None => break,
        }
    }
    if words.chars().count() <= MOST {
        return words;
    }
    let cut: String = words.chars().take(MOST - 3).collect();
    format!("{}...", cut.trim_end())
}

/// The text size, in percent, that fits a title of `n` characters on the card.
pub fn size_for(n: usize) -> u16 {
    if n <= FIT {
        return 100;
    }
    (FIT * 100 / n).max(SMALLEST) as u16
}

/// The message of a card: a size control before the title when it needs smaller text.
pub fn tokens(c: &Card) -> Vec<Tok> {
    let mut t: Vec<Tok> = Vec::new();
    if c.size < 100 {
        t.push(Tok::Code { grp: SIZE_GROUP, kind: SIZE_KIND, args: c.size.to_le_bytes().to_vec() });
    }
    t.push(Tok::Text(c.text.clone()));
    t
}

/// The cards for the heard music: one per title, in title order, each with every event that
/// plays it. Events with no title left after `clean` get none.
pub fn cards(heard: &[Heard]) -> Vec<Card> {
    let mut by: BM<String, Vec<String>> = BM::new();
    for h in heard {
        let t: String = clean(&h.title);
        if t.is_empty() {
            continue;
        }
        let evs: &mut Vec<String> = by.entry(t).or_default();
        if !evs.contains(&h.event) {
            evs.push(h.event.clone());
        }
    }
    by.into_iter().enumerate().map(|(i, (t, mut events))| {
        events.sort();
        Card { name: format!("{PREFIX}{i:02}"), size: size_for(t.chars().count()), text: t, events }
    }).collect()
}

fn s32(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f32b(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn b(v: bool) -> Vec<u8> {
    (v as u32).to_le_bytes().to_vec()
}

fn text(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

/// The selector of one card. True when any of its music is active: wait, ask for the card, idle.
fn card(a: &mut Ainb, c: &Card) -> Res<usize> {
    let seed = |n: &str| format!("ootrr-song#{}#{n}", c.name);
    let mut input: Option<usize> = None;
    for (j, ev) in c.events.iter().enumerate() {
        let s: String = seed(&format!("bgm{j}"));
        let name: Vec<u8> = text(a, ev);
        let q: usize = a.add_node(&Spec::query(ACTIVE, &s).constant(STR, "BgmName", name).out(BOOL, "IsPlaying"))?;
        input = Some(match input {
            None => q,
            Some(p) => {
                let s: String = seed(&format!("or{j}"));
                a.add_node(&Spec::query(EITHER, &s).linked(BOOL, "ValueA", p, 0).linked(BOOL, "ValueB", q, 0).out(BOOL, "Result"))?
            }
        });
    }
    let input: usize = input.ok_or_else(|| E::Msg(format!("song card {}: no music event", c.name)))?;
    let (s1, s2, s3, s4, s5, s6) = (seed("wait"), seed("open"), seed("rest"), seed("seq"), seed("off"), seed("select"));
    let wait: usize = a.add_node(
        &Spec::node(COUNTER, &s1)
            .idle(S32, "ResultBeforeFinish", s32(0))
            .idle(S32, "ResultOnFinish", s32(2))
            .constant(F32, "BaseFrameTime", f32b(WAIT))
            .idle(F32, "RandomTimeMax", f32b(0.0))
            .out(F32, "ElapsedFrameTime")
            .out(F32, "PercentComplete")
            .out(F32, "RemainingFrameTime"),
    )?;
    let loc: Vec<u8> = text(a, &c.name);
    let open: usize = a.add_node(
        &Spec::node(OPEN, &s2)
            .prop(BOOL, "ExecuteEveryFrame", b(false))
            .constant(BOOL, "IsNeedOpenUI", b(true))
            .constant(BOOL, "IsRequestedByArea", b(false))
            .constant(BOOL, "IsSmallSize", b(true))
            .constant(STR, "LocationName", loc),
    )?;
    let rest: usize = a.add_node(&Spec::node(IDLE, &s3))?;
    let seq: usize = a.add_node(
        &Spec::composite(SEQUENTIAL, &s4)
            .prop(S32, "BusyPolicy", s32(0))
            .prop(S32, "NumLoop", s32(0))
            .prop(S32, "PlayPolicy", s32(0))
            .prop(S32, "ResultPolicy", s32(0))
            .prop(BOOL, "IsDelayJudge", b(false))
            .prop(BOOL, "IsLoop", b(false))
            .prop(BOOL, "IsUpdateNextInFrame", b(true))
            .kid(wait, "")
            .kid(open, "")
            .kid(rest, ""),
    )?;
    let off: usize = a.add_node(&Spec::node(IDLE, &s5))?;
    let mut sel: Spec = Spec::composite(SELECTOR, &s6)
        .prop(S32, "CalculateTiming", s32(0))
        .prop(BOOL, "ChildFrameSync", b(false))
        .prop(BOOL, "InputValue", b(false))
        .prop(BOOL, "IsNoSelectWhenChildBusy", b(false))
        .linked(BOOL, "Input", input, 0)
        .kid(seq, "True")
        .kid(off, "False");
    sel.link_extra = 8;
    a.add_node(&sel)
}

/// Link's scheduler graph with the cards added beside what it ran before.
pub fn graft(raw: &[u8], cs: &[Card]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(ACTIVE).is_empty() {
        return Err(E::Format("song card: the scheduler graph already watches the music"));
    }
    let old: usize = root(&a).ok_or(E::Format("song card: the scheduler graph has no root"))?;
    let mut sels: Vec<usize> = Vec::new();
    for c in cs {
        sels.push(card(&mut a, c)?);
    }
    let mut top: Spec = Spec::composite(SIMULTANEOUS, "ootrr-song#root").prop(S32, "EndPolicy", s32(0)).prop(S32, "ResultPolicy", s32(0)).kid(old, "");
    for s in &sels {
        top = top.kid(*s, "");
    }
    let new: usize = a.add_node(&top)?;
    set_root(&mut a, new)?;
    let bad: Vec<String> = crate::ainb::audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("song card: the scheduler graph has problems: {}", bad.join("; "))));
    }
    a.write()
}

fn row_id(name: &str) -> String {
    format!("Work/Location/{name}.game__location__Location.gyml")
}

/// The location table with a row for each card, all its values left at the game's defaults
/// (as the Lost Woods row is). Rows of an earlier card build are replaced.
pub fn rows(raw: &[u8], cs: &[Card]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("song card: the location table is not a list"))?;
    let ours: String = format!("Work/Location/{PREFIX}");
    list.retain(|r| !r.get(ROW).and_then(|v| v.as_str()).is_some_and(|id| id.starts_with(&ours)));
    for c in cs {
        let id: String = row_id(&c.name);
        let at: usize = list.partition_point(|r| r.get(ROW).and_then(|v| v.as_str()).unwrap_or("") < id.as_str());
        list.insert(at, Node::Map(vec![(ROW.to_string(), Node::Str(id))]));
    }
    y.write()
}

/// A language archive with each card's text in its location texts.
pub fn texts(raw: &[u8], cs: &[Card]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let file: &Entry = sarc::get(&es, TEXT).ok_or(E::Format("song card: a language archive has no location texts"))?;
    let mut m: msbt::Msbt = msbt::parse(&file.data)?;
    for c in cs {
        m.put_tokens(&c.name, &tokens(c))?;
    }
    sarc::set(&mut es, TEXT, m.write()?);
    sarc::write(&es)
}

/// The seed's own copy of `rel` when it has one, else the game's: (compressed, plain).
fn read(mod_root: &P, rf: &mut Romfs, rel: &str) -> Res<(Vec<u8>, Vec<u8>)> {
    let at: PB = mod_root.join("romfs").join(rel);
    let z: Vec<u8> = if at.is_file() { fs::read(&at)? } else { rf.read(rel)? };
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    Ok((z, raw))
}

fn write(mod_root: &P, rel: &str, data: &[u8]) -> Res<()> {
    let at: PB = mod_root.join("romfs").join(rel);
    if let Some(d) = at.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&at, data)?;
    Ok(())
}

/// Adds the song cards for `heard` to the seed at `mod_root`. Returns the build note.
pub fn apply(mod_root: &P, romfs: &P, heard: &[Heard]) -> Res<Vec<String>> {
    let cs: Vec<Card> = cards(heard);
    if cs.is_empty() {
        return Ok(vec!["Song card: no area music was changed, so no song card is shown.".to_string()]);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let table_at: PB = mod_root.join("romfs").join(rsizetable::TABLE_PATH);
    let mut t: Rst = match fs::read(&table_at) {
        Ok(b) if !b.is_empty() => Rst::parse(&rf.zs.decompress(&b)?)?,
        _ => rsizetable::load(&mut rf)?,
    };
    // The packs hold the same graph, so all get the same new one and its size row grows once.
    let mut graph: Option<(Vec<u8>, Vec<u8>)> = None;
    for rel in PACKS {
        let (z, raw) = read(mod_root, &mut rf, rel)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        let old: Vec<u8> = sarc::get(&es, SCHEDULER).ok_or_else(|| E::Msg(format!("song card: {rel} has no scheduler graph")))?.data.clone();
        let new: Vec<u8> = match &graph {
            Some((was, g)) if *was == old => g.clone(),
            Some(_) => return Err(E::Format("song card: the player packs hold different scheduler graphs")),
            None => {
                let g: Vec<u8> = graft(&old, &cs)?;
                t.grow(SCHEDULER, old.len() as u64, g.len() as u64, MARGIN)?;
                graph = Some((old, g.clone()));
                g
            }
        };
        sarc::set(&mut es, SCHEDULER, new);
        let out: Vec<u8> = sarc::write(&es)?;
        t.grow(rel, raw.len() as u64, out.len() as u64, MARGIN)?;
        write(mod_root, rel, &zs::compress_raw(&out, zs::dict_of(&z))?)?;
    }
    let (z, raw) = read(mod_root, &mut rf, TABLE)?;
    let out: Vec<u8> = rows(&raw, &cs)?;
    t.grow(TABLE, raw.len() as u64, out.len() as u64, MARGIN)?;
    write(mod_root, TABLE, &zs::compress_raw(&out, zs::dict_of(&z))?)?;
    let mut langs: usize = 0;
    for rel in crate::hints::languages(&rf)? {
        let (z, raw) = read(mod_root, &mut rf, &rel)?;
        let out: Vec<u8> = texts(&raw, &cs)?;
        t.grow(&rel, raw.len() as u64, out.len() as u64, MARGIN)?;
        write(mod_root, &rel, &zs::compress_raw(&out, zs::dict_of(&z))?)?;
        langs += 1;
    }
    write(mod_root, rsizetable::TABLE_PATH, &t.to_zs()?)?;
    let events: usize = cs.iter().map(|c| c.events.len()).sum();
    Ok(vec![format!(
        "Song card: when area music starts, a small card names the song ({} titles over {events} music events, {langs} languages). Battle, boss and fanfare music show no card. Untested in game.",
        cs.len()
    )])
}

/// The cosmetics, then the song card when it is asked for.
pub fn cosmetics(mod_root: &P, romfs: &P, c: &Cosmetics) -> Res<Vec<String>> {
    let (mut notes, heard): (Vec<String>, Vec<Heard>) = cosmetic::apply_heard(mod_root, romfs, c)?;
    if c.now_playing {
        notes.extend(apply(mod_root, romfs, &heard)?);
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(event: &str, title: &str) -> Heard {
        Heard { event: event.to_string(), title: title.to_string() }
    }

    fn sample() -> Vec<Card> {
        cards(&[h("BGM_KokiriForest", "Goron City"), h("BGM_FishingPond_Child", "Mega Man 2 - Wily Stage 1"), h("BGM_KakarikoVillage_Child", "Mega Man 2 - Wily Stage 1")])
    }

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn titles_are_cleaned_and_cut() {
        assert_eq!(clean("  Zelda's   Lullaby\t(Remix) "), "Zelda's Lullaby (Remix)");
        assert_eq!(clean("Pokémon \u{1f3b5} Route 1"), "Pokémon Route 1");
        let long: String = clean(&"word ".repeat(20));
        assert_eq!(long.chars().count(), MOST - 3 + 3);
        assert!(long.ends_with("..."));
        assert_eq!(clean("\u{1f3b5}"), "");
        assert_eq!(clean("\u{266a} Song"), "Song", "the card's font has no music note");
        let zelda: &str = "The Legend of Zelda: Ocarina of Time - Angel Teardrops (Song of Storms Remix)";
        assert_eq!(clean(zelda), "The Legend of Zelda: Ocarina of Time - Angel Teardrops", "the closing note goes first");
        assert_eq!(clean("(Intro)"), "(Intro)");
        let fits: &str = "Dragon Quest - Overworld (Final Fantasy)";
        assert_eq!(clean(fits), fits, "a title that fits keeps its note");
    }

    #[test]
    fn long_titles_get_smaller_text() {
        assert_eq!(size_for(FIT), 100);
        assert_eq!(size_for(FIT * 2), 50.max(SMALLEST as u16));
        assert_eq!(size_for(40), 75);
        assert_eq!(size_for(MOST), SMALLEST as u16);
        let c: Card = Card { name: "OOTRR_Music_00".to_string(), text: "Dragon Quest - Overworld (Final Fantasy)".to_string(), size: 75, events: Vec::new() };
        assert_eq!(tokens(&c)[0], Tok::Code { grp: 0, kind: 2, args: vec![75, 0] });
        assert_eq!(msbt::to_markup(&tokens(&c)), "{0.2:4b00}Dragon Quest - Overworld (Final Fantasy)");
        let short: Card = Card { size: 100, text: "Goron City".to_string(), ..c };
        assert_eq!(tokens(&short), vec![Tok::Text("Goron City".to_string())]);
    }

    #[test]
    fn one_card_per_title_with_every_event_that_plays_it() {
        let cs: Vec<Card> = sample();
        assert_eq!(cs.len(), 2);
        assert_eq!(cs[0], Card { name: "OOTRR_Music_00".to_string(), text: "Goron City".to_string(), size: 100, events: vec!["BGM_KokiriForest".to_string()] });
        assert_eq!(cs[1].name, "OOTRR_Music_01");
        assert_eq!(cs[1].events, ["BGM_FishingPond_Child", "BGM_KakarikoVillage_Child"]);
        assert!(cards(&[h("BGM_X", "\u{1f3b5}")]).is_empty(), "a title with nothing left shows no card");
    }

    #[test]
    fn rows_go_in_order_and_replace_an_earlier_build() {
        let row = |n: &str| Node::Map(vec![(ROW.to_string(), Node::Str(row_id(n)))]);
        let y: Byml = Byml { root: Node::Arr(vec![row("KokiriForest"), row("ZoraRiver")]), version: 7, big: false };
        let once: Vec<u8> = rows(&y.write().unwrap(), &sample()).unwrap();
        let twice: Vec<u8> = rows(&once, &sample()).unwrap();
        assert_eq!(once, twice);
        let ids: Vec<String> = Byml::parse(&twice).unwrap().root.as_arr().unwrap().iter().map(|r| r.get(ROW).unwrap().as_str().unwrap().to_string()).collect();
        assert_eq!(ids, [row_id("KokiriForest"), row_id("OOTRR_Music_00"), row_id("OOTRR_Music_01"), row_id("ZoraRiver")]);
    }

    /// The element `name` input of `i` reads, through a bool link.
    fn reads(a: &Ainb, i: usize, name: &str) -> usize {
        a.input(BOOL, a.find_in(i, BOOL, name).unwrap()).unwrap().src as usize
    }

    /// The music events a selector's input is true for.
    fn watched(a: &Ainb, i: usize) -> Vec<String> {
        match a.el_name(i) {
            ACTIVE => vec![a.in_str(i, "BgmName").unwrap().to_string()],
            EITHER => [watched(a, reads(a, i, "ValueA")), watched(a, reads(a, i, "ValueB"))].concat(),
            x => panic!("unexpected {x}"),
        }
    }

    fn kids(a: &Ainb, i: usize) -> Vec<(usize, String)> {
        a.params[i].group(2).iter().map(|p| (p.a as usize, a.s(p.b).to_string())).collect()
    }

    #[test]
    fn the_real_scheduler_watches_each_title_and_keeps_its_old_root() {
        let Some(mut rf) = real() else {
            return;
        };
        let cs: Vec<Card> = sample();
        let mut graphs: Vec<Vec<u8>> = Vec::new();
        for rel in PACKS {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(rel).unwrap()).unwrap();
            graphs.push(sarc::get(&es, SCHEDULER).unwrap().data.clone());
        }
        assert!(graphs.iter().all(|g| *g == graphs[0]), "the player packs hold the same scheduler graph");
        let before: Ainb = Ainb::parse(&graphs[0]).unwrap();
        let old: usize = root(&before).unwrap();
        let out: Vec<u8> = graft(&graphs[0], &cs).unwrap();
        assert!(graft(&out, &cs).is_err(), "a second graft is refused");
        let a: Ainb = Ainb::parse(&out).unwrap();
        assert!(crate::ainb::audit(&a).is_empty());
        let top: usize = root(&a).unwrap();
        let tops: Vec<usize> = kids(&a, top).into_iter().map(|k| k.0).collect();
        assert_eq!(tops[0], old, "the old root runs first, as before");
        assert_eq!(tops.len(), 1 + cs.len());
        for (sel, c) in tops[1..].iter().zip(&cs) {
            assert_eq!(a.el_type(*sel), SELECTOR);
            let mut seen: Vec<String> = watched(&a, reads(&a, *sel, "Input"));
            seen.sort();
            assert_eq!(seen, c.events);
            let branch: Vec<(usize, String)> = kids(&a, *sel);
            assert_eq!(branch.iter().map(|k| k.1.as_str()).collect::<Vec<_>>(), ["True", "False"]);
            assert_eq!(a.el_name(branch[1].0), IDLE);
            let steps: Vec<&str> = kids(&a, branch[0].0).iter().map(|k| a.el_name(k.0)).collect::<Vec<_>>().into_iter().collect();
            assert_eq!(steps, [COUNTER, OPEN, IDLE], "wait, open the card, then idle until the music stops");
            let open: usize = kids(&a, branch[0].0)[1].0;
            assert_eq!(a.in_str(open, "LocationName"), Some(c.name.as_str()));
        }
        let shown: String = crate::ainb::show::show(&a);
        assert!(shown.contains("in bool IsRequestedByArea = false"));
        assert!(shown.contains("in bool IsSmallSize = true"));
        assert!(shown.contains(&format!("in f32 BaseFrameTime = {WAIT}")));
    }

    #[test]
    fn the_real_tables_get_rows_and_texts() {
        let Some(mut rf) = real() else {
            return;
        };
        let cs: Vec<Card> = sample();
        let raw: Vec<u8> = rf.read_zs(TABLE).unwrap();
        let before: usize = Byml::parse(&raw).unwrap().root.as_arr().unwrap().len();
        let y: Byml = Byml::parse(&rows(&raw, &cs).unwrap()).unwrap();
        let ids: Vec<&str> = y.root.as_arr().unwrap().iter().map(|r| r.get(ROW).unwrap().as_str().unwrap()).collect();
        assert_eq!(ids.len(), before + 2);
        assert!(ids.windows(2).all(|w| w[0] < w[1]), "rows stay in order");
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(langs.len() > 1);
        for rel in &langs {
            let out: Vec<u8> = texts(&rf.read_zs(rel).unwrap(), &cs).unwrap();
            let es: Vec<Entry> = sarc::parse(&out).unwrap();
            let m: msbt::Msbt = msbt::parse(&sarc::get(&es, TEXT).unwrap().data).unwrap();
            assert_eq!(m.text("OOTRR_Music_01").unwrap(), vec![Tok::Text("Mega Man 2 - Wily Stage 1".to_string())], "{rel}");
            assert!(m.text("KokiriForest").is_ok(), "{rel}: the game's own places stay");
        }
    }

    #[test]
    fn a_real_seed_gets_both_packs_the_table_every_language_and_size_rows() {
        let Some(mut rf) = real() else {
            return;
        };
        let root_dir: PB = ootrr_game::test_romfs::path();
        let d: PB = std::env::temp_dir().join(format!("ootrr_now_playing_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let heard: Vec<Heard> = vec![h("BGM_KokiriForest", "Goron City"), h("BGM_HyruleField", "Kokiri Forest")];
        let notes: Vec<String> = apply(&d, &root_dir, &heard).unwrap();
        assert!(notes[0].contains("2 titles over 2 music events"), "{notes:?}");
        let t: Rst = Rst::parse(&rf.zs.decompress(&fs::read(d.join("romfs").join(rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let mut files: Vec<String> = PACKS.iter().map(|s| s.to_string()).collect();
        files.push(TABLE.to_string());
        files.extend(crate::hints::languages(&rf).unwrap());
        for rel in &files {
            let real: u64 = rf.zs.decompress(&fs::read(d.join("romfs").join(rel)).unwrap()).unwrap().len() as u64;
            if let Some(now) = t.get(rel) {
                assert!(u64::from(now) >= real, "{rel}: size row {now} < {real}");
            }
        }
        let mut graphs: Vec<Vec<u8>> = Vec::new();
        for rel in PACKS {
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fs::read(d.join("romfs").join(rel)).unwrap()).unwrap()).unwrap();
            graphs.push(sarc::get(&es, SCHEDULER).unwrap().data.clone());
        }
        let g: usize = graphs[0].len();
        assert!(graphs.iter().all(|x| *x == graphs[0]), "every pack gets the same graph");
        if let Some(now) = t.get(SCHEDULER) {
            assert!(now as usize >= g, "the scheduler graph's own size row");
        }
        assert!(apply(&d, &root_dir, &heard).is_err(), "a seed that already has the cards is refused");
        let _ = fs::remove_dir_all(&d);
    }

    /// Every pack is read (about forty seconds in release), so this is a heavy test.
    #[test]
    fn the_pack_list_matches_the_game() {
        let Ok(root) = ootrr_game::test_romfs::env_var() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let mut found: Vec<String> = Vec::new();
        for f in rf.list("Pack").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")) {
            if sarc::parse(&rf.read_zs(&f).unwrap()).unwrap().iter().any(|e| e.name == SCHEDULER) {
                found.push(f);
            }
        }
        found.sort();
        assert_eq!(found, PACKS);
    }
}
