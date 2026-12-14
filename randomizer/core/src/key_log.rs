use crate::bfevfl::flow::NONE;
use crate::bool_exp::{tok, OP_BOOL, OP_NOT, OP_OR};
use crate::boss_souls::{Boss, Mode};
use crate::bfevfl::{Bf, Case, Cont, Entry, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::error::{Error, Res};
use crate::flags::hash_name;
use crate::msbt::{self, Msbt};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::silver;
use crate::staging::Out;
use crate::quest_events::Ev;
use crate::world::{Placement, World};

pub const MENU_PACK: &str = "Pack/Bootup.Nin_Ounce_NVN2.pack.zs";
pub const MENU_FILE: &str = "Game/UI/ChallengeMenu/ChallengeMenuTable/ChallengeMenuTable.game__ui__ChallengeMenuTable.bgyml";
pub const TABLE: &str = "RSDB/Challenge.Product.111.rstbl.byml.zs";
pub const MENU_OPEN: &str = "UI_IsFinishChallengeMenuOpenEvent";
pub const PARENT: &str = "OOTRR_DungeonKeys";
pub const OTHER: &str = "OOTRR_OtherKeys";
pub const BOOT_FLOW: &str = "DefaultBootEvent";
pub const UPDATE: &str = "OOTRRKeyUpdate";
pub const SOUL_FOUND: &str = "Boss Soul: Obtained";
pub const SOUL_MISSING: &str = "Boss Soul: Unobtained";
const SOUL_DESCRIPTION: &str = "The boss soul for this location.";
const SOUL_HEADING: &str = "Boss Soul";
pub const INTRO: &str = "OOTRRKeyIntro";
pub const GET_FLOW: &str = "GetPouchContent";
pub const GET_CHECK: &str = "OOTRREventCheck";
const WINDOW_PREFIX: &str = "OpenGetWindow";
const ROW_ID: &str = "__RowId";
const TEMPLATE_ROW: &str = "Work/Challenge/SubEvent_GetMelodySun.game__challenge__Challenge.gyml";
const TEMPLATE_FLAG: &str = "Step_SubEvent_GetMelodySun";
const TEMPLATE_TEXT: &str = "ChallengeMsg/Info_Meet_DekuTree.msbt";
const ANY_FLAG: &str = "IsGet.Weapon_Sword_Kokiri";
const ALWAYS: &str = "OOTRR_Keys_Always_Exp";
const DESCRIPTION: &str = "Total keys earned for this location.";
const SUMMARY: &str = "Tracks your current keys and total keys found.";
const HEADING: &str = "Keys";
pub const TRI: &str = "OOTRR_TriforceHunt";
const PARENT_PAD: usize = 12;
const MAIN: u32 = 460_120_899;
const DROPPED: [&str; 6] = ["DependFlagName", "GameSafetySetting", "RequestActor", "RequestLocation", "IsCompleteTarget", "IsListAdventureLog"];
const PARENT_PANEL: &str = "DoorOfTime";
const CHILD_PANEL: &str = "Get_StoneOfFire";
const EVENT_PANEL: &str = "Meet_DekuTree";
const OURS: &str = "OOTRR_";
const QUIET: &str = "IsNotChangeAdventureLog";
const STEP: &str = "Tracking";
const DONE: &str = "Complete";
const PREFIX: &str = "OOTRRKeys";
const CHECKLIST_KEYS: [&str; 3] = ["NextActionContent", "UseNextActionContentStep", "IsDisplayGameDataFalse"];
const TRUE: u32 = 0;
const FALSE: u32 = 1;
pub const PARSE_ROOM: u64 = 0x400;
pub const SILVER_ONLY: Dungeon = dg("IceCavern", "Ice Cavern", "Ice Cavern", false);
pub const TCG_ONLY: Dungeon = dg("TreasureChestGame", "Treasure Chest Game", "Treasure Chest Game", false);
const TCG_KEYS: usize = 6;
const SILVER_HEADING: &str = "Silver Rupees";
const SILVER_DESCRIPTION: &str = "Silver Rupees found for this location.";
pub const SILVER_LINES: [(&str, &str, &str); 5] = [
    ("Forest", "InsideGanonCastle", "Forest Trial Silver Rupees"),
    ("Light", "InsideGanonCastle", "Light Trial Silver Rupees"),
    ("IceBlock", "IceCavern", "Silver Rupees"),
    ("Well", "BottomOfTheWell", "Silver Rupees"),
    ("GtgSlopes", "GerudoTrainingGround", "Silver Rupees"),
];

pub struct Dungeon {
    pub data: &'static str,
    pub title: &'static str,
    pub logic: &'static str,
    pub boss: bool,
}

const fn dg(data: &'static str, title: &'static str, logic: &'static str, boss: bool) -> Dungeon {
    Dungeon { data, title, logic, boss }
}

pub const DUNGEONS: [Dungeon; 8] = [
    dg("ForestTemple", "Forest Temple", "Forest Temple", true),
    dg("FireTemple", "Fire Temple", "Fire Temple", true),
    dg("WaterTemple", "Water Temple", "Water Temple", true),
    dg("ShadowTemple", "Shadow Temple", "Shadow Temple", true),
    dg("SpiritTemple", "Spirit Temple", "Spirit Temple", true),
    dg("BottomOfTheWell", "Bottom of the Well", "Bottom of the Well", false),
    dg("GerudoTrainingGround", "Gerudo Proving Grounds", "Gerudo Training Ground", false),
    dg("InsideGanonCastle", "Ganon's Castle", "Ganons Castle", true),
];

pub const SOUL_DUNGEONS: [(&str, &str); 6] = [
    ("ForestTemple", "Phantom"),
    ("FireTemple", "Volvagia"),
    ("WaterTemple", "Morpha"),
    ("ShadowTemple", "Bongo"),
    ("SpiritTemple", "Twinrova"),
    ("InsideGanonCastle", "Ganon"),
];

pub struct SoulOnly {
    pub data: &'static str,
    pub title: &'static str,
    pub tag: &'static str,
}

pub const SOUL_ONLY: [SoulOnly; 3] = [
    SoulOnly { data: "InsideTheDekuTree", title: "Inside the Deku Tree", tag: "Gohma" },
    SoulOnly { data: "DodongoCavern", title: "Dodongo's Cavern", tag: "Dodongo" },
    SoulOnly { data: "InsideJabuJabuBelly", title: "Jabu-Jabu's Belly", tag: "Barinade" },
];

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub caps: Vec<u32>,
    pub souls: Mode,
    pub events: Vec<Ev>,
    pub silver: bool,
    pub tcg: bool,
    pub triforce: Option<(u16, bool)>,
}

pub fn start_ops() -> crate::start_state::Ops {
    crate::start_state::Ops { flags: vec![(MENU_OPEN.to_string(), true)], ..Default::default() }
}

fn no_boss(dn: &Dungeon) -> String {
    format!("OOTRR_Keys_{}_NoBoss_Exp", dn.data)
}

pub fn silver_on(seed: &SeedFile) -> bool {
    !crate::slice::silver_rooms::swapped(seed).is_empty()
}

pub fn silver_flag(tag: &str) -> String {
    format!("OOTRR_Silver_{tag}_Exp")
}

fn silver_rooms_of(dn: &Dungeon, silver: bool) -> Vec<(&'static str, &'static str)> {
    SILVER_LINES.iter().filter(|l| silver && l.1 == dn.data).map(|l| (l.0, l.2)).collect()
}

fn silver_checklist(dn: &Dungeon, silver: bool) -> Vec<String> {
    silver_rooms_of(dn, silver).into_iter().map(|(tag, _)| silver_flag(tag)).collect()
}

fn silver_texts(dn: &Dungeon, silver: bool, from: usize) -> Res<Vec<(String, String)>> {
    silver_rooms_of(dn, silver)
        .into_iter()
        .enumerate()
        .map(|(i, (tag, label))| Ok((format!("{STEP}_NextActionContent_{:02}", from + i), format!("{label}: {}/{}", number_tag(&silver::count_flag(tag)?)?, silver::ROOMS[0].spots.len()))))
        .collect()
}

fn always() -> Vec<Node> {
    let any: u64 = hash_name(ANY_FLAG) as u64;
    vec![tok(OP_BOOL, Some(any)), tok(OP_BOOL, Some(any)), tok(OP_NOT, None), tok(OP_OR, None)]
}

const PANEL_LINES: usize = 5;

fn silver_here(dn: &Dungeon, souls: Mode, silver: bool) -> bool {
    silver && checklist(dn, souls).len() + silver_rooms_of(dn, true).len() <= PANEL_LINES
}

fn checklist(dn: &Dungeon, souls: Mode) -> Vec<String> {
    let mut v: Vec<String> = vec![ALWAYS.to_string()];
    if dn.boss {
        v.push(key_flag(dn, "IsGetBossKey"));
        v.push(no_boss(dn));
    }
    if let Some(b) = soul_of(dn.data, souls) {
        v.push(b.flag.to_string());
        v.push(no_soul(b));
    }
    v
}

pub fn soul_of(data: &str, souls: Mode) -> Option<&'static Boss> {
    let tag: &str = SOUL_DUNGEONS.iter().find(|(d, _)| *d == data).map(|(_, t)| *t).or_else(|| SOUL_ONLY.iter().find(|r| r.data == data).map(|r| r.tag))?;
    souls.bosses().iter().find(|b| b.tag == tag)
}

fn soul_rows(souls: Mode) -> Vec<(&'static SoulOnly, &'static Boss)> {
    SOUL_ONLY.iter().filter_map(|r| soul_of(r.data, souls).map(|b| (r, b))).collect()
}

pub fn soul_row_id(r: &SoulOnly) -> String {
    format!("OOTRR_Keys_{}", r.data)
}

fn no_soul(b: &Boss) -> String {
    format!("OOTRR_Souls_{}_NoSoul_Exp", b.tag)
}

fn soul_checklist(b: &Boss) -> Vec<String> {
    vec![b.flag.to_string(), no_soul(b)]
}

fn line(n: usize) -> String {
    format!("{STEP}_NextActionContent_{n:02}")
}

pub fn child_id(dn: &Dungeon) -> String {
    format!("OOTRR_Keys_{}", dn.data)
}

fn key_flag(dn: &Dungeon, member: &str) -> String {
    crate::dungeon_credit::flag(dn.data, member)
}

fn number_tag(name: &str) -> Res<String> {
    let n: u16 = u16::try_from(name.len()).map_err(|_| Error::Format("key log: flag name too long"))?;
    let mut hex: String = String::new();
    for b in n.to_le_bytes().into_iter().chain(name.bytes()).chain([0xFF, 0xFF, 0x00]) {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(format!("{{2.1:{hex}}}"))
}

pub fn plan(d: &Data, seed: &SeedFile, souls: Mode) -> Res<Plan> {
    let (w, pl): (World, Placement) = crate::slice::starts::rebuild(d, seed)?;
    let away: Vec<(crate::gift_keys::Item, &'static str)> = crate::slice::data::extra_dungeon_items();
    let caps: Vec<u32> = DUNGEONS
        .iter()
        .map(|dn| {
            let here: usize = match w.item(&format!("Small Key ({})", dn.logic)) {
                Some(k) => w.real.iter().filter(|l| pl.get(**l) == Some(k)).count() * crate::key_rings::amount(dn.data) as usize,
                None => 0,
            };
            let n: usize = here + away.iter().filter(|(i, g)| *i == crate::gift_keys::Item::Small && *g == dn.data).count();
            u32::try_from(n).unwrap_or(u32::MAX)
        })
        .collect();
    Ok(Plan { caps, souls, events: Vec::new(), silver: silver_on(seed), tcg: false, triforce: None })
}

pub fn read_flags() -> Vec<String> {
    let mut v: Vec<String> = vec![ANY_FLAG.to_string()];
    for dn in &DUNGEONS {
        v.push(key_flag(dn, "SmallKeyTotalNum"));
        v.push(key_flag(dn, "SmallKeyNum"));
        if dn.boss {
            v.push(key_flag(dn, "IsGetBossKey"));
        }
    }
    v
}

struct Quest {
    id: String,
    texts: Vec<(String, String)>,
}

fn tri_quest(goal: u16, ganon: bool) -> Res<Quest> {
    let how: &str = if ganon { "Find all of the pieces and defeat Ganon to win." } else { "Find all of the pieces to win." };
    let text: String = format!("{how}\nTriforce Pieces: {}/{goal}", number_tag(crate::triforce::COUNTER)?);
    Ok(Quest {
        id: TRI.to_string(),
        texts: vec![
            ("Name".to_string(), "Triforce Hunt".to_string()),
            ("Ready".to_string(), text.clone()),
            (STEP.to_string(), text.clone()),
            ("Complete".to_string(), text),
        ],
    })
}

fn quests(p: &Plan) -> Res<Vec<Quest>> {
    let mut v: Vec<Quest> = match p.triforce {
        Some((goal, ganon)) => vec![tri_quest(goal, ganon)?],
        None => Vec::new(),
    };
    v.extend(p.events.iter().map(|e| Quest {
        id: e.id(),
        texts: vec![
            ("Name".to_string(), e.title.to_string()),
            ("Ready".to_string(), e.line()),
            (STEP.to_string(), e.line()),
            ("Complete".to_string(), e.line()),
        ],
    }));
    v.push(Quest {
        id: PARENT.to_string(),
        texts: vec![
            ("Name".to_string(), "Dungeon Keys".to_string()),
            ("Ready".to_string(), SUMMARY.to_string()),
            (STEP.to_string(), format!("{SUMMARY}{}", "\n".repeat(PARENT_PAD))),
            ("Complete".to_string(), format!("{SUMMARY}{}", "\n".repeat(PARENT_PAD))),
        ],
    });
    for (r, _) in soul_rows(p.souls) {
        v.push(Quest {
            id: soul_row_id(r),
            texts: vec![
                ("Name".to_string(), r.title.to_string()),
                ("Ready".to_string(), SOUL_DESCRIPTION.to_string()),
                ("Ready_NextAction".to_string(), SOUL_HEADING.to_string()),
                (STEP.to_string(), SOUL_DESCRIPTION.to_string()),
                (format!("{STEP}_NextAction"), SOUL_HEADING.to_string()),
                (line(0), SOUL_FOUND.to_string()),
                (line(1), SOUL_MISSING.to_string()),
                ("Complete".to_string(), SOUL_DESCRIPTION.to_string()),
            ],
        });
    }
    for (dn, cap) in DUNGEONS.iter().zip(&p.caps) {
        let mut texts: Vec<(String, String)> = vec![
            ("Name".to_string(), dn.title.to_string()),
            ("Ready".to_string(), DESCRIPTION.to_string()),
            ("Ready_NextAction".to_string(), HEADING.to_string()),
            (STEP.to_string(), DESCRIPTION.to_string()),
            (format!("{STEP}_NextAction"), HEADING.to_string()),
            (line(0), format!("Small Keys: {} ({}/{cap} Found)", number_tag(&key_flag(dn, "SmallKeyNum"))?, number_tag(&key_flag(dn, "SmallKeyTotalNum"))?)),
            ("Complete".to_string(), DESCRIPTION.to_string()),
        ];
        let mut n: usize = 1;
        if dn.boss {
            texts.push((line(1), "Boss Key: 1/1".to_string()));
            texts.push((line(2), "Boss Key: 0/1".to_string()));
            n = 3;
        }
        if soul_of(dn.data, p.souls).is_some() {
            texts.push((line(n), SOUL_FOUND.to_string()));
            texts.push((line(n + 1), SOUL_MISSING.to_string()));
        }
        texts.extend(silver_texts(dn, silver_here(dn, p.souls, p.silver), checklist(dn, p.souls).len())?);
        v.push(Quest { id: child_id(dn), texts });
    }
    if p.silver {
        let mut texts: Vec<(String, String)> = vec![
            ("Name".to_string(), SILVER_ONLY.title.to_string()),
            ("Ready".to_string(), SILVER_DESCRIPTION.to_string()),
            ("Ready_NextAction".to_string(), SILVER_HEADING.to_string()),
            (STEP.to_string(), SILVER_DESCRIPTION.to_string()),
            (format!("{STEP}_NextAction"), SILVER_HEADING.to_string()),
            ("Complete".to_string(), SILVER_DESCRIPTION.to_string()),
        ];
        texts.extend(silver_texts(&SILVER_ONLY, true, 0)?);
        v.push(Quest { id: child_id(&SILVER_ONLY), texts });
    }
    if p.tcg {
        v.push(Quest {
            id: OTHER.to_string(),
            texts: vec![
                ("Name".to_string(), "Other".to_string()),
                ("Ready".to_string(), SUMMARY.to_string()),
                (STEP.to_string(), format!("{SUMMARY}{}", "\n".repeat(PARENT_PAD))),
                ("Complete".to_string(), format!("{SUMMARY}{}", "\n".repeat(PARENT_PAD))),
            ],
        });
        v.push(Quest {
            id: child_id(&TCG_ONLY),
            texts: vec![
                ("Name".to_string(), TCG_ONLY.title.to_string()),
                ("Ready".to_string(), DESCRIPTION.to_string()),
                ("Ready_NextAction".to_string(), HEADING.to_string()),
                (STEP.to_string(), DESCRIPTION.to_string()),
                (format!("{STEP}_NextAction"), HEADING.to_string()),
                (line(0), format!("Small Keys: {}/{TCG_KEYS}", number_tag(crate::slice::tcg_keys::COUNT)?)),
                ("Complete".to_string(), DESCRIPTION.to_string()),
            ],
        });
    }
    Ok(v)
}

fn ids(souls: Mode, silver: bool, tcg: bool) -> Vec<String> {
    std::iter::once(PARENT.to_string()).chain(child_ids(souls, silver, false)).chain(tcg.then(|| [OTHER.to_string(), child_id(&TCG_ONLY)]).into_iter().flatten()).collect()
}

fn child_ids(souls: Mode, silver: bool, tcg: bool) -> Vec<String> {
    soul_rows(souls).into_iter().map(|(r, _)| soul_row_id(r)).chain(DUNGEONS.iter().map(child_id)).chain(silver.then(|| child_id(&SILVER_ONLY))).chain(tcg.then(|| child_id(&TCG_ONLY))).collect()
}

fn all_ids(evs: &[Ev], souls: Mode, silver: bool, tcg: bool) -> Vec<String> {
    evs.iter().map(Ev::id).chain(ids(souls, silver, tcg)).collect()
}

fn tri_ids(tri: bool) -> Vec<String> {
    if tri { vec![TRI.to_string()] } else { Vec::new() }
}

pub fn row_id(q: &str) -> String {
    format!("Work/Challenge/{q}.game__challenge__Challenge.gyml")
}

pub fn flag(q: &str) -> String {
    format!("Step_{q}")
}

pub fn text_file(q: &str) -> String {
    format!("ChallengeMsg/Info_{q}.msbt")
}

fn id_of(r: &Node) -> &str {
    r.get(ROW_ID).and_then(Node::as_str).unwrap_or("")
}

fn hash_of(r: &Node) -> Option<u32> {
    match r.get("Hash") {
        Some(Node::U32(h)) => Some(*h),
        _ => None,
    }
}

pub fn edit_table(y: &mut Byml, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<usize> {
    let rows: &mut Vec<Node> = y.root.as_arr_mut().ok_or(Error::Format("key log: the quest table is not a list"))?;
    if rows.iter().any(|r| id_of(r) == row_id(PARENT)) {
        return Err(Error::Format("key log: the quest table already has the key quests"));
    }
    let base: Node = rows.iter().find(|r| id_of(r) == TEMPLATE_ROW).cloned().ok_or(Error::Format("key log: no template quest row"))?;
    let step: Node = base.get("Steps").and_then(Node::as_arr).and_then(|s| s.first()).cloned().ok_or(Error::Format("key log: the template quest has no steps"))?;
    let qs: Vec<String> = tri_ids(tri).into_iter().chain(all_ids(evs, souls, silver, tcg)).collect();
    for q in &qs {
        let mut r: Node = base.clone();
        for k in DROPPED {
            r.remove(k);
        }
        r.set(ROW_ID, Node::Str(row_id(q)));
        r.set("Category", Node::U32(MAIN));
        if child_ids(souls, silver, tcg).contains(q) {
            r.set("IsListAdventureLog", Node::Bool(false));
        }
        let steps: Vec<Node> = ["Ready", STEP]
            .iter()
            .map(|s| {
                let mut x: Node = step.clone();
                x.set("Name", Node::Str((*s).to_string()));
                x
            })
            .collect();
        r.set("Steps", Node::Arr(steps));
        rows.push(r);
    }
    Ok(qs.len())
}

pub fn quiet_steps(y: &mut Byml) -> Res<usize> {
    let rows: &mut Vec<Node> = y.root.as_arr_mut().ok_or(Error::Format("key log: the quest table is not a list"))?;
    let ours: String = format!("Work/Challenge/{OURS}");
    let mut seen: usize = 0;
    let mut n: usize = 0;
    for r in rows.iter_mut() {
        let mine: bool = id_of(r).starts_with(&ours);
        let Some(steps) = r.get_mut("Steps").and_then(Node::as_arr_mut) else { continue };
        for st in steps.iter_mut().filter(|st| !(mine && st.get("Name").and_then(Node::as_str) == Some(STEP))) {
            match st.get(QUIET) {
                Some(Node::Bool(true)) => seen += 1,
                Some(Node::Bool(false)) => {
                    st.set(QUIET, Node::Bool(true));
                    n += 1;
                }
                _ => return Err(Error::Format("key log: a quest step has no adventure log mark, the game files differ")),
            }
        }
    }
    if seen + n == 0 {
        return Err(Error::Format("key log: the quest table has no steps"));
    }
    Ok(n)
}

fn formula_names(souls: Mode) -> Vec<String> {
    std::iter::once(ALWAYS.to_string()).chain(DUNGEONS.iter().filter(|d| d.boss).map(no_boss)).chain(souls.bosses().iter().map(no_soul)).collect()
}

pub fn added_hashes(souls: Mode) -> Vec<u32> {
    ids(souls, false, false).iter().map(|q| hash_name(&flag(q))).chain(formula_names(souls).iter().map(|n| hash_name(n))).collect()
}

pub fn add_flags(y: &mut Byml, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<usize> {
    let list: &mut Vec<Node> = y.root.get_mut("Data").and_then(|d| d.get_mut("Enum")).and_then(Node::as_arr_mut).ok_or(Error::Format("key log: the game data list has no Enum table"))?;
    let k: u32 = hash_name(TEMPLATE_FLAG);
    let base: Node = list.iter().find(|r| hash_of(r) == Some(k)).cloned().ok_or(Error::Format("key log: no template step flag"))?;
    let qs: Vec<String> = tri_ids(tri).into_iter().chain(all_ids(evs, souls, silver, tcg)).collect();
    let values: [&str; 4] = ["NotReady", "Ready", STEP, "Complete"];
    for q in &qs {
        let h: u32 = hash_name(&flag(q));
        if list.iter().any(|r| hash_of(r) == Some(h)) {
            return Err(Error::Msg(format!("key log: {} clashes with a game flag", flag(q))));
        }
        let mut r: Node = base.clone();
        r.set("Hash", Node::U32(h));
        r.set("DefaultValue", Node::U32(hash_name(values[0])));
        r.set("RawValues", Node::Arr(values.iter().map(|v| Node::Str((*v).to_string())).collect()));
        r.set("Values", Node::Arr(values.iter().map(|v| Node::U64(hash_name(v) as u64)).collect()));
        r.set("SaveFileIndex", Node::I32(-1));
        list.push(r);
    }
    let mut formulas: Vec<(String, Vec<Node>)> = vec![(ALWAYS.to_string(), always())];
    for dn in DUNGEONS.iter().filter(|d| d.boss) {
        formulas.push((no_boss(dn), vec![tok(OP_BOOL, Some(hash_name(&key_flag(dn, "IsGetBossKey")) as u64)), tok(OP_NOT, None)]));
    }
    if silver {
        formulas.extend(SILVER_LINES.iter().map(|l| (silver_flag(l.0), always())));
    }
    for b in souls.bosses() {
        formulas.push((no_soul(b), vec![tok(OP_BOOL, Some(hash_name(b.flag) as u64)), tok(OP_NOT, None)]));
    }
    crate::bool_exp::add(y, &formulas, "key log")?;
    Ok(qs.len() + formulas.len())
}

pub fn add_text(raw: &[u8], p: &Plan) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let base: Vec<u8> = sarc::get(&es, TEMPLATE_TEXT).map(|e| e.data.clone()).ok_or(Error::Format("key log: no template quest text"))?;
    for q in &quests(p)? {
        let mut m: Msbt = msbt::parse(&base)?;
        for (l, s) in &q.texts {
            m.put_markup(l, s)?;
        }
        sarc::set(&mut es, &text_file(&q.id), m.write()?);
    }
    sarc::write(&es)
}

fn panel_name(r: &Node) -> &str {
    r.get("ChallengeShort").and_then(Node::as_str).unwrap_or("")
}

pub fn edit_menu(y: &mut Byml, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<usize> {
    let rows: &mut Vec<Node> = y.root.get_mut("ChallengeMenuParamArray").and_then(Node::as_arr_mut).ok_or(Error::Format("key log: the menu table has no panel list"))?;
    let mut parent: Node = rows.iter().find(|r| panel_name(r) == PARENT_PANEL).cloned().ok_or(Error::Format("key log: no Door of Time panel"))?;
    let child: Node = rows.iter().find(|r| panel_name(r) == CHILD_PANEL).cloned().ok_or(Error::Format("key log: no Fire Stone panel"))?;
    let single: Node = rows.iter().find(|r| panel_name(r) == EVENT_PANEL).cloned().ok_or(Error::Format("key log: no Deku Tree panel"))?;
    parent.set("ChallengeShort", Node::Str(PARENT.to_string()));
    for k in CHECKLIST_KEYS {
        parent.remove(k);
    }
    let mut group: Vec<Node> = Vec::new();
    for id in tri_ids(tri).into_iter().chain(evs.iter().map(Ev::id)) {
        let mut x: Node = single.clone();
        x.set("ChallengeShort", Node::Str(id));
        for k in CHECKLIST_KEYS {
            x.remove(k);
        }
        group.push(x);
    }
    let mut other: Node = parent.clone();
    other.set("ChallengeShort", Node::Str(OTHER.to_string()));
    group.push(parent);
    let panel = |id: String, list: Vec<String>| -> Node {
        let mut x: Node = child.clone();
        x.set("ChallengeShort", Node::Str(id));
        for k in CHECKLIST_KEYS {
            x.remove(k);
        }
        x.set("NextActionContent", Node::Arr(list.into_iter().map(Node::Str).collect()));
        x.set("UseNextActionContentStep", Node::Arr(vec![Node::Str(STEP.to_string())]));
        x
    };
    for (r, b) in soul_rows(souls) {
        group.push(panel(soul_row_id(r), soul_checklist(b)));
    }
    for dn in &DUNGEONS {
        let mut list: Vec<String> = checklist(dn, souls);
        list.extend(silver_checklist(dn, silver_here(dn, souls, silver)));
        group.push(panel(child_id(dn), list));
    }
    if silver {
        group.push(panel(child_id(&SILVER_ONLY), silver_checklist(&SILVER_ONLY, true)));
    }
    if tcg {
        group.push(other);
        group.push(panel(child_id(&TCG_ONLY), vec![ALWAYS.to_string()]));
    }
    rows.retain(|r| panel_name(r).starts_with(OURS));
    let n: usize = group.len();
    rows.splice(0..0, group);
    Ok(n)
}

pub fn stage_menu(rf: &mut Romfs, more: &mut Vec<Out>, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<()> {
    let zc: Vec<u8> = rf.read(MENU_PACK)?;
    let dict: Option<u32> = crate::zs::dict_of(&zc);
    let raw: Vec<u8> = rf.zs.decompress(&zc)?;
    let mut es: Vec<sarc::Entry> = sarc::parse(&raw)?;
    let e: &sarc::Entry = sarc::get(&es, MENU_FILE).ok_or(Error::Format("key log: the boot pack has no menu table"))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    edit_menu(&mut y, evs, souls, silver, tri, tcg)?;
    sarc::set(&mut es, MENU_FILE, y.write()?);
    let out: Vec<u8> = sarc::write(&es)?;
    more.push(Out { path: MENU_PACK.to_string(), z: crate::zs::compress_raw(&out, dict)?, old: raw.len(), new: out.len() });
    Ok(())
}

pub fn menu_entry(cur: u32, was: usize, now: usize, more: bool) -> Option<u32> {
    if now <= was && !more {
        return None;
    }
    let grown: u64 = rsizetable::align(u64::from(cur) + now.saturating_sub(was) as u64 + PARSE_ROOM);
    Some(u32::try_from(grown.max(2 * u64::from(cur))).unwrap_or(u32::MAX))
}

pub fn grow_menu(rf: &mut Romfs, t: &mut Rst, o: &Out, more: bool) -> Res<bool> {
    if o.path != MENU_PACK {
        return Ok(false);
    }
    let old: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(MENU_PACK)?)?;
    let new: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&o.z)?)?;
    let was: usize = sarc::get(&old, MENU_FILE).map(|e| e.data.len()).ok_or(Error::Format("key log: the boot pack has no menu table"))?;
    let now: usize = sarc::get(&new, MENU_FILE).map(|e| e.data.len()).ok_or(Error::Format("key log: the staged boot pack has no menu table"))?;
    let cur: u32 = t.get(MENU_FILE).ok_or(Error::Format("key log: the size table has no entry for the menu table"))?;
    match menu_entry(cur, was, now, more) {
        Some(n) => {
            t.set_size(MENU_FILE, n)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, p: &Plan) -> Res<()> {
    stage_menu(rf, more, &p.events, p.souls, p.silver, p.triforce.is_some(), p.tcg)?;
    let l: crate::flags::FlagList = crate::flags_build::load(rf)?;
    let mut read: Vec<String> = read_flags();
    if p.silver {
        for (tag, _, _) in SILVER_LINES {
            read.push(silver::count_flag(tag)?);
        }
    }
    if p.tcg {
        read.push(crate::slice::tcg_keys::COUNT.to_string());
    }
    let missing: Vec<String> = read.into_iter().filter(|f| l.by_hash(hash_name(f) as u64).is_none()).collect();
    if !missing.is_empty() {
        return Err(Error::Msg(format!("key log: the game has no flag {}", missing.join(", "))));
    }
    crate::dungeon_grant::merge(rf, more, LIST, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        add_flags(&mut y, &p.events, p.souls, p.silver, p.triforce.is_some(), p.tcg)?;
        crate::ap::saved::add_bools(&mut y, &p.events.iter().map(Ev::seen).collect::<Vec<String>>())?;
        y.write()
    })?;
    for lang in crate::hints::languages(rf)? {
        crate::dungeon_grant::merge(rf, more, &lang, |raw| add_text(raw, p))?;
    }
    Ok(())
}

pub fn stage_table(rf: &mut Romfs, outs: &mut Vec<Out>, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<()> {
    crate::dungeon_grant::merge(rf, outs, TABLE, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        edit_table(&mut y, evs, souls, silver, tri, tcg)?;
        quiet_steps(&mut y)?;
        y.write()
    })
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|v| *v != NONE).ok_or(Error::Format("key log: the flow has too many events"))
}

fn push(f: &mut Flow, k: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind: k });
    Ok(i)
}

fn ask_step(q: &str, s: &str) -> Cont {
    ask_step_ui(q, s, false)
}

fn ask_step_ui(q: &str, s: &str, card: bool) -> Cont {
    Cont {
        items: vec![
            ("ChallengeName".to_string(), Val::Str(q.to_string())),
            ("StepName".to_string(), Val::Str(s.to_string())),
            ("IsIgnoreCompletedChallenge".to_string(), Val::Bool(1)),
            ("IsIgnoreChallengeProgressUI".to_string(), Val::Bool(if card { 0 } else { 1 })),
            ("IsWaitEnd".to_string(), Val::Bool(1)),
        ],
    }
}

fn game_data(name: String) -> Cont {
    Cont { items: vec![("GameDataName".to_string(), Val::Str(name)), ("Index".to_string(), Val::Int(-1))] }
}

fn add_event(f: &mut Flow, e: &Ev, a: u16, x: u16, next: u16) -> Res<u16> {
    let (qa, qb): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let new: u16 = add_count(f, e, a, x, next)?;
    let quiet: u16 = push(f, Kind::Action { next, actor: a, act: x, params: Some(ask_step(&e.id(), DONE)) })?;
    push(f, Kind::Switch { actor: qa, query: qb, cases: vec![Case { val: TRUE, ev: quiet }, Case { val: FALSE, ev: new }], params: Some(game_data(e.seen())) })
}

fn add_new(f: &mut Flow, e: &Ev, a: u16, x: u16, next: u16) -> Res<u16> {
    let (qa, qb): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let start: u16 = add_count(f, e, a, x, next)?;
    push(f, Kind::Switch { actor: qa, query: qb, cases: vec![Case { val: TRUE, ev: next }, Case { val: FALSE, ev: start }], params: Some(game_data(e.seen())) })
}

fn add_count(f: &mut Flow, e: &Ev, a: u16, x: u16, next: u16) -> Res<u16> {
    let (qa, qb): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let (sa, sb): (u16, u16) = crate::start_state::slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    let mark: u16 = push(f, Kind::Action { next, actor: sa, act: sb, params: Some(crate::dungeon_credit::set_bool(e.seen())) })?;
    let loud: u16 = push(f, Kind::Action { next: mark, actor: a, act: x, params: Some(ask_step_ui(&e.id(), DONE, true)) })?;
    let flags: &[&str] = e.goal.flags();
    let n: usize = usize::from(e.goal.n());
    let mut memo: std::collections::HashMap<(usize, usize), u16> = std::collections::HashMap::new();
    count_node(f, (qa, qb), flags, n, 0, 0, loud, next, &mut memo)
}

#[allow(clippy::too_many_arguments)]
fn count_node(f: &mut Flow, q: (u16, u16), flags: &[&str], n: usize, i: usize, c: usize, yes: u16, no: u16, memo: &mut std::collections::HashMap<(usize, usize), u16>) -> Res<u16> {
    if c >= n {
        return Ok(yes);
    }
    if c + (flags.len() - i) < n {
        return Ok(no);
    }
    if let Some(e) = memo.get(&(i, c)) {
        return Ok(*e);
    }
    let held: u16 = count_node(f, q, flags, n, i + 1, c + 1, yes, no, memo)?;
    let not: u16 = count_node(f, q, flags, n, i + 1, c, yes, no, memo)?;
    let at: u16 = push(f, Kind::Switch { actor: q.0, query: q.1, cases: vec![Case { val: TRUE, ev: held }, Case { val: FALSE, ev: not }], params: Some(game_data(flags[i].to_string())) })?;
    memo.insert((i, c), at);
    Ok(at)
}


fn next_of(k: &Kind) -> Vec<u16> {
    match k {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
        Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
        Kind::Label { .. } => Vec::new(),
    }
}

pub fn add_get_check(b: &mut Bf, evs: &[Ev]) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GET_FLOW).ok_or(Error::Format("key log: GetPouchContent has no flow"))?;
    if evs.is_empty() || f.entries.iter().any(|e| e.name == GET_CHECK) {
        return Ok(0);
    }
    let base: usize = f.events.len();
    let pad: u16 = f.entries.first().map(|e| e.pad).unwrap_or(0);
    let starts: Vec<u16> = f.entries.iter().filter(|e| e.name.starts_with(WINDOW_PREFIX)).map(|e| e.main).collect();
    if starts.is_empty() {
        return Err(Error::Format("key log: GetPouchContent has no OpenGetWindow entry"));
    }
    let mut seen: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
    let mut todo: Vec<u16> = starts;
    let mut ends: Vec<u16> = Vec::new();
    while let Some(i) = todo.pop() {
        if i == NONE || usize::from(i) >= base || !seen.insert(i) {
            continue;
        }
        let k: &Kind = &f.events[usize::from(i)].kind;
        let nx: Vec<u16> = next_of(k);
        if !matches!(k, Kind::Fork { .. } | Kind::Label { .. }) && nx.contains(&NONE) {
            ends.push(i);
        }
        todo.extend(nx);
    }
    let (a, x): (u16, u16) = crate::start_state::slot(f, "ChallengeSystemActor", "EventExecuteProgressChallengeStep")?;
    let mut next: u16 = NONE;
    for e in evs.iter().rev() {
        next = add_new(f, e, a, x, next)?;
    }
    f.entries.push(Entry { name: GET_CHECK.to_string(), subs: Vec::new(), vars: Vec::new(), main: next, pad });
    let mut n: usize = 0;
    for i in ends {
        let call: u16 = push(f, Kind::Sub { next: NONE, params: None, flow: String::new(), entry: GET_CHECK.to_string() })?;
        for e in f.entries.iter_mut().filter(|e| e.name.starts_with(WINDOW_PREFIX)) {
            if !e.subs.contains(&call) {
                e.subs.push(call);
            }
        }
        match &mut f.events[usize::from(i)].kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => *next = call,
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
                for c in cases.iter_mut().filter(|c| c.ev == NONE) {
                    c.ev = call;
                }
            }
            _ => {}
        }
        n += 1;
    }
    Ok(n)
}

pub fn add_update(b: &mut Bf, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<u16> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == BOOT_FLOW).ok_or(Error::Format("key log: DefaultBootEvent has no flow"))?;
    if f.entries.iter().any(|e| e.name == UPDATE) {
        return Err(Error::Format("key log: DefaultBootEvent already has the update"));
    }
    let pad: u16 = f.entries.first().map(|e| e.pad).unwrap_or(0);
    let (a, x): (u16, u16) = crate::start_state::slot(f, "ChallengeSystemActor", "EventExecuteProgressChallengeStep")?;
    let mut main: u16 = NONE;
    for (name, card) in [(INTRO, true), (UPDATE, false)] {
        let mut next: u16 = NONE;
        for e in evs.iter().rev() {
            next = add_event(f, e, a, x, next)?;
        }
        next = push(f, Kind::Action { next, actor: a, act: x, params: Some(ask_step_ui(PARENT, STEP, card)) })?;
        if tcg {
            next = push(f, Kind::Action { next, actor: a, act: x, params: Some(ask_step(OTHER, STEP)) })?;
        }
        for q in child_ids(souls, silver, tcg).iter().rev() {
            next = push(f, Kind::Action { next, actor: a, act: x, params: Some(ask_step(q, STEP)) })?;
        }
        if tri {
            next = push(f, Kind::Action { next, actor: a, act: x, params: Some(ask_step(TRI, STEP)) })?;
        }
        f.entries.push(Entry { name: name.to_string(), subs: Vec::new(), vars: Vec::new(), main: next, pad });
        main = next;
    }
    let boot: usize = f.entries.iter().position(|e| e.name == BOOT_FLOW).ok_or(Error::Format("key log: DefaultBootEvent has no boot entry"))?;
    let old: u16 = f.entries[boot].main;
    let call: u16 = push(f, Kind::Sub { next: old, params: None, flow: String::new(), entry: UPDATE.to_string() })?;
    f.entries[boot].main = call;
    f.entries[boot].subs.push(call);
    Ok(main)
}

pub fn hook_opening(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == crate::start_state::FLOW).ok_or(Error::Format("key log: no OpeningEvent flow"))?;
    let asks = |e: &Event| -> bool { matches!(&e.kind, Kind::Action { params: Some(p), .. } if p.items.iter().any(|(k, v)| k == "ChallengeName" && *v == Val::Str(crate::start_state::ANCHOR_CHALLENGE.to_string()))) };
    let mine: Vec<usize> = (0..f.events.len()).filter(|&i| !f.events[i].name.starts_with(crate::start_state::PREFIX) && asks(&f.events[i])).collect();
    let [anchor] = mine.as_slice() else {
        return Err(Error::Msg(format!("key log: expected one Deku Tree quest request in the opening, found {}", mine.len())));
    };
    let mut at: usize = *anchor;
    let mut seen: usize = 0;
    while let Kind::Action { next, .. } = &f.events[at].kind {
        let n: usize = usize::from(*next);
        if *next == NONE || n >= f.events.len() || !f.events[n].name.starts_with(crate::start_state::PREFIX) || seen > f.events.len() {
            break;
        }
        at = n;
        seen += 1;
    }
    let Kind::Action { next: old, .. } = f.events[at].kind else {
        return Err(Error::Format("key log: the opening hook point is not an action"));
    };
    let call: u16 = push(f, Kind::Sub { next: old, params: None, flow: BOOT_FLOW.to_string(), entry: INTRO.to_string() })?;
    if let Kind::Action { next, .. } = &mut f.events[at].kind {
        *next = call;
    }
    for e in f.entries.iter_mut() {
        if !e.subs.contains(&call) {
            e.subs.push(call);
        }
    }
    Ok(())
}

pub fn stage_flows(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, evs: &[Ev], souls: Mode, silver: bool, tri: bool, tcg: bool) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, BOOT_FLOW, |b| add_update(b, evs, souls, silver, tri, tcg).map(|_| ()))?;
    if !evs.is_empty() {
        crate::story_skip::stage_late(rf, late, work, GET_FLOW, |b| add_get_check(b, evs).map(|_| ()))?;
    }
    crate::story_skip::stage_late(rf, late, work, crate::start_state::FLOW, hook_opening)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn quiet(r: &Node) -> Vec<bool> {
        r.get("Steps").and_then(Node::as_arr).unwrap_or(&[]).iter().map(|s| s.get(QUIET) == Some(&Node::Bool(true))).collect()
    }

    #[test]
    fn every_quest_step_stops_the_next_objective_card() {
        let Some(mut rf) = real() else { return };
        let mut y: Byml = rf.read_byml(TABLE).unwrap();
        let before: usize = y.root.as_arr().unwrap().len();
        edit_table(&mut y, &[], Mode::Off, false, false, false).unwrap();
        assert!(quiet_steps(&mut y).unwrap() > 100);
        let rows: &[Node] = y.root.as_arr().unwrap();
        assert_eq!(rows.len(), before + ids(Mode::Off, false, false).len());
        for r in rows {
            let q: Vec<bool> = quiet(r);
            assert!(!q.is_empty(), "{} has no steps", id_of(r));
            if id_of(r).starts_with(&format!("Work/Challenge/{OURS}")) {
                assert_eq!(q, vec![true, false], "{}", id_of(r));
            } else {
                assert!(q.iter().all(|b| *b), "{} still shows the card", id_of(r));
            }
        }
        assert_eq!(quiet_steps(&mut y).unwrap(), 0);
    }

    #[test]
    fn every_key_quest_with_silver_rupees_on_stays_out_of_the_adventure_log() {
        let Some(mut rf) = real() else { return };
        let mut y: Byml = rf.read_byml(TABLE).unwrap();
        edit_table(&mut y, &[], Mode::Off, true, false, false).unwrap();
        let rows: &[Node] = y.root.as_arr().unwrap();
        for q in ids(Mode::Off, true, false) {
            let r: &Node = rows.iter().find(|r| id_of(r) == row_id(&q)).unwrap();
            let listed: Option<bool> = match r.get("IsListAdventureLog") {
                Some(Node::Bool(b)) => Some(*b),
                _ => None,
            };
            assert_eq!(listed, (q != PARENT).then_some(false), "{q}");
        }
    }

    #[test]
    fn no_panel_has_more_than_five_lines_and_each_room_has_one_count() {
        let caps: Vec<u32> = vec![1; DUNGEONS.len()];
        let off: Vec<Quest> = quests(&Plan { caps: caps.clone(), souls: Mode::Off, events: Vec::new(), silver: false, tcg: false, triforce: None }).unwrap();
        assert!(!off.iter().any(|q| q.texts.iter().any(|(_, t)| t.contains("Silver"))));
        let on: Vec<Quest> = quests(&Plan { caps, souls: Mode::Off, events: Vec::new(), silver: true, tcg: false, triforce: None }).unwrap();
        assert_eq!(on.iter().map(|q| q.id.clone()).collect::<Vec<String>>(), ids(Mode::Off, true, false));
        assert_eq!(ids(Mode::Off, true, false)[..ids(Mode::Off, false, false).len()], ids(Mode::Off, false, false)[..]);
        let mut seen: usize = 0;
        for dn in DUNGEONS.iter().chain(std::iter::once(&SILVER_ONLY)) {
            let q: &Quest = on.iter().find(|q| q.id == child_id(dn)).unwrap();
            let mut list: Vec<String> = if dn.data == SILVER_ONLY.data { Vec::new() } else { checklist(dn, Mode::Off) };
            list.extend(silver_checklist(dn, true));
            let lines: usize = q.texts.iter().filter(|(l, _)| l.contains("_NextActionContent_")).count();
            println!("{}: {} flags, {lines} lines", dn.title, list.len());
            assert!(list.len() <= 5 && lines <= 5, "{}: the menu shows five lines only", dn.title);
            assert_eq!(list.len(), lines, "{}", dn.title);
            for (tag, label) in silver_rooms_of(dn, true) {
                let i: usize = list.iter().position(|f| *f == silver_flag(tag)).unwrap();
                let text: &str = &q.texts.iter().find(|(l, _)| *l == format!("{STEP}_NextActionContent_{i:02}")).unwrap().1;
                assert_eq!(*text, format!("{label}: {}/5", number_tag(&silver::count_flag(tag).unwrap()).unwrap()));
                seen += 1;
            }
        }
        assert_eq!(seen, silver::ROOMS.len());
        let counts: std::collections::BTreeSet<String> = silver::ROOMS.iter().map(|r| silver::count_flag(r.tag).unwrap()).collect();
        assert_eq!(counts.len(), silver::ROOMS.len());
        assert!(read_flags().iter().all(|f| !counts.contains(f)), "a key line reads a silver count");
    }

    #[test]
    fn the_game_menu_never_has_more_than_five_lines_and_has_the_count_flags() {
        let Some(mut rf) = real() else { return };
        let es: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(MENU_PACK).unwrap()).unwrap();
        let y: Byml = Byml::parse(&sarc::get(&es, MENU_FILE).unwrap().data).unwrap();
        let rows: &[Node] = y.root.get("ChallengeMenuParamArray").and_then(Node::as_arr).unwrap();
        let most: usize = rows.iter().filter_map(|r| r.get("NextActionContent").and_then(Node::as_arr)).map(|a| a.len()).max().unwrap();
        assert_eq!(most, 5);
        let l: crate::flags::FlagList = crate::flags_build::load(&mut rf).unwrap();
        for r in &silver::ROOMS {
            let f: String = silver::count_flag(r.tag).unwrap();
            assert!(l.by_hash(u64::from(hash_name(&f))).is_some(), "the game has no flag {f}");
        }
    }

    #[test]
    fn the_silver_menu_adds_its_panel_flags_and_table_room_and_off_changes_nothing() {
        let Some(mut rf) = real() else { return };
        let list: Byml = {
            let l: Vec<u8> = rf.read_zs(LIST).unwrap();
            Byml::parse(&l).unwrap()
        };
        let (mut a, mut b): (Byml, Byml) = (list.clone(), list);
        assert_eq!(add_flags(&mut b, &[], Mode::Off, true, false, false).unwrap(), add_flags(&mut a, &[], Mode::Off, false, false, false).unwrap() + 1 + 5);
        for (silver, raised) in [(false, false), (true, true)] {
            let mut more: Vec<Out> = Vec::new();
            stage_menu(&mut rf, &mut more, &[], Mode::Off, silver, false, false).unwrap();
            let mut t: Rst = rsizetable::load(&mut rf).unwrap();
            let was: u32 = t.get(MENU_FILE).unwrap();
            assert_eq!(grow_menu(&mut rf, &mut t, &more[0], silver).unwrap(), raised);
            let now: u32 = t.get(MENU_FILE).unwrap();
            assert!(if raised { now >= 2 * was } else { now == was }, "{was} {now}");
        }
    }

    fn opening() -> Bf {
        let actor = |n: &str, acts: &[&str]| crate::bfevfl::Actor {
            name: n.to_string(),
            sub: String::new(),
            arg: String::new(),
            actions: acts.iter().map(|s| s.to_string()).collect(),
            queries: Vec::new(),
            params: Some(Cont { items: vec![("EventMemberCreateMethod".to_string(), Val::Int(0))] }),
            ep: 0xFFFF,
            cut: 1,
        };
        let plain = |n: &str, next: u16| Event { name: n.to_string(), kind: Kind::Action { next, actor: 0, act: 0, params: None } };
        let anchor: Event = Event {
            name: "E1".to_string(),
            kind: Kind::Action {
                next: 2,
                actor: 1,
                act: 0,
                params: Some(Cont {
                    items: vec![
                        ("ChallengeName".to_string(), Val::Str(crate::start_state::ANCHOR_CHALLENGE.to_string())),
                        ("StepName".to_string(), Val::Str(crate::start_state::ANCHOR_STEP.to_string())),
                    ],
                }),
            },
        };
        let f: Flow = Flow {
            name: crate::start_state::FLOW.to_string(),
            actors: vec![actor("EventSystemActor", &["EventWait"]), actor("ChallengeSystemActor", &["EventExecuteProgressChallengeStep"])],
            events: vec![plain("E0", 1), anchor, plain("E2", NONE), plain(crate::start_state::TAIL, NONE)],
            entries: vec![Entry { name: "Opening_Introduction".to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 0 }],
        };
        Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: crate::start_state::FLOW.to_string(), flows: vec![f], tls: Vec::new() }
    }

    #[test]
    fn the_opening_hook_goes_after_the_state_writes_and_before_the_map_change() {
        let mut b: Bf = opening();
        let ops: crate::start_state::Ops = crate::start_state::Ops {
            flags: vec![("HavePlayedEvent.Dm_Kokiri_0045".to_string(), true)],
            strs: vec![("PlayerStatus.EquipWeapon".to_string(), "Weapon_Sword_Master".to_string())],
            warp: Some(("Market_Adult".to_string(), "LightPrelude".to_string())),
            ..crate::start_state::Ops::default()
        };
        crate::start_state::patch(&mut b.flows[0], &ops).unwrap();
        hook_opening(&mut b).unwrap();
        let f: &Flow = &b.flows[0];
        let only = |v: Vec<usize>, what: &str| -> usize {
            assert_eq!(v.len(), 1, "{what}: {v:?}");
            v[0]
        };
        let sub: usize = only((0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, Kind::Sub { entry, .. } if entry == INTRO)).collect(), "sub");
        let change: usize = only((0..f.events.len()).filter(|&i| f.events[i].name.starts_with(crate::start_state::WARP_PREFIX)).collect(), "change");
        let before: usize = only((0..f.events.len()).filter(|&i| next_of(&f.events[i].kind) == vec![sub as u16]).collect(), "before");
        assert!(f.events[before].name.starts_with(crate::start_state::PREFIX), "{}", f.events[before].name);
        assert_eq!(next_of(&f.events[sub].kind), vec![change as u16]);
        assert_eq!(next_of(&f.events[change].kind), vec![3]);
        assert_eq!(f.events[3].name, crate::start_state::TAIL);
        let into: Vec<usize> = (0..f.events.len()).filter(|&i| next_of(&f.events[i].kind) == vec![change as u16]).collect();
        assert_eq!(into, vec![sub]);
    }

    fn panels(y: &Byml) -> Vec<String> {
        y.root.get("ChallengeMenuParamArray").and_then(Node::as_arr).unwrap().iter().map(|r| panel_name(r).to_string()).collect()
    }

    fn hashes(y: &Byml, table: &str) -> Vec<u32> {
        y.root.get("Data").and_then(|d| d.get(table)).and_then(Node::as_arr).unwrap().iter().filter_map(hash_of).collect()
    }

    #[test]
    fn each_boss_soul_is_a_line_in_its_dungeon_panel_and_the_child_dungeons_join_only_with_souls() {
        let Some(mut rf) = real() else { return };
        let zc: Vec<u8> = rf.read(MENU_PACK).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&zc).unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        let base: Byml = Byml::parse(&sarc::get(&es, MENU_FILE).unwrap().data).unwrap();
        let mut off: Byml = base.clone();
        assert_eq!(edit_menu(&mut off, &[], Mode::Off, false, false, false).unwrap(), 1 + DUNGEONS.len());
        assert_eq!(panels(&off), ids(Mode::Off, false, false));
        let list_of = |y: &Byml, id: &str| -> Vec<String> {
            let r: &Node = y.root.get("ChallengeMenuParamArray").and_then(Node::as_arr).unwrap().iter().find(|r| panel_name(r) == id).unwrap();
            r.get("NextActionContent").and_then(Node::as_arr).unwrap().iter().filter_map(Node::as_str).map(str::to_string).collect()
        };
        for dn in &DUNGEONS {
            assert!(!list_of(&off, &child_id(dn)).iter().any(|x| x.starts_with("Ootrr_BossSoul_")), "{}", dn.data);
        }
        for m in [Mode::Dungeons, Mode::All] {
            let mut on: Byml = base.clone();
            assert_eq!(edit_menu(&mut on, &[], m, false, false, false).unwrap(), 1 + SOUL_ONLY.len() + DUNGEONS.len());
            let names: Vec<String> = panels(&on);
            assert_eq!(names, ids(m, false, false));
            assert_eq!(names[1..1 + SOUL_ONLY.len()], SOUL_ONLY.iter().map(soul_row_id).collect::<Vec<String>>()[..]);
            let mut seen: Vec<&str> = Vec::new();
            for r in &SOUL_ONLY {
                let b: &Boss = soul_of(r.data, m).unwrap();
                assert_eq!(list_of(&on, &soul_row_id(r)), vec![b.flag.to_string(), no_soul(b)]);
                seen.push(b.tag);
            }
            for dn in &DUNGEONS {
                let keys: Vec<String> = list_of(&off, &child_id(dn));
                let now: Vec<String> = list_of(&on, &child_id(dn));
                assert_eq!(now[..keys.len()], keys[..], "{}", dn.data);
                match soul_of(dn.data, m) {
                    Some(b) => {
                        assert_eq!(now[keys.len()..], [b.flag.to_string(), no_soul(b)], "{}", dn.data);
                        seen.push(b.tag);
                    }
                    None => assert_eq!(now.len(), keys.len(), "{}", dn.data),
                }
            }
            seen.sort();
            let mut want: Vec<&str> = m.bosses().iter().map(|b| b.tag).collect();
            want.sort();
            assert_eq!(seen, want, "{m:?}: every boss in play has exactly one soul line");
        }
        assert!(soul_of("InsideGanonCastle", Mode::Dungeons).is_none());
        assert!(soul_of("InsideGanonCastle", Mode::All).is_some());
        assert!(soul_of("BottomOfTheWell", Mode::All).is_none());
    }

    #[test]
    fn every_soul_row_reads_a_bool_the_soul_rooms_add_and_each_formula_is_its_negation() {
        let Some(mut rf) = real() else { return };
        let y: Byml = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let raw: Vec<u8> = y.write().unwrap();
        let m: Mode = Mode::All;
        let with: Vec<u8> = crate::boss_souls::room::add_flags(&raw, m).unwrap();
        let mut y: Byml = Byml::parse(&with).unwrap();
        let mut off: Byml = Byml::parse(&raw).unwrap();
        let a: usize = add_flags(&mut off, &[], Mode::Off, false, false, false).unwrap();
        let b: usize = add_flags(&mut y, &[], m, false, false, false).unwrap();
        assert_eq!(b, a + SOUL_ONLY.len() + m.bosses().len());
        let bools: Vec<u32> = hashes(&y, "Bool");
        let exps: &[Node] = y.root.get("Data").and_then(|d| d.get("BoolExp")).and_then(Node::as_arr).unwrap();
        for boss in m.bosses() {
            let h: u32 = hash_name(boss.flag);
            assert_eq!(h, crate::ap::saved::hash(boss.flag));
            assert!(bools.contains(&h), "{} is not a Bool row", boss.flag);
            let e: &Node = exps.iter().find(|r| hash_of(r) == Some(hash_name(&no_soul(boss)))).unwrap();
            assert_eq!(e.get("Values"), Some(&Node::Arr(vec![tok(OP_BOOL, Some(h as u64)), tok(OP_NOT, None)])), "{}", boss.name);
        }
        let added: Vec<u32> = added_hashes(m);
        let all: Vec<u32> = hashes(&y, "Enum").into_iter().chain(hashes(&y, "BoolExp")).collect();
        for h in &added {
            assert_eq!(all.iter().filter(|x| *x == h).count(), 1, "{h:08x}");
        }
        let mut seen: Vec<u32> = added.clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), added.len());
        assert!(add_flags(&mut y, &[], m, false, false, false).is_err(), "a second patch is refused");
    }

    #[test]
    fn a_grown_or_soul_menu_table_gets_at_least_twice_its_load_room_and_keys_alone_keep_it() {
        assert_eq!(menu_entry(14992, 4564, 3036, false), None);
        assert_eq!(menu_entry(14992, 4564, 4564, false), None);
        assert_eq!(menu_entry(14992, 4564, 4784, false), Some(29984));
        assert_eq!(menu_entry(14992, 4564, 3900, true), Some(29984));
        let big: u32 = menu_entry(14992, 4564, 4564 + 40000, false).unwrap();
        assert!(u64::from(big) >= 14992 + 40000 + PARSE_ROOM && big % 32 == 0, "{big}");
    }

    #[test]
    fn the_staged_menu_with_souls_raises_its_size_entry_and_keys_alone_leave_it() {
        let Some(mut rf) = real() else { return };
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        let vanilla: u32 = t.get(MENU_FILE).unwrap();
        for (m, raised) in [(Mode::Off, false), (Mode::Dungeons, true), (Mode::All, true)] {
            let mut more: Vec<Out> = Vec::new();
            stage_menu(&mut rf, &mut more, &[], m, false, false, false).unwrap();
            let mut tt: Rst = rsizetable::load(&mut rf).unwrap();
            assert_eq!(grow_menu(&mut rf, &mut tt, &more[0], m.on()).unwrap(), raised, "{m:?}");
            let n: u32 = tt.get(MENU_FILE).unwrap();
            if raised {
                assert!(n >= 2 * vanilla, "{m:?} {n}");
            } else {
                assert_eq!(n, vanilla);
            }
        }
        let other: Out = Out { path: "Pack/Other.pack.zs".to_string(), z: Vec::new(), old: 0, new: 0 };
        assert!(!grow_menu(&mut rf, &mut t, &other, true).unwrap());
    }

    #[test]
    fn the_soul_lines_follow_the_key_lines_and_stay_out_when_off() {
        let caps: Vec<u32> = vec![1; DUNGEONS.len()];
        let off: Vec<Quest> = quests(&Plan { caps: caps.clone(), souls: Mode::Off, events: Vec::new(), silver: false, tcg: false, triforce: None }).unwrap();
        assert_eq!(off.len(), 1 + DUNGEONS.len());
        assert!(!off.iter().any(|q| q.texts.iter().any(|(_, t)| t.contains("Boss Soul"))));
        let on: Vec<Quest> = quests(&Plan { caps, souls: Mode::All, events: Vec::new(), silver: false, tcg: false, triforce: None }).unwrap();
        assert_eq!(on.iter().map(|q| q.id.clone()).collect::<Vec<String>>(), ids(Mode::All, false, false));
        let get = |q: &Quest, k: &str| -> Option<String> { q.texts.iter().find(|(l, _)| l == k).map(|(_, s)| s.clone()) };
        for (r, q) in SOUL_ONLY.iter().zip(&on[1..]) {
            assert_eq!(get(q, "Name").as_deref(), Some(r.title));
            assert_eq!(get(q, &line(0)).as_deref(), Some(SOUL_FOUND));
            assert_eq!(get(q, &line(1)).as_deref(), Some(SOUL_MISSING));
            assert_eq!(get(q, &line(2)), None);
        }
        let by_id = |id: String| -> &Quest { on.iter().find(|q| q.id == id).unwrap() };
        let forest: &Quest = by_id(child_id(&DUNGEONS[0]));
        assert_eq!(get(forest, &line(2)).as_deref(), Some("Boss Key: 0/1"));
        assert_eq!(get(forest, &line(3)).as_deref(), Some(SOUL_FOUND));
        assert_eq!(get(forest, &line(4)).as_deref(), Some(SOUL_MISSING));
        let well: &Quest = by_id(child_id(DUNGEONS.iter().find(|d| d.data == "BottomOfTheWell").unwrap()));
        assert_eq!(get(well, &line(1)), None);
        assert_eq!(SOUL_DUNGEONS.len() + SOUL_ONLY.len(), crate::boss_souls::BOSSES.len());
        for (d, _) in &SOUL_DUNGEONS {
            assert!(DUNGEONS.iter().any(|x| x.data == *d && x.boss), "{d}");
        }
    }

    #[test]
    fn the_boot_update_asks_every_soul_row_only_when_souls_are_on() {
        let Some(mut rf) = real() else { return };
        let zc: Vec<u8> = rf.read(&format!("Event/EventFlow/{BOOT_FLOW}.bfevfl.zs")).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&zc).unwrap();
        let asked = |m: Mode| -> Vec<String> {
            let mut b: Bf = Bf::parse(&raw).unwrap();
            add_update(&mut b, &[], m, false, false, false).unwrap();
            let f: &Flow = b.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
            let chain = |entry: &str| -> Vec<String> {
                let mut out: Vec<String> = Vec::new();
                let mut at: u16 = f.entries.iter().find(|e| e.name == entry).unwrap().main;
                while let Some(Kind::Action { next, params: Some(p), .. }) = f.events.get(usize::from(at)).map(|e| &e.kind) {
                    if let Some(Val::Str(s)) = p.get("ChallengeName") {
                        out.push(s.clone());
                    }
                    at = *next;
                }
                out
            };
            let first: Vec<String> = chain(INTRO);
            assert_eq!(first, chain(UPDATE), "{m:?}");
            first
        };
        for m in [Mode::Off, Mode::Dungeons, Mode::All] {
            let want: Vec<String> = child_ids(m, false, false).into_iter().chain([PARENT.to_string()]).collect();
            assert_eq!(asked(m), want, "{m:?}");
        }
    }

    #[test]
    fn the_soul_rows_are_unlisted_as_the_dungeon_rows_are_and_the_event_quests_stay_first() {
        let Some(mut rf) = real() else { return };
        let evs: Vec<Ev> = vec![Ev { key: "Lacs", title: "Ganon's Key", after: "x", goal: crate::medal_gate::Goal::Medallions(6) }];
        let base: Byml = rf.read_byml(TABLE).unwrap();
        for m in [Mode::Off, Mode::Dungeons, Mode::All] {
            let mut y: Byml = base.clone();
            assert_eq!(edit_table(&mut y, &evs, m, false, false, false).unwrap(), 1 + ids(m, false, false).len());
            let ours: Vec<&Node> = y.root.as_arr().unwrap().iter().filter(|r| id_of(r).starts_with(&format!("Work/Challenge/{OURS}"))).collect();
            assert_eq!(ours.iter().map(|r| id_of(r).to_string()).collect::<Vec<String>>(), all_ids(&evs, m, false, false).iter().map(|q| row_id(q)).collect::<Vec<String>>());
            for r in ours {
                let child: bool = child_ids(m, false, false).iter().any(|q| row_id(q) == id_of(r));
                assert_eq!(r.get("IsListAdventureLog"), child.then_some(&Node::Bool(false)), "{m:?} {}", id_of(r));
            }
        }
    }

    #[test]
    fn ganons_castle_keeps_its_soul_and_leaves_the_trial_counts_out_when_both_do_not_fit() {
        let caps: Vec<u32> = vec![1; DUNGEONS.len()];
        for souls in [Mode::Off, Mode::Dungeons, Mode::All] {
            let on: Vec<Quest> = quests(&Plan { caps: caps.clone(), souls, events: Vec::new(), silver: true, tcg: false, triforce: None }).unwrap();
            for q in &on {
                let lines: usize = q.texts.iter().filter(|(l, _)| l.contains("_NextActionContent_")).count();
                assert!(lines <= PANEL_LINES, "{souls:?} {} {lines}", q.id);
            }
            let castle: &Quest = on.iter().find(|q| q.id == "OOTRR_Keys_InsideGanonCastle").unwrap();
            let trials: bool = castle.texts.iter().any(|(_, t)| t.contains("Trial Silver Rupees"));
            assert_eq!(trials, !matches!(souls, Mode::All), "{souls:?}");
        }
    }

    const TCG_ROW: &str = "OOTRR_Keys_TreasureChestGame";
    const FIELD_KEYS: &str = "DungeonInfo.FinalBattleField.SmallKeyNum";

    type Shape = Vec<(String, Vec<(String, String)>)>;

    fn tcg_plan(silver: bool, tcg: bool) -> Plan {
        Plan { caps: vec![1; DUNGEONS.len()], souls: Mode::All, events: Vec::new(), silver, tcg, triforce: None }
    }

    fn shape(p: &Plan) -> Shape {
        quests(p).unwrap().into_iter().map(|q| (q.id, q.texts)).collect()
    }

    fn menu_rows(y: &Byml) -> Vec<Node> {
        y.root.get("ChallengeMenuParamArray").and_then(Node::as_arr).unwrap().to_vec()
    }

    fn game_menu(rf: &mut Romfs) -> Byml {
        let raw: Vec<u8> = rf.read_zs(MENU_PACK).unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        Byml::parse(&sarc::get(&es, MENU_FILE).unwrap().data).unwrap()
    }

    type Ask = (String, String, u32);

    fn boot_asks(b: &Bf, entry: &str) -> Vec<Ask> {
        let f: &Flow = b.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
        let mut out: Vec<Ask> = Vec::new();
        let mut at: u16 = f.entries.iter().find(|e| e.name == entry).unwrap().main;
        while let Some(Kind::Action { next, params: Some(p), .. }) = f.events.get(usize::from(at)).map(|e| &e.kind) {
            if let Some(Val::Str(s)) = p.get("ChallengeName") {
                let step: String = match p.get("StepName") {
                    Some(Val::Str(x)) => x.clone(),
                    _ => String::new(),
                };
                let ui: u32 = match p.get("IsIgnoreChallengeProgressUI") {
                    Some(Val::Bool(x)) => *x,
                    _ => u32::MAX,
                };
                out.push((s.clone(), step, ui));
            }
            at = *next;
        }
        out
    }

    #[test]
    fn with_the_tcg_keys_on_an_other_heading_quest_reads_like_the_dungeon_keys_heading_and_sits_right_before_the_treasure_chest_game() {
        for silver in [false, true] {
            let off: Shape = shape(&tcg_plan(silver, false));
            let on: Shape = shape(&tcg_plan(silver, true));
            assert_eq!(off.iter().filter(|(id, _)| id == OTHER).count(), 0, "silver {silver}");
            assert_eq!(on.iter().filter(|(id, _)| id == OTHER).count(), 1, "silver {silver}");
            let i: usize = on.iter().position(|(id, _)| id == OTHER).unwrap();
            let j: usize = on.iter().position(|(id, _)| id == TCG_ROW).unwrap();
            assert_eq!(i + 1, j, "silver {silver}: the heading is not right before the treasure chest game");
            let parent: &Vec<(String, String)> = &on.iter().find(|(id, _)| id == PARENT).unwrap().1;
            let want: Vec<(String, String)> = parent.iter().map(|(k, v)| if k == "Name" { (k.clone(), "Other".to_string()) } else { (k.clone(), v.clone()) }).collect();
            assert_eq!(on[i].1, want, "silver {silver}");
        }
    }

    #[test]
    fn with_the_tcg_keys_on_the_key_log_has_a_treasure_chest_game_row_reading_the_field_key_count_out_of_six() {
        let want: String = format!("Small Keys: {}/6", number_tag(FIELD_KEYS).unwrap());
        for silver in [false, true] {
            let off: Shape = shape(&tcg_plan(silver, false));
            let on: Shape = shape(&tcg_plan(silver, true));
            assert_eq!(off.iter().filter(|(id, _)| id == TCG_ROW || id == OTHER).count(), 0, "silver {silver}");
            assert_eq!(on.iter().filter(|(id, _)| id == TCG_ROW).count(), 1, "silver {silver}");
            assert_eq!(on.iter().filter(|(id, _)| id == OTHER).count(), 1, "silver {silver}");
            let row: &Vec<(String, String)> = &on.iter().find(|(id, _)| id == TCG_ROW).unwrap().1;
            let get = |k: &str| -> Option<String> { row.iter().find(|(l, _)| l == k).map(|(_, t)| t.clone()) };
            assert_eq!(get("Name").as_deref(), Some("Treasure Chest Game"));
            assert_eq!(get(&line(0)), Some(want.clone()));
            assert_eq!(get("Tracking_NextActionContent_00"), Some(want.clone()));
            let rest: Shape = on.iter().filter(|(id, _)| id != TCG_ROW && id != OTHER).cloned().collect();
            assert_eq!(rest, off, "silver {silver}: the other rows change with the tcg keys on");
        }
    }

    #[test]
    fn the_game_has_the_field_key_count_flag() {
        let Some(mut rf) = real() else { return };
        let l: crate::flags::FlagList = crate::flags_build::load(&mut rf).unwrap();
        assert!(l.by_hash(u64::from(hash_name(FIELD_KEYS))).is_some(), "the game has no flag {FIELD_KEYS}");
    }

    #[test]
    fn with_the_tcg_keys_on_the_menu_has_one_treasure_chest_game_panel_with_the_always_line_and_off_changes_nothing() {
        let Some(mut rf) = real() else { return };
        let base: Byml = game_menu(&mut rf);
        for (m, silver) in [(Mode::Off, false), (Mode::All, true)] {
            let mut off: Byml = base.clone();
            let mut on: Byml = base.clone();
            let a: usize = edit_menu(&mut off, &[], m, silver, false, false).unwrap();
            let b: usize = edit_menu(&mut on, &[], m, silver, false, true).unwrap();
            assert_eq!(b, a + 2, "{m:?} {silver}");
            let offs: Vec<Node> = menu_rows(&off);
            let ons: Vec<Node> = menu_rows(&on);
            assert_eq!(offs.iter().filter(|r| panel_name(r) == TCG_ROW || panel_name(r) == OTHER).count(), 0, "{m:?} {silver}");
            let mine: Vec<&Node> = ons.iter().filter(|r| panel_name(r) == TCG_ROW).collect();
            assert_eq!(mine.len(), 1, "{m:?} {silver}");
            assert_eq!(mine[0].get("NextActionContent"), Some(&Node::Arr(vec![Node::Str(ALWAYS.to_string())])));
            assert_eq!(ons.iter().filter(|r| panel_name(r) == OTHER).count(), 1, "{m:?} {silver}");
            let ours: Vec<&str> = ons.iter().map(panel_name).filter(|n| n.starts_with(OURS)).collect();
            assert_eq!(ours[ours.len() - 2..], [OTHER, TCG_ROW], "{m:?} {silver}");
            let i: usize = ons.iter().position(|r| panel_name(r) == OTHER).unwrap();
            assert_eq!(panel_name(&ons[i + 1]), TCG_ROW, "{m:?} {silver}");
            let heading: &Node = &ons[i];
            assert_eq!(heading.get("IsChildChallenge"), None, "{m:?} {silver}");
            assert_eq!(heading.get("IsSingleChallenge"), None, "{m:?} {silver}");
            let mut same: Node = heading.clone();
            same.set("ChallengeShort", Node::Str(PARENT.to_string()));
            let parent: &Node = ons.iter().find(|r| panel_name(r) == PARENT).unwrap();
            assert_eq!(&same, parent, "{m:?} {silver}");
            let rest: Vec<Node> = ons.iter().filter(|r| panel_name(r) != TCG_ROW && panel_name(r) != OTHER).cloned().collect();
            assert_eq!(rest, offs, "{m:?} {silver}: the other panels change with the tcg keys on");
        }
    }

    #[test]
    fn with_the_tcg_keys_on_the_quest_table_has_the_row_once_out_of_the_adventure_log_and_off_changes_nothing() {
        let Some(mut rf) = real() else { return };
        let base: Byml = rf.read_byml(TABLE).unwrap();
        let mut off: Byml = base.clone();
        let mut on: Byml = base;
        let a: usize = edit_table(&mut off, &[], Mode::Off, false, false, false).unwrap();
        let b: usize = edit_table(&mut on, &[], Mode::Off, false, false, true).unwrap();
        assert_eq!(b, a + 2);
        let offs: &[Node] = off.root.as_arr().unwrap();
        let ons: &[Node] = on.root.as_arr().unwrap();
        assert_eq!(offs.iter().filter(|r| id_of(r) == row_id(TCG_ROW) || id_of(r) == row_id(OTHER)).count(), 0);
        let mine: Vec<&Node> = ons.iter().filter(|r| id_of(r) == row_id(TCG_ROW)).collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].get("IsListAdventureLog"), Some(&Node::Bool(false)));
        let heads: Vec<&Node> = ons.iter().filter(|r| id_of(r) == row_id(OTHER)).collect();
        assert_eq!(heads.len(), 1);
        assert_eq!(heads[0].get("IsListAdventureLog"), None);
        let mut same: Node = heads[0].clone();
        same.set(ROW_ID, Node::Str(row_id(PARENT)));
        let parent: &Node = ons.iter().find(|r| id_of(r) == row_id(PARENT)).unwrap();
        assert_eq!(&same, parent);
        let n: usize = ons.len();
        assert_eq!([id_of(&ons[n - 2]), id_of(&ons[n - 1])], [row_id(OTHER).as_str(), row_id(TCG_ROW).as_str()]);
        let rest: Vec<Node> = ons.iter().filter(|r| id_of(r) != row_id(TCG_ROW) && id_of(r) != row_id(OTHER)).cloned().collect();
        assert_eq!(rest, offs.to_vec(), "the other rows change with the tcg keys on");
    }

    #[test]
    fn with_the_tcg_keys_on_the_flags_add_the_row_step_once_and_off_changes_nothing() {
        let Some(mut rf) = real() else { return };
        let base: Byml = rf.read_byml(LIST).unwrap();
        let mut off: Byml = base.clone();
        let mut on: Byml = base;
        let a: usize = add_flags(&mut off, &[], Mode::Off, false, false, false).unwrap();
        let b: usize = add_flags(&mut on, &[], Mode::Off, false, false, true).unwrap();
        assert_eq!(b, a + 2);
        let h: u32 = hash_name(&flag(TCG_ROW));
        let o: u32 = hash_name(&flag(OTHER));
        assert_eq!(o, hash_name("Step_OOTRR_OtherKeys"));
        assert_eq!(hashes(&off, "Enum").iter().filter(|x| **x == h || **x == o).count(), 0);
        assert_eq!(hashes(&on, "Enum").iter().filter(|x| **x == h).count(), 1);
        assert_eq!(hashes(&on, "Enum").iter().filter(|x| **x == o).count(), 1);
        assert!(!added_hashes(Mode::Off).contains(&o));
        let rows = |y: &Byml, t: &str| -> Vec<Node> { y.root.get("Data").and_then(|d| d.get(t)).and_then(Node::as_arr).unwrap().to_vec() };
        let head: Node = rows(&on, "Enum").into_iter().find(|r| hash_of(r) == Some(o)).unwrap();
        let steps: [&str; 4] = ["NotReady", "Ready", "Tracking", "Complete"];
        assert_eq!(head.get("RawValues"), Some(&Node::Arr(steps.iter().map(|s| Node::Str(s.to_string())).collect())));
        assert_eq!(head.get("Values"), Some(&Node::Arr(steps.iter().map(|s| Node::U64(hash_name(s) as u64)).collect())));
        assert_eq!(head.get("SaveFileIndex"), Some(&Node::I32(-1)));
        let rest: Vec<Node> = rows(&on, "Enum").into_iter().filter(|r| hash_of(r) != Some(h) && hash_of(r) != Some(o)).collect();
        assert_eq!(rest, rows(&off, "Enum"));
        assert_eq!(rows(&on, "BoolExp"), rows(&off, "BoolExp"));
    }

    #[test]
    fn with_the_tcg_keys_on_the_boot_update_asks_the_row_once_and_off_changes_nothing() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{BOOT_FLOW}.bfevfl.zs")).unwrap();
        for (m, silver) in [(Mode::Off, false), (Mode::All, true)] {
            let mut off: Bf = Bf::parse(&raw).unwrap();
            let mut on: Bf = Bf::parse(&raw).unwrap();
            add_update(&mut off, &[], m, silver, false, false).unwrap();
            add_update(&mut on, &[], m, silver, false, true).unwrap();
            for (e, card) in [(INTRO, 0), (UPDATE, 1)] {
                let a: Vec<Ask> = boot_asks(&off, e);
                let b: Vec<Ask> = boot_asks(&on, e);
                assert_eq!(a.iter().filter(|q| q.0 == TCG_ROW || q.0 == OTHER).count(), 0, "{m:?} {silver} {e}");
                for q in [TCG_ROW, OTHER, PARENT] {
                    assert_eq!(b.iter().filter(|x| x.0 == q).count(), 1, "{m:?} {silver} {e} {q}");
                }
                let i: usize = b.iter().position(|x| x.0 == TCG_ROW).unwrap();
                let want: [Ask; 3] = [
                    (TCG_ROW.to_string(), STEP.to_string(), 1),
                    (OTHER.to_string(), STEP.to_string(), 1),
                    (PARENT.to_string(), STEP.to_string(), card),
                ];
                assert_eq!(b[i..i + 3], want, "{m:?} {silver} {e}");
                let rest: Vec<Ask> = b.into_iter().filter(|q| q.0 != TCG_ROW && q.0 != OTHER).collect();
                assert_eq!(rest, a, "{m:?} {silver} {e}");
            }
        }
    }
}
