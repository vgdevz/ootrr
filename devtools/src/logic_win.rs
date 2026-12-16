use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::MutexGuard as MG;

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self as js, Json};
use ootrr_core::logic_json;
use ootrr_core::rule_ast::parse_rule;
use ootrr_web::error::{Fail, Hr};

use crate::data_lock;
use crate::editor;
use crate::gs;

pub const WORLD: [&str; 2] = ["logic", "World"];
pub const POOL: &str = "gs_pool";
pub const LOCATIONS: &str = "locations";
pub const REMAKE: [&str; 2] = ["pots_remake.json", "free_remake.json"];
pub const KINDS: [&str; 3] = ["gs_pool", "location", "remake"];
const STEP: &str = "    ";
const DEPTH: usize = 64;

#[derive(Clone, Debug)]
pub enum Kind {
    Obj(Vec<Field>),
    Arr(Vec<Node>),
    Str(String),
    Atom,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub key: String,
    pub at: usize,
    pub key_end: usize,
    pub val: Node,
    pub comma: Option<usize>,
}

struct Sc<'a> {
    b: &'a [u8],
    i: usize,
}

impl Sc<'_> {
    fn fail<T>(&self, m: &str) -> Res<T> {
        Err(Error::Msg(format!("{m} at byte {}", self.i)))
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn gap(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'#' {
                while self.peek().is_some_and(|x| x != b'\n') {
                    self.i += 1;
                }
            } else if c.is_ascii_whitespace() {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn text(&mut self) -> Res<String> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return self.fail("a string is not closed");
            };
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let Some(e) = self.peek() else {
                        return self.fail("a string is not closed");
                    };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex: &[u8] = self.b.get(self.i..self.i + 4).unwrap_or(&[]);
                            let ch: Option<char> = std::str::from_utf8(hex).ok().and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
                            let Some(ch) = ch else {
                                return self.fail("a \\u escape is not valid");
                            };
                            self.i += 4;
                            let mut buf: [u8; 4] = [0; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        String::from_utf8(out).map_err(|_| Error::Format("a string is not UTF-8"))
    }

    fn node(&mut self, depth: usize) -> Res<Node> {
        if depth > DEPTH {
            return self.fail("the file nests too deep");
        }
        self.gap();
        let start: usize = self.i;
        let kind: Kind = match self.peek() {
            Some(b'{') => {
                self.i += 1;
                let mut fields: Vec<Field> = Vec::new();
                loop {
                    self.gap();
                    match self.peek() {
                        Some(b'}') => {
                            self.i += 1;
                            break;
                        }
                        Some(b'"') => {
                            let at: usize = self.i;
                            let key: String = self.text()?;
                            let key_end: usize = self.i;
                            self.gap();
                            if self.peek() != Some(b':') {
                                return self.fail("a key has no :");
                            }
                            self.i += 1;
                            let val: Node = self.node(depth + 1)?;
                            self.gap();
                            let comma: Option<usize> = (self.peek() == Some(b',')).then_some(self.i);
                            if comma.is_some() {
                                self.i += 1;
                            } else if self.peek() != Some(b'}') {
                                return self.fail("a field is not followed by , or }");
                            }
                            fields.push(Field { key, at, key_end, val, comma });
                        }
                        _ => return self.fail("an object holds something other than a key"),
                    }
                }
                Kind::Obj(fields)
            }
            Some(b'[') => {
                self.i += 1;
                let mut items: Vec<Node> = Vec::new();
                loop {
                    self.gap();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        break;
                    }
                    items.push(self.node(depth + 1)?);
                    self.gap();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {}
                        _ => return self.fail("a list item is not followed by , or ]"),
                    }
                }
                Kind::Arr(items)
            }
            Some(b'"') => Kind::Str(self.text()?),
            Some(_) => {
                while self.peek().is_some_and(|c| !matches!(c, b',' | b'}' | b']' | b'#') && !c.is_ascii_whitespace()) {
                    self.i += 1;
                }
                if self.i == start {
                    return self.fail("unexpected character");
                }
                Kind::Atom
            }
            None => return self.fail("unexpected end"),
        };
        Ok(Node { start, end: self.i, kind })
    }
}

pub fn scan(text: &str) -> Res<Node> {
    let mut s: Sc = Sc { b: text.as_bytes(), i: 0 };
    let n: Node = s.node(0)?;
    s.gap();
    if s.i != s.b.len() {
        return s.fail("trailing data");
    }
    Ok(n)
}

fn fields(n: &Node) -> &[Field] {
    match &n.kind {
        Kind::Obj(f) => f,
        _ => &[],
    }
}

fn items(n: &Node) -> &[Node] {
    match &n.kind {
        Kind::Arr(v) => v,
        _ => &[],
    }
}

fn str_of(n: &Node) -> Option<&str> {
    match &n.kind {
        Kind::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

fn field<'a>(n: &'a Node, k: &str) -> Option<&'a Field> {
    fields(n).iter().find(|f| f.key == k)
}

fn name_of(r: &Node) -> Option<&str> {
    field(r, "region_name").and_then(|f| str_of(&f.val))
}

fn region_node<'a>(root: &'a Node, region: &str) -> Option<&'a Node> {
    items(root).iter().find(|r| name_of(r) == Some(region))
}

pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn quoted(s: &str) -> String {
    Json::Str(s.to_string()).to_string()
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn indent_of(text: &str, at: usize) -> String {
    text[line_start(text, at)..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

fn rest_end(text: &str, at: usize) -> Option<usize> {
    let tail: &str = &text[at..];
    let stop: usize = tail.find('\n').unwrap_or(tail.len());
    let line: &str = tail[..stop].trim_end_matches('\r');
    let t: &str = line.trim_start();
    (t.is_empty() || t.starts_with('#')).then_some(at + line.len())
}

fn past_eol(text: &str, at: usize) -> usize {
    if text[at..].starts_with("\r\n") {
        at + 2
    } else if text[at..].starts_with('\n') {
        at + 1
    } else {
        at
    }
}

fn whole_line(text: &str, a: usize, b: usize) -> (usize, usize) {
    let s: usize = line_start(text, a);
    if !text[s..a].trim().is_empty() {
        return (a, b);
    }
    match rest_end(text, b) {
        Some(e) => (s, past_eol(text, e)),
        None => (a, b),
    }
}

fn splice(text: &str, a: usize, b: usize, with: &str) -> String {
    format!("{}{with}{}", &text[..a], &text[b..])
}

fn add_field(text: &str, obj: &Node, make: impl Fn(&str, &str) -> String) -> String {
    let nl: &str = eol(text);
    match fields(obj).last() {
        Some(last) => {
            let ind: String = indent_of(text, last.at);
            let entry: String = make(&ind, nl);
            match last.comma {
                Some(c) => {
                    let at: usize = rest_end(text, c + 1).unwrap_or(c + 1);
                    splice(text, at, at, &format!("{nl}{ind}{entry}"))
                }
                None => {
                    let e: usize = last.val.end;
                    let at: usize = rest_end(text, e).unwrap_or(e);
                    format!("{},{}{nl}{ind}{entry}{}", &text[..e], &text[e..at], &text[at..])
                }
            }
        }
        None => {
            let ind: String = indent_of(text, obj.start);
            let inner: String = format!("{ind}{STEP}");
            let entry: String = make(&inner, nl);
            splice(text, obj.start, obj.end, &format!("{{{nl}{inner}{entry}{nl}{ind}}}"))
        }
    }
}

pub fn put(text: &str, region: &str, section: &str, id: &str, rule: &str) -> Res<String> {
    let root: Node = scan(text)?;
    let r: &Node = region_node(&root, region).ok_or_else(|| Error::Msg(format!("region {region} is not in this file")))?;
    let entry: String = format!("{}: {}", quoted(id), quoted(rule));
    match field(r, section) {
        Some(sec) => {
            if !matches!(sec.val.kind, Kind::Obj(_)) {
                return Err(Error::Msg(format!("{section} of region {region} is not an object")));
            }
            match field(&sec.val, id) {
                Some(f) => Ok(splice(text, f.val.start, f.val.end, &quoted(rule))),
                None => Ok(add_field(text, &sec.val, |_, _| entry.clone())),
            }
        }
        None => Ok(add_field(text, r, |ind, nl| format!("{}: {{{nl}{ind}{STEP}{entry}{nl}{ind}}}", quoted(section)))),
    }
}

pub fn take(text: &str, region: &str, section: &str, id: &str) -> Res<Option<String>> {
    let root: Node = scan(text)?;
    let Some(sec) = region_node(&root, region).and_then(|r| field(r, section)) else {
        return Ok(None);
    };
    let list: &[Field] = fields(&sec.val);
    let Some(k) = list.iter().position(|f| f.key == id) else {
        return Ok(None);
    };
    if list.len() == 1 {
        return Ok(Some(splice(text, sec.val.start, sec.val.end, "{}")));
    }
    let f: &Field = &list[k];
    let out: String = match f.comma {
        Some(c) => {
            let (a, b): (usize, usize) = whole_line(text, f.at, c + 1);
            splice(text, a, b, "")
        }
        None => {
            let (a, b): (usize, usize) = whole_line(text, f.at, f.val.end);
            let cut: String = splice(text, a, b, "");
            match k.checked_sub(1).and_then(|j| list.get(j)).and_then(|p| p.comma) {
                Some(pc) => splice(&cut, pc, pc + 1, ""),
                None => cut,
            }
        }
    };
    Ok(Some(out))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub file: String,
    pub region: String,
    pub rule: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionMeta {
    pub name: String,
    pub file: String,
    pub scene: String,
    pub dungeon: String,
}

#[derive(Clone, Debug)]
pub enum WorldOp {
    Upsert { name: String, region: String, rule: String },
    Rename { old_name: String, new_name: String },
    Remove { name: String },
}

fn norm_key(s: &str) -> String {
    let mut out: String = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

fn file_stem(rel: &str) -> &str {
    let base: &str = rel.rsplit('/').next().unwrap_or(rel);
    base.strip_suffix(".json").unwrap_or(base)
}

fn rename_key(text: &str, region: &str, section: &str, old_id: &str, new_id: &str) -> Res<Option<String>> {
    let root: Node = scan(text)?;
    let Some(sec) = region_node(&root, region).and_then(|r| field(r, section)) else {
        return Ok(None);
    };
    let list: &[Field] = fields(&sec.val);
    let Some(f) = list.iter().find(|f| f.key == old_id) else {
        return Ok(None);
    };
    if list.iter().any(|x| x.key == new_id) {
        return Err(Error::Msg(format!("cannot rename '{old_id}' to '{new_id}' in region '{region}': '{new_id}' already exists")));
    }
    Ok(Some(splice(text, f.at, f.key_end, &quoted(new_id))))
}

pub struct Page {
    pub rel: String,
    pub path: PB,
    pub text: String,
    pub root: Node,
}

pub struct World {
    pub pages: Vec<Page>,
}

pub fn world_dir(dirs: &[PB]) -> Option<PB> {
    dirs.iter().map(|d| WORLD.iter().fold(d.clone(), |p, s| p.join(s))).find(|d| d.is_dir()).map(|d| gs::tidy(&d))
}

fn walk(dir: &P, out: &mut Vec<PB>) -> Res<()> {
    let mut list: Vec<PB> = fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    list.sort();
    for p in list {
        if p.is_dir() {
            walk(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
    Ok(())
}

fn rel_of(dir: &P, p: &P) -> String {
    p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

pub fn load(dir: &P) -> Res<World> {
    let mut paths: Vec<PB> = Vec::new();
    walk(dir, &mut paths)?;
    let mut pages: Vec<Page> = Vec::new();
    for path in paths {
        let text: String = fs::read_to_string(&path)?;
        let rel: String = rel_of(dir, &path);
        let root: Node = scan(&text).map_err(|e| Error::Msg(format!("World/{rel}: {e}")))?;
        pages.push(Page { rel, path, text, root });
    }
    Ok(World { pages })
}

impl World {
    pub fn regions(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for pg in &self.pages {
            for r in items(&pg.root) {
                if let Some(n) = name_of(r) {
                    out.push((n.to_string(), pg.rel.clone()));
                }
            }
        }
        out
    }

    pub fn page_of(&self, region: &str) -> Option<&Page> {
        self.pages.iter().find(|pg| region_node(&pg.root, region).is_some())
    }

    pub fn find(&self, section: &str, id: &str) -> Vec<Hit> {
        let mut out: Vec<Hit> = Vec::new();
        for pg in &self.pages {
            for r in items(&pg.root) {
                let Some(n) = name_of(r) else {
                    continue;
                };
                if let Some(e) = field(r, section).and_then(|s| field(&s.val, id))
                    && let Some(rule) = str_of(&e.val)
                {
                    out.push(Hit { file: pg.rel.clone(), region: n.to_string(), rule: one_line(rule) });
                }
            }
        }
        out
    }

    pub fn all(&self, section: &str) -> Vec<(String, Hit)> {
        let mut out: Vec<(String, Hit)> = Vec::new();
        for pg in &self.pages {
            for r in items(&pg.root) {
                let Some(n) = name_of(r) else {
                    continue;
                };
                for e in field(r, section).map(|s| fields(&s.val)).unwrap_or(&[]) {
                    if let Some(rule) = str_of(&e.val) {
                        out.push((e.key.clone(), Hit { file: pg.rel.clone(), region: n.to_string(), rule: one_line(rule) }));
                    }
                }
            }
        }
        out
    }

    pub fn region_metas(&self) -> Vec<RegionMeta> {
        let mut out: Vec<RegionMeta> = Vec::new();
        for pg in &self.pages {
            let rel: String = format!("logic/World/{}", pg.rel);
            for r in items(&pg.root) {
                let Some(name) = name_of(r) else {
                    continue;
                };
                let scene: String = field(r, "scene").and_then(|f| str_of(&f.val)).unwrap_or("").to_string();
                let dungeon: String = field(r, "dungeon").and_then(|f| str_of(&f.val)).unwrap_or("").to_string();
                out.push(RegionMeta { name: name.to_string(), file: rel.clone(), scene, dungeon });
            }
        }
        out
    }

    pub fn default_region_for_area(&self, area: &str, folder: &str) -> Option<String> {
        let metas: Vec<RegionMeta> = self.region_metas();
        let a_norm: String = norm_key(area);
        let f_norm: String = norm_key(folder);
        if !a_norm.is_empty() {
            if let Some(r) = metas.iter().find(|r| norm_key(&r.name) == a_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = metas.iter().find(|r| norm_key(file_stem(&r.file)) == a_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = metas.iter().find(|r| norm_key(&r.scene) == a_norm || norm_key(&r.dungeon) == a_norm) {
                return Some(r.name.clone());
            }
        }
        if !f_norm.is_empty() {
            if let Some(r) = metas.iter().find(|r| norm_key(file_stem(&r.file)) == f_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = metas.iter().find(|r| norm_key(&r.name) == f_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = metas.iter().find(|r| norm_key(&r.scene) == f_norm || norm_key(&r.dungeon) == f_norm) {
                return Some(r.name.clone());
            }
        }
        None
    }
}

pub fn check_rule(rule: &str) -> Hr<String> {
    let r: String = one_line(rule);
    if r.is_empty() {
        return Err(Fail::new(422, "the rule is empty: write True when nothing is needed"));
    }
    let mut depth: i64 = 0;
    for c in r.chars() {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if depth < 0 {
            return Err(Fail::new(422, &format!("the rule closes a ( that was never opened: {r}")));
        }
    }
    if depth != 0 {
        return Err(Fail::new(422, &format!("the rule leaves {depth} ( open: {r}")));
    }
    parse_rule(&r).map_err(|e| Fail::new(422, &format!("the rule is not valid OoTR logic ({e}): {r}")))?;
    Ok(r)
}

fn regions_json(w: Option<&World>) -> Json {
    Json::Arr(w.map(World::regions).unwrap_or_default().iter().map(|(r, f)| Json::obj().with("region", r.as_str().into()).with("file", f.as_str().into())).collect())
}

fn remake_row(dir: &P, id: &str) -> Res<Option<(String, usize, Json)>> {
    for f in REMAKE {
        let Ok(text) = fs::read_to_string(dir.join(f)) else {
            continue;
        };
        let doc: Json = js::parse(&text)?;
        for (i, row) in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            if row.get("name").and_then(Json::as_str) == Some(id) {
                return Ok(Some((f.to_string(), i, row.clone())));
            }
        }
    }
    Ok(None)
}

fn shown_file(rel: &str) -> String {
    format!("World/{rel}")
}

pub fn target(world: Option<&P>, remake: Option<&P>, kind: &str, id: &str, region: Option<&str>) -> Hr<Json> {
    let id: &str = id.trim();
    if id.is_empty() {
        return Err(Fail::bad("id is empty"));
    }
    let w: Option<World> = world.map(load).transpose()?;
    let base = |kind: &str, region: &str, file: Option<String>, rule: &str, found: bool| {
        Json::obj()
            .with("kind", kind.into())
            .with("id", id.into())
            .with("region", region.into())
            .with("world_file", file.map_or(Json::Null, |f| f.as_str().into()))
            .with("rule", rule.into())
            .with("found", found.into())
            .with("regions", regions_json(w.as_ref()))
    };
    match kind {
        "gs_pool" => {
            let w: &World = w.as_ref().ok_or_else(|| Fail::new(409, "no data/logic/World folder was found, so Gold Skulltula logic can't be read"))?;
            match w.find(POOL, id).into_iter().next() {
                Some(h) => Ok(base("gs_pool", &h.region, Some(shown_file(&h.file)), &h.rule, true)),
                None => {
                    let r: &str = region.unwrap_or("").trim();
                    let file: Option<String> = w.page_of(r).map(|pg| shown_file(&pg.rel));
                    Ok(base("gs_pool", r, file, "True", false))
                }
            }
        }
        "location" => {
            let hits: Vec<Hit> = w.as_ref().map(|w| w.find(LOCATIONS, id)).unwrap_or_default();
            let pick: Option<&Hit> = hits.iter().find(|h| region.is_some_and(|r| r == h.region)).or_else(|| hits.first());
            if let Some(h) = pick {
                let also: Vec<&str> = hits.iter().filter(|x| x.region != h.region).map(|x| x.region.as_str()).collect();
                return Ok(base("location", &h.region, Some(shown_file(&h.file)), &h.rule, true).with("also_in", Json::strs(also)));
            }
            if let Some(d) = remake
                && let Some((f, _, row)) = remake_row(d, id)?
            {
                let reg: &str = row.get("region").and_then(Json::as_str).unwrap_or("");
                let rule: String = one_line(row.get("rule").and_then(Json::as_str).unwrap_or("True"));
                let shown: &str = if rule.is_empty() { "True" } else { rule.as_str() };
                return Ok(base("remake", reg, Some(f), shown, true));
            }
            Err(Fail::new(404, &format!("{id} is no location of World/*.json, {} or {}", REMAKE[0], REMAKE[1])))
        }
        other => Err(Fail::bad(&format!("kind {other} is not gs_pool or location"))),
    }
}

pub fn pool(world: Option<&P>) -> Hr<Json> {
    let Some(dir) = world else {
        return Ok(Json::obj().with("rules", Json::Arr(Vec::new())).with("world", Json::Null));
    };
    let w: World = load(dir)?;
    let rows: Vec<Json> = w.all(POOL).into_iter().map(|(id, h)| Json::obj().with("id", id.as_str().into()).with("region", h.region.as_str().into()).with("rule", h.rule.as_str().into()).with("file", shown_file(&h.file).as_str().into())).collect();
    Ok(Json::obj().with("rules", Json::Arr(rows)).with("world", Json::Str(gs::shown(dir))))
}

pub fn pool_rule(world: Option<&P>, id: &str) -> Option<String> {
    let w: World = load(world?).ok()?;
    w.find(POOL, id).into_iter().next().map(|h| h.rule)
}

fn write_atomic(p: &P, text: &str) -> Res<()> {
    let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp: PB = p.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes())?;
    if let Err(e) = fs::rename(&tmp, p) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

fn word<'a>(j: &'a Json, k: &str) -> Hr<&'a str> {
    j.get(k).and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| Fail::bad(&format!("{k} must be a non-empty string")))
}

fn save_world(dir: &P, kind: &str, id: &str, region: &str, rule: &str, old: Option<&str>) -> Hr<Json> {
    let w: World = load(dir)?;
    let section: &str = if kind == "gs_pool" { POOL } else { LOCATIONS };
    let to: &Page = w.page_of(region).ok_or_else(|| Fail::new(422, &format!("region {region} is not a region of World/*.json")))?;
    let now: Vec<Hit> = w.find(section, id);
    if kind == "location" && now.is_empty() {
        return Err(Fail::new(404, &format!("{id} is no location of World/*.json")));
    }
    let many: bool = kind == "location" && now.len() > 1;
    if many && !now.iter().any(|h| h.region == region) {
        let list: Vec<&str> = now.iter().map(|h| h.region.as_str()).collect();
        return Err(Fail::new(422, &format!("{id} is listed in {} regions ({}), so it can't be moved: pick one of them", now.len(), list.join(", "))));
    }
    let mut olds: BS<(String, String)> = if many { BS::new() } else { now.iter().filter(|h| h.region != region).map(|h| (h.file.clone(), h.region.clone())).collect() };
    if kind == "gs_pool"
        && let Some(o) = old.filter(|o| *o != region)
        && let Some(pg) = w.page_of(o)
    {
        olds.insert((pg.rel.clone(), o.to_string()));
    }
    let mut texts: BM<String, String> = BM::new();
    let mut moved: Vec<String> = Vec::new();
    for (file, reg) in &olds {
        let Some(pg) = w.pages.iter().find(|pg| &pg.rel == file) else {
            continue;
        };
        let cur: String = texts.get(file).cloned().unwrap_or_else(|| pg.text.clone());
        if let Some(t) = take(&cur, reg, section, id)? {
            texts.insert(file.clone(), t);
            moved.push(reg.clone());
        }
    }
    let cur: String = texts.get(&to.rel).cloned().unwrap_or_else(|| to.text.clone());
    texts.insert(to.rel.clone(), put(&cur, region, section, id, rule)?);
    for (rel, t) in &texts {
        logic_json::parse(t).map_err(|e| Fail::new(500, &format!("World/{rel} would not read back after the edit, so nothing was saved: {e}")))?;
        let back: Node = scan(t)?;
        if rel == &to.rel && region_node(&back, region).and_then(|r| field(r, section)).and_then(|s| field(&s.val, id)).and_then(|f| str_of(&f.val)) != Some(rule) {
            return Err(Fail::new(500, &format!("World/{rel} did not take the new rule, so nothing was saved")));
        }
    }
    for (rel, t) in &texts {
        let Some(pg) = w.pages.iter().find(|pg| &pg.rel == rel) else {
            continue;
        };
        write_atomic(&pg.path, t)?;
    }
    Ok(Json::obj()
        .with("ok", true.into())
        .with("kind", kind.into())
        .with("id", id.into())
        .with("file", shown_file(&to.rel).as_str().into())
        .with("region", region.into())
        .with("rule", rule.into())
        .with("moved_from", Json::strs(moved.iter().map(String::as_str))))
}

fn save_remake(world: Option<&P>, remake: Option<&P>, id: &str, region: &str, rule: &str, held: &MG<'static, ()>) -> Hr<Json> {
    let dir: &P = remake.ok_or_else(|| Fail::new(409, "no ootrr data folder was found, so the remake catalogs can't be edited"))?;
    if let Some(w) = world.map(load).transpose()?
        && w.page_of(region).is_none()
    {
        return Err(Fail::new(422, &format!("region {region} is not a region of World/*.json")));
    }
    let (file, idx, _): (String, usize, Json) = remake_row(dir, id)?.ok_or_else(|| Fail::new(404, &format!("{id} is in neither {} nor {}", REMAKE[0], REMAKE[1])))?;
    let edit: Json = Json::obj().with("file", file.as_str().into()).with("idx", Json::Int(idx as i64)).with("was", id.into()).with("region", region.into()).with("rule", rule.into());
    editor::apply_edits_held(Some(dir), &Json::obj().with("edits", Json::Arr(vec![edit])), held)?;
    Ok(Json::obj().with("ok", true.into()).with("kind", "remake".into()).with("id", id.into()).with("file", file.as_str().into()).with("region", region.into()).with("rule", rule.into()).with("moved_from", Json::Arr(Vec::new())))
}

pub fn save(world: Option<&P>, remake: Option<&P>, j: &Json) -> Hr<Json> {
    let kind: &str = word(j, "kind")?;
    if !KINDS.contains(&kind) {
        return Err(Fail::bad(&format!("kind {kind} is not one of {}", KINDS.join(", "))));
    }
    let id: &str = word(j, "id")?;
    let region: &str = word(j, "region")?;
    let rule: String = check_rule(j.get("rule").and_then(Json::as_str).unwrap_or(""))?;
    let old: Option<&str> = j.get("old_region").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty());
    let held: MG<'static, ()> = crate::data_lock::hold();
    match kind {
        "remake" => save_remake(world, remake, id, region, &rule, &held),
        _ => {
            let dir: &P = world.ok_or_else(|| Fail::new(409, "no data/logic/World folder was found, so logic can't be saved"))?;
            save_world(dir, kind, id, region, &rule, old)
        }
    }
}

pub fn all_locations_map(world_dir: &P) -> BM<String, Hit> {
    let mut out: BM<String, Hit> = BM::new();
    let Ok(w) = load(world_dir) else {
        return out;
    };
    for (id, h) in w.all(LOCATIONS) {
        out.entry(id).or_insert_with(|| Hit {
            file: format!("logic/World/{}", h.file),
            region: h.region,
            rule: h.rule,
        });
    }
    out
}

pub fn regions_list(override_dir: Option<&P>) -> Hr<Json> {
    let dir: PB = editor::data_dir(override_dir).ok_or_else(|| Fail::new(404, "ootrr data/ folder not found"))?;
    let world_dir: PB = dir.join("logic").join("World");
    if !world_dir.is_dir() {
        return Ok(Json::obj().with("regions", Json::Arr(Vec::new())));
    }
    let w: World = load(&world_dir)?;
    let list: Vec<Json> = w
        .region_metas()
        .into_iter()
        .map(|r| {
            Json::obj()
                .with("file", r.file.as_str().into())
                .with("region", r.name.as_str().into())
                .with("scene", r.scene.as_str().into())
                .with("dungeon", r.dungeon.as_str().into())
        })
        .collect();
    Ok(Json::obj().with("regions", Json::Arr(list)))
}

pub fn find_location(override_dir: Option<&P>, name: &str) -> Hr<Json> {
    let dir: PB = editor::data_dir(override_dir).ok_or_else(|| Fail::new(404, "ootrr data/ folder not found"))?;
    let trimmed: &str = name.trim();
    if trimmed.is_empty() {
        return Ok(Json::obj().with("found", false.into()));
    }
    let world_dir: PB = dir.join("logic").join("World");
    if !world_dir.is_dir() {
        return Ok(Json::obj().with("found", false.into()));
    }
    let w: World = load(&world_dir)?;
    let hits: Vec<Hit> = w.find(LOCATIONS, trimmed);
    let Some(first) = hits.first() else {
        return Ok(Json::obj().with("found", false.into()));
    };
    let also: Vec<&str> = hits.iter().skip(1).map(|h| h.region.as_str()).collect();
    Ok(Json::obj()
        .with("found", true.into())
        .with("name", trimmed.into())
        .with("file", format!("logic/World/{}", first.file).as_str().into())
        .with("region", first.region.as_str().into())
        .with("rule", first.rule.as_str().into())
        .with("also_in", Json::strs(also)))
}

fn scan_hits(pages: &[Page], texts: &BM<String, String>, id: &str) -> Res<Vec<Hit>> {
    let mut out: Vec<Hit> = Vec::new();
    for pg in pages {
        let t: &str = texts.get(&pg.rel).map(String::as_str).unwrap_or(&pg.text);
        let root: Node = scan(t)?;
        for r in items(&root) {
            let Some(n) = name_of(r) else {
                continue;
            };
            if let Some(e) = field(r, LOCATIONS).and_then(|s| field(&s.val, id))
                && let Some(rule) = str_of(&e.val)
            {
                out.push(Hit { file: pg.rel.clone(), region: n.to_string(), rule: one_line(rule) });
            }
        }
    }
    Ok(out)
}

pub(crate) fn prepare_world_writes(
    world_dir: &P,
    ops: &[WorldOp],
    preloaded: Option<&BM<PB, String>>,
) -> Hr<Vec<(PB, String, String)>> {
    if ops.is_empty() {
        return Ok(Vec::new());
    }
    let w: World = load(world_dir)?;
    let mut initial: BM<String, String> = BM::new();
    let mut texts: BM<String, String> = BM::new();
    for pg in &w.pages {
        let start: String = preloaded.and_then(|m| m.get(&pg.path)).cloned().unwrap_or_else(|| pg.text.clone());
        initial.insert(pg.rel.clone(), start.clone());
        texts.insert(pg.rel.clone(), start);
    }

    let mut verify_targets: Vec<(String, String, String, String)> = Vec::new();
    for op in ops {
        match op {
            WorldOp::Rename { old_name, new_name } => {
                if old_name == new_name {
                    continue;
                }
                for pg in &w.pages {
                    let cur: String = texts.get(&pg.rel).cloned().unwrap_or_default();
                    let root: Node = scan(&cur)?;
                    let mut reg_names: Vec<String> = Vec::new();
                    for r in items(&root) {
                        if let Some(rn) = name_of(r) {
                            reg_names.push(rn.to_string());
                        }
                    }
                    let mut next: String = cur;
                    let mut changed: bool = false;
                    for rn in reg_names {
                        if let Some(updated) = rename_key(&next, &rn, LOCATIONS, old_name, new_name).map_err(|e| Fail::new(409, &e.to_string()))? {
                            next = updated;
                            changed = true;
                        }
                    }
                    if changed {
                        texts.insert(pg.rel.clone(), next);
                    }
                }
            }
            WorldOp::Remove { name } => {
                for pg in &w.pages {
                    let mut cur: String = texts.get(&pg.rel).cloned().unwrap_or_default();
                    let mut changed: bool = false;
                    loop {
                        let root: Node = scan(&cur)?;
                        let hit_reg: Option<String> = items(&root).iter().find_map(|r| {
                            let rn: &str = name_of(r)?;
                            field(r, LOCATIONS).and_then(|s| field(&s.val, name)).map(|_| rn.to_string())
                        });
                        let Some(rn) = hit_reg else {
                            break;
                        };
                        if let Some(updated) = take(&cur, &rn, LOCATIONS, name)? {
                            cur = updated;
                            changed = true;
                        } else {
                            break;
                        }
                    }
                    if changed {
                        texts.insert(pg.rel.clone(), cur);
                    }
                }
            }
            WorldOp::Upsert { name, region, rule } => {
                let checked: String = check_rule(rule)?;
                let to: &Page = w.page_of(region).ok_or_else(|| Fail::new(422, &format!("logic region '{region}' not found in data/logic/World")))?;
                let now: Vec<Hit> = scan_hits(&w.pages, &texts, name)?;
                let many: bool = now.len() > 1;
                if many && !now.iter().any(|h| h.region == *region) {
                    let list: Vec<&str> = now.iter().map(|h| h.region.as_str()).collect();
                    return Err(Fail::new(422, &format!("{name} is listed in {} regions ({}), so it can't be moved: pick one of them", now.len(), list.join(", "))));
                }
                if !many {
                    for h in &now {
                        if h.region != *region
                            && let Some(cur) = texts.get(&h.file).cloned()
                            && let Some(updated) = take(&cur, &h.region, LOCATIONS, name)?
                        {
                            texts.insert(h.file.clone(), updated);
                        }
                    }
                }
                let cur_to: String = texts.get(&to.rel).cloned().unwrap_or_default();
                let next_to: String = put(&cur_to, region, LOCATIONS, name, &checked)?;
                texts.insert(to.rel.clone(), next_to);
                verify_targets.push((to.rel.clone(), region.clone(), name.clone(), checked));
            }
        }
    }

    let mut out: Vec<(PB, String, String)> = Vec::new();
    for pg in &w.pages {
        let Some(after) = texts.get(&pg.rel) else {
            continue;
        };
        if initial.get(&pg.rel).is_some_and(|b| b == after) {
            continue;
        }
        logic_json::parse(after).map_err(|e| Fail::new(500, &format!("World/{} would not read back after the edit, so nothing was saved: {e}", pg.rel)))?;
        let back: Node = scan(after)?;
        for (rel, region, name, rule) in verify_targets.iter().filter(|(r, _, _, _)| r == &pg.rel) {
            if region_node(&back, region).and_then(|r| field(r, LOCATIONS)).and_then(|s| field(&s.val, name)).and_then(|f| str_of(&f.val)).map(one_line).as_deref() != Some(rule.as_str()) {
                return Err(Fail::new(500, &format!("World/{rel} did not take the new rule for {name}, so nothing was saved")));
            }
        }
        out.push((pg.path.clone(), format!("logic/World/{}", pg.rel), after.clone()));
    }
    Ok(out)
}

pub fn set_location(override_dir: Option<&P>, body: &Json) -> Hr<Json> {
    let _held: MG<'static, ()> = data_lock::hold();
    let dir: PB = editor::data_dir(override_dir).ok_or_else(|| Fail::new(404, "ootrr data/ folder not found"))?;
    let world_dir: PB = dir.join("logic").join("World");
    if !world_dir.is_dir() {
        return Err(Fail::new(409, "no data/logic/World folder was found, so logic can't be saved"));
    }
    let name: &str = word(body, "name")?;
    let remove: bool = body.get("remove").and_then(Json::as_bool).unwrap_or(false);
    if remove {
        let staged: Vec<(PB, String, String)> = prepare_world_writes(&world_dir, &[WorldOp::Remove { name: name.to_string() }], None)?;
        let mut files: Vec<String> = Vec::with_capacity(staged.len());
        for (p, rel, text) in &staged {
            write_atomic(p, text)?;
            files.push(rel.clone());
        }
        return Ok(Json::obj()
            .with("removed", (!staged.is_empty()).into())
            .with("name", name.into())
            .with("files", Json::strs(files.iter().map(String::as_str))));
    }
    let region: &str = word(body, "region")?;
    let rule_raw: &str = body.get("rule").and_then(Json::as_str).unwrap_or("");
    let rule: String = check_rule(rule_raw)?;
    let target_file: &str = body.get("file").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let w: World = load(&world_dir)?;
    let to: &Page = w.page_of(region).ok_or_else(|| Fail::new(422, &format!("logic region '{region}' not found in data/logic/World")))?;
    let shown_rel: String = format!("logic/World/{}", to.rel);
    if !target_file.is_empty() && target_file != shown_rel && target_file != to.rel {
        return Err(Fail::new(422, &format!("region '{region}' belongs to '{shown_rel}', not '{target_file}'")));
    }
    let staged: Vec<(PB, String, String)> = prepare_world_writes(
        &world_dir,
        &[WorldOp::Upsert { name: name.to_string(), region: region.to_string(), rule: rule.clone() }],
        None,
    )?;
    let mut files: Vec<String> = Vec::with_capacity(staged.len());
    for (p, rel, text) in &staged {
        write_atomic(p, text)?;
        files.push(rel.clone());
    }
    Ok(Json::obj()
        .with("file", shown_rel.as_str().into())
        .with("region", region.into())
        .with("name", name.into())
        .with("rule", rule.as_str().into())
        .with("files", Json::strs(files.iter().map(String::as_str))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KF: &str = "# Kokiri Forest, a test file.\n[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            # the sword\n            \"KF Kokiri Sword Chest\": \"is_child\",\n            \"KF GS Know It All House\": \"\n                is_child and can_child_attack and at_night and\n                (had_night_start or can_leave_forest or can_play(Suns_Song))\",\n            \"KF GS Bean Patch\": \"can_plant_bugs and can_child_attack\"\n        },\n        \"gs_pool\": {\n            \"kf-1\": \"can_get_night_gs\", # first spot\n            \"kf-2\": \"True\"\n        },\n        \"exits\": {\n            \"Lost Woods\": \"True\"\n        }\n    },\n    {\n        \"region_name\": \"KF Outside Deku Tree\",\n        \"locations\": {}\n    }\n]\n";
    const LW: &str = "[\n    {\n        \"region_name\": \"Lost Woods\",\n        \"locations\": {\n            \"LW Skull Kid\": \"is_child\",\n            \"Deku Baba Sticks\": \"is_child\"\n        }\n    },\n    {\n        \"region_name\": \"LW Bridge\",\n        \"locations\": {\n            \"Deku Baba Sticks\": \"is_adult\"\n        }\n    }\n]\n";

    fn tmp(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-lw-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("logic").join("World").join("Overworld")).unwrap();
        fs::write(d.join("logic").join("World").join("Overworld").join("Kokiri Forest.json"), KF).unwrap();
        fs::write(d.join("logic").join("World").join("Overworld").join("Lost Woods.json"), LW).unwrap();
        d
    }

    fn wd(d: &P) -> PB {
        d.join("logic").join("World")
    }

    fn rule_at(text: &str, region: &str, section: &str, id: &str) -> Option<String> {
        let root: Node = scan(text).unwrap();
        region_node(&root, region).and_then(|r| field(r, section)).and_then(|s| field(&s.val, id)).and_then(|f| str_of(&f.val)).map(one_line)
    }

    #[test]
    fn the_scanner_reads_comments_and_multi_line_rules() {
        let root: Node = scan(KF).unwrap();
        assert_eq!(items(&root).len(), 2);
        assert_eq!(rule_at(KF, "Kokiri Forest", POOL, "kf-1").as_deref(), Some("can_get_night_gs"));
        assert_eq!(rule_at(KF, "Kokiri Forest", LOCATIONS, "KF GS Know It All House").as_deref(), Some("is_child and can_child_attack and at_night and (had_night_start or can_leave_forest or can_play(Suns_Song))"));
        assert!(scan("[{\"a\": }]").is_err());
        assert!(scan("[{\"a\": \"b\"} x").is_err());
        assert!(scan("{\"a\": \"open").is_err());
        assert_eq!(rule_at("[{\"region_name\": \"R\", \"locations\": {\"A\": \"x\\u0041\"},}]", "R", LOCATIONS, "A").as_deref(), Some("xA"));
    }

    #[test]
    fn put_replaces_inserts_and_adds_a_section_keeping_comments() {
        let a: String = put(KF, "Kokiri Forest", POOL, "kf-1", "can_use(Boomerang)").unwrap();
        assert_eq!(rule_at(&a, "Kokiri Forest", POOL, "kf-1").as_deref(), Some("can_use(Boomerang)"));
        assert!(a.contains("\"kf-1\": \"can_use(Boomerang)\", # first spot\n"), "{a}");
        assert!(a.starts_with("# Kokiri Forest, a test file.\n") && a.contains("# the sword"));
        let b: String = put(KF, "Kokiri Forest", POOL, "kf-3", "is_adult").unwrap();
        assert!(b.contains("            \"kf-2\": \"True\",\n            \"kf-3\": \"is_adult\"\n        },"), "{b}");
        let c: String = put(KF, "KF Outside Deku Tree", POOL, "kf-9", "(can_use(Boomerang) or can_use(Hookshot)) and can_get_night_gs").unwrap();
        assert!(c.contains("        \"locations\": {},\n        \"gs_pool\": {\n            \"kf-9\": \"(can_use(Boomerang) or can_use(Hookshot)) and can_get_night_gs\"\n        }\n    }"), "{c}");
        let d: String = put(KF, "KF Outside Deku Tree", LOCATIONS, "KF New", "True").unwrap();
        assert!(d.contains("        \"locations\": {\n            \"KF New\": \"True\"\n        }\n"), "{d}");
        for t in [&a, &b, &c, &d] {
            assert!(logic_json::parse(t).is_ok(), "{t}");
        }
        assert!(put(KF, "Nowhere", POOL, "x", "True").is_err());
        assert!(put(KF, "Kokiri Forest", "scene", "x", "True").is_err());
        let crlf: String = KF.replace('\n', "\r\n");
        let e: String = put(&crlf, "Kokiri Forest", POOL, "kf-3", "True").unwrap();
        assert!(e.contains("\"kf-2\": \"True\",\r\n            \"kf-3\": \"True\"\r\n") && !e.replace("\r\n", "").contains('\n'), "{e}");
    }

    #[test]
    fn take_removes_first_last_and_only_entries_cleanly() {
        let a: String = take(KF, "Kokiri Forest", POOL, "kf-1").unwrap().unwrap();
        assert!(a.contains("        \"gs_pool\": {\n            \"kf-2\": \"True\"\n        },"), "{a}");
        let b: String = take(KF, "Kokiri Forest", POOL, "kf-2").unwrap().unwrap();
        assert!(b.contains("        \"gs_pool\": {\n            \"kf-1\": \"can_get_night_gs\" # first spot\n        },"), "{b}");
        let c: String = take(&a, "Kokiri Forest", POOL, "kf-2").unwrap().unwrap();
        assert!(c.contains("        \"gs_pool\": {},\n"), "{c}");
        let d: String = take(KF, "Kokiri Forest", LOCATIONS, "KF GS Know It All House").unwrap().unwrap();
        assert!(d.contains("# the sword") && rule_at(&d, "Kokiri Forest", LOCATIONS, "KF GS Know It All House").is_none());
        assert_eq!(rule_at(&d, "Kokiri Forest", LOCATIONS, "KF GS Bean Patch").as_deref(), Some("can_plant_bugs and can_child_attack"));
        for t in [&a, &b, &c, &d] {
            assert!(logic_json::parse(t).is_ok(), "{t}");
        }
        assert_eq!(take(KF, "Kokiri Forest", POOL, "nope").unwrap(), None);
        assert_eq!(take(KF, "Nowhere", POOL, "kf-1").unwrap(), None);
    }

    #[test]
    fn rules_must_be_valid_logic() {
        assert_eq!(check_rule("  (can_use(Boomerang)\n or can_use(Hookshot))  and can_get_night_gs ").unwrap(), "(can_use(Boomerang) or can_use(Hookshot)) and can_get_night_gs");
        assert_eq!(check_rule("True").unwrap(), "True");
        assert_eq!(check_rule("'Deku Tree Clear' or is_adult").unwrap(), "'Deku Tree Clear' or is_adult");
        let bad: [(&str, &str); 6] = [("", "empty"), ("   ", "empty"), ("(is_child", "leaves 1 ( open"), ("is_child)", "never opened"), ("is_child and", "not valid OoTR logic"), ("is_child # x", "not valid OoTR logic")];
        for (r, why) in bad {
            let e: Fail = check_rule(r).unwrap_err();
            assert!(e.status == 422 && e.msg.contains(why), "{r}: {e:?}");
        }
    }

    #[test]
    fn the_world_finds_regions_entries_and_moves_a_spot_between_files() {
        let d: PB = tmp("move");
        let w: World = load(&wd(&d)).unwrap();
        assert_eq!(w.regions(), [("Kokiri Forest".to_string(), "Overworld/Kokiri Forest.json".to_string()), ("KF Outside Deku Tree".to_string(), "Overworld/Kokiri Forest.json".to_string()), ("Lost Woods".to_string(), "Overworld/Lost Woods.json".to_string()), ("LW Bridge".to_string(), "Overworld/Lost Woods.json".to_string())]);
        assert_eq!(w.find(POOL, "kf-1"), [Hit { file: "Overworld/Kokiri Forest.json".into(), region: "Kokiri Forest".into(), rule: "can_get_night_gs".into() }]);
        assert_eq!(w.all(POOL).len(), 2);
        let body: Json = js::parse(r#"{"kind":"gs_pool","id":"kf-1","region":"Lost Woods","rule":"can_use(Hookshot)","old_region":"Kokiri Forest"}"#).unwrap();
        let out: Json = save(Some(&wd(&d)), None, &body).unwrap();
        assert_eq!(out.get("file").and_then(Json::as_str), Some("World/Overworld/Lost Woods.json"));
        assert_eq!(out.get("moved_from").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let kf: String = fs::read_to_string(wd(&d).join("Overworld").join("Kokiri Forest.json")).unwrap();
        let lw: String = fs::read_to_string(wd(&d).join("Overworld").join("Lost Woods.json")).unwrap();
        assert!(rule_at(&kf, "Kokiri Forest", POOL, "kf-1").is_none() && kf.contains("# the sword"));
        assert_eq!(rule_at(&lw, "Lost Woods", POOL, "kf-1").as_deref(), Some("can_use(Hookshot)"));
        let again: Json = js::parse(r#"{"kind":"gs_pool","id":"kf-1","region":"Lost Woods","rule":"True"}"#).unwrap();
        save(Some(&wd(&d)), None, &again).unwrap();
        let lw2: String = fs::read_to_string(wd(&d).join("Overworld").join("Lost Woods.json")).unwrap();
        assert_eq!(rule_at(&lw2, "Lost Woods", POOL, "kf-1").as_deref(), Some("True"));
        assert_eq!(load(&wd(&d)).unwrap().find(POOL, "kf-1").len(), 1);
        let loc: Json = js::parse(r#"{"kind":"location","id":"KF Kokiri Sword Chest","region":"KF Outside Deku Tree","rule":"is_child and can_cut_shrubs"}"#).unwrap();
        save(Some(&wd(&d)), None, &loc).unwrap();
        let kf2: String = fs::read_to_string(wd(&d).join("Overworld").join("Kokiri Forest.json")).unwrap();
        assert_eq!(rule_at(&kf2, "KF Outside Deku Tree", LOCATIONS, "KF Kokiri Sword Chest").as_deref(), Some("is_child and can_cut_shrubs"));
        assert!(rule_at(&kf2, "Kokiri Forest", LOCATIONS, "KF Kokiri Sword Chest").is_none());
        let shared: Json = js::parse(r#"{"kind":"location","id":"Deku Baba Sticks","region":"Kokiri Forest","rule":"True","old_region":"Lost Woods"}"#).unwrap();
        let e: Fail = save(Some(&wd(&d)), None, &shared).unwrap_err();
        assert!(e.status == 422 && e.msg.contains("listed in 2 regions (Lost Woods, LW Bridge)"), "{e:?}");
        let bridge: Json = js::parse(r#"{"kind":"location","id":"Deku Baba Sticks","region":"LW Bridge","rule":"is_adult and can_cut_shrubs","old_region":"Lost Woods"}"#).unwrap();
        save(Some(&wd(&d)), None, &bridge).unwrap();
        let lw3: String = fs::read_to_string(wd(&d).join("Overworld").join("Lost Woods.json")).unwrap();
        assert_eq!(rule_at(&lw3, "Lost Woods", LOCATIONS, "Deku Baba Sticks").as_deref(), Some("is_child"));
        assert_eq!(rule_at(&lw3, "LW Bridge", LOCATIONS, "Deku Baba Sticks").as_deref(), Some("is_adult and can_cut_shrubs"));
        let t: Json = target(Some(&wd(&d)), None, "location", "Deku Baba Sticks", Some("LW Bridge")).unwrap();
        assert_eq!(t.get("rule").and_then(Json::as_str), Some("is_adult and can_cut_shrubs"));
        assert_eq!(t.get("also_in"), Some(&Json::strs(["Lost Woods"])));
        let cases: [(&str, u16); 5] = [
            (r#"{"kind":"location","id":"Nope","region":"Lost Woods","rule":"True"}"#, 404),
            (r#"{"kind":"gs_pool","id":"kf-1","region":"Moon","rule":"True"}"#, 422),
            (r#"{"kind":"gs_pool","id":"kf-1","region":"Lost Woods","rule":"(True"}"#, 422),
            (r#"{"kind":"elsewhere","id":"kf-1","region":"Lost Woods","rule":"True"}"#, 400),
            (r#"{"kind":"gs_pool","id":"","region":"Lost Woods","rule":"True"}"#, 400),
        ];
        for (b, st) in cases {
            assert_eq!(save(Some(&wd(&d)), None, &js::parse(b).unwrap()).unwrap_err().status, st, "{b}");
        }
        assert!(fs::read_dir(wd(&d).join("Overworld")).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn targets_fall_back_to_the_remake_catalogs() {
        let d: PB = tmp("target");
        fs::write(d.join("pots_remake.json"), "{\"format\":1,\"locations\":[\n{\"name\":\"KF Remake Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"region\":\"Kokiri Forest\",\"rule\":\"is_child\",\"refs\":[]}\n]}\n").unwrap();
        let t: Json = target(Some(&wd(&d)), Some(&d), "gs_pool", "kf-2", None).unwrap();
        assert_eq!((t.get("region").and_then(Json::as_str), t.get("rule").and_then(Json::as_str), t.get("found").and_then(Json::as_bool)), (Some("Kokiri Forest"), Some("True"), Some(true)));
        assert_eq!(t.get("regions").and_then(Json::as_arr).map(<[Json]>::len), Some(4));
        let n: Json = target(Some(&wd(&d)), Some(&d), "gs_pool", "lw-1", Some("Lost Woods")).unwrap();
        assert_eq!((n.get("world_file").and_then(Json::as_str), n.get("rule").and_then(Json::as_str), n.get("found").and_then(Json::as_bool)), (Some("World/Overworld/Lost Woods.json"), Some("True"), Some(false)));
        let l: Json = target(Some(&wd(&d)), Some(&d), "location", "LW Skull Kid", None).unwrap();
        assert_eq!((l.get("kind").and_then(Json::as_str), l.get("region").and_then(Json::as_str)), (Some("location"), Some("Lost Woods")));
        let r: Json = target(Some(&wd(&d)), Some(&d), "location", "KF Remake Pot 1", None).unwrap();
        assert_eq!((r.get("kind").and_then(Json::as_str), r.get("world_file").and_then(Json::as_str), r.get("rule").and_then(Json::as_str)), (Some("remake"), Some("pots_remake.json"), Some("is_child")));
        assert_eq!(target(Some(&wd(&d)), Some(&d), "location", "Nothing", None).unwrap_err().status, 404);
        assert_eq!(target(None, Some(&d), "gs_pool", "kf-1", None).unwrap_err().status, 409);
        let body: Json = js::parse(r#"{"kind":"remake","id":"KF Remake Pot 1","region":"KF Outside Deku Tree","rule":"is_child and can_break_pot"}"#).unwrap();
        save(Some(&wd(&d)), Some(&d), &body).unwrap();
        let back: Json = target(Some(&wd(&d)), Some(&d), "location", "KF Remake Pot 1", None).unwrap();
        assert_eq!((back.get("region").and_then(Json::as_str), back.get("rule").and_then(Json::as_str)), (Some("KF Outside Deku Tree"), Some("is_child and can_break_pot")));
        let moon: Json = js::parse(r#"{"kind":"remake","id":"KF Remake Pot 1","region":"Moon","rule":"True"}"#).unwrap();
        assert_eq!(save(Some(&wd(&d)), Some(&d), &moon).unwrap_err().status, 422);
        assert_eq!(pool_rule(Some(&wd(&d)), "kf-1").as_deref(), Some("can_get_night_gs"));
        assert_eq!(pool(Some(&wd(&d))).unwrap().get("rules").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        assert_eq!(world_dir(&[d.join("nothing"), d.clone()]), Some(gs::tidy(&wd(&d))));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn every_repo_world_file_scans_and_takes_an_edit() {
        let dir: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data").join("logic").join("World");
        let w: World = load(&dir).unwrap();
        assert!(w.pages.len() > 10);
        let mut edited: usize = 0;
        for pg in &w.pages {
            let core: logic_json::Json = logic_json::parse(&pg.text).unwrap();
            let named: usize = core.as_arr().unwrap_or(&[]).iter().filter(|r| r.get("region_name").is_some()).count();
            assert_eq!(items(&pg.root).iter().filter(|r| name_of(r).is_some()).count(), named, "{}", pg.rel);
            let Some((region, id, rule)) = items(&pg.root).iter().find_map(|r| {
                let e: &Field = field(r, LOCATIONS).and_then(|s| fields(&s.val).first())?;
                Some((name_of(r)?.to_string(), e.key.clone(), one_line(str_of(&e.val)?)))
            }) else {
                continue;
            };
            let same: String = put(&pg.text, &region, LOCATIONS, &id, &rule).unwrap();
            assert!(logic_json::parse(&same).is_ok(), "{}", pg.rel);
            assert_eq!(rule_at(&same, &region, LOCATIONS, &id), Some(rule.clone()), "{}", pg.rel);
            let added: String = put(&pg.text, &region, POOL, "zz-test", "True").unwrap();
            assert!(logic_json::parse(&added).is_ok(), "{}", pg.rel);
            let gone: String = take(&added, &region, POOL, "zz-test").unwrap().unwrap();
            assert!(logic_json::parse(&gone).is_ok(), "{}", pg.rel);
            edited += 1;
        }
        assert!(edited > 10, "{edited}");
    }

    fn rq(method: &str, path: &str, query: &[(&str, &str)], own: bool, body: &str) -> ootrr_web::req::Req {
        let mut heads: Vec<(String, String)> = vec![("host".into(), "127.0.0.1:47840".into()), ("content-type".into(), "application/json".into())];
        if own {
            heads.push(("origin".into(), "http://127.0.0.1:47840".into()));
        }
        ootrr_web::req::Req { method: method.into(), path: path.into(), query: query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), heads, body: body.as_bytes().to_vec() }
    }

    fn ask(a: &crate::api::Api, r: ootrr_web::req::Req) -> (u16, Json) {
        let o: crate::api::Answer = a.answer(&r);
        let t: String = String::from_utf8(o.body).unwrap();
        (o.status, js::parse(&t).unwrap())
    }

    #[test]
    fn the_routes_read_and_save_with_an_origin_check() {
        let d: PB = tmp("http");
        let a: crate::api::Api = crate::api::Api::new(false, false).with_data_dir(Some(d.clone()));
        let (st, j): (u16, Json) = ask(&a, rq("GET", "/api/logic-win/target", &[("kind", "gs_pool"), ("id", "kf-1")], false, ""));
        assert_eq!(st, 200, "{j}");
        assert_eq!(j.get("rule").and_then(Json::as_str), Some("can_get_night_gs"));
        let (st, j): (u16, Json) = ask(&a, rq("GET", "/api/logic-win/pool", &[], false, ""));
        assert_eq!((st, j.get("rules").and_then(Json::as_arr).map(<[Json]>::len)), (200, Some(2)));
        let body: &str = r#"{"kind":"gs_pool","id":"kf-1","region":"Kokiri Forest","rule":"can_use(Boomerang) or can_use(Hookshot)"}"#;
        assert_eq!(ask(&a, rq("POST", "/api/logic-win/save", &[], false, body)).0, 403);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/logic-win/save", &[], true, r#"{"kind":"gs_pool","id":"kf-1","region":"Kokiri Forest","rule":"can_use(Boomerang"}"#));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("open")), "{st} {j}");
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/logic-win/save", &[], true, body));
        assert_eq!(st, 200, "{j}");
        assert_eq!(j.get("file").and_then(Json::as_str), Some("World/Overworld/Kokiri Forest.json"));
        assert_eq!(pool_rule(Some(&wd(&d)), "kf-1").as_deref(), Some("can_use(Boomerang) or can_use(Hookshot)"));
        assert_eq!(ask(&a, rq("GET", "/api/logic-win/target", &[("kind", "location"), ("id", "Nope")], false, "")).0, 404);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn logic_save_targets_one_data_dir_even_with_longshot_mod_set() {
        let primary: PB = tmp("one-primary");
        let other: PB = tmp("one-mod");
        fs::write(primary.join("pots_remake.json"), "{\"format\":1,\"locations\":[\n{\"name\":\"KF Remake Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"region\":\"Kokiri Forest\",\"rule\":\"True\",\"refs\":[]}\n]}\n").unwrap();
        let a: crate::api::Api = crate::api::Api::new(false, false)
            .with_data_dir(Some(primary.clone()))
            .with_longshot_mod(Some(other.clone()));
        let gs_body: &str = r#"{"kind":"gs_pool","id":"kf-1","region":"Kokiri Forest","rule":"True"}"#;
        let remake_body: &str = r#"{"kind":"remake","id":"KF Remake Pot 1","region":"KF Outside Deku Tree","rule":"is_child"}"#;
        assert_eq!(ask(&a, rq("POST", "/api/logic-win/save", &[], true, gs_body)).0, 200);
        assert_eq!(ask(&a, rq("POST", "/api/logic-win/save", &[], true, remake_body)).0, 200);
        assert_eq!(pool_rule(Some(&wd(&primary)), "kf-1").as_deref(), Some("True"));
        assert_eq!(pool_rule(Some(&wd(&other)), "kf-1").as_deref(), Some("can_get_night_gs"));
        let pot_back: Json = target(Some(&wd(&primary)), Some(&primary), "location", "KF Remake Pot 1", None).unwrap();
        assert_eq!(pot_back.get("rule").and_then(Json::as_str), Some("is_child"));
        fs::remove_dir_all(&primary).unwrap();
        fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn a_logic_save_waits_for_the_data_lock_and_a_remake_save_does_not_take_it_twice() {
        let d: PB = tmp("lock");
        fs::write(d.join("pots_remake.json"), "{\"format\":1,\"locations\":[\n{\"name\":\"KF Remake Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"region\":\"Kokiri Forest\",\"rule\":\"True\",\"refs\":[]}\n]}\n").unwrap();
        let w: PB = wd(&d);
        let (w1, w2, d2): (PB, PB, PB) = (w.clone(), w.clone(), d.clone());
        let pool: Json = js::parse(r#"{"kind":"gs_pool","id":"kf-2","region":"Kokiri Forest","rule":"is_child"}"#).unwrap();
        let pot: Json = js::parse(r#"{"kind":"remake","id":"KF Remake Pot 1","region":"KF Outside Deku Tree","rule":"is_child"}"#).unwrap();
        crate::data_lock::waits(move || save(Some(&w1), None, &pool)).unwrap();
        crate::data_lock::waits(move || save(Some(&w2), Some(&d2), &pot)).unwrap();
        assert_eq!(pool_rule(Some(&w), "kf-2").as_deref(), Some("is_child"));
        assert!(fs::read_to_string(d.join("pots_remake.json")).unwrap().contains("\"region\":\"KF Outside Deku Tree\",\"rule\":\"is_child\""));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn set_location_creates_moves_renames_and_removes_preserving_comments() {
        let d: PB = tmp("setloc");
        let w: PB = wd(&d);
        let list: Json = regions_list(Some(&d)).unwrap();
        assert_eq!(list.get("regions").and_then(Json::as_arr).map(<[Json]>::len), Some(4));

        let created: Json = set_location(
            Some(&d),
            &js::parse(r#"{"name":"KF New Check","region":"KF Outside Deku Tree","rule":"is_child and can_use(Slingshot)"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(created.get("file").and_then(Json::as_str), Some("logic/World/Overworld/Kokiri Forest.json"));
        assert_eq!(rule_at(&fs::read_to_string(w.join("Overworld/Kokiri Forest.json")).unwrap(), "KF Outside Deku Tree", LOCATIONS, "KF New Check").as_deref(), Some("is_child and can_use(Slingshot)"));

        let moved: Json = set_location(
            Some(&d),
            &js::parse(r#"{"name":"KF New Check","region":"Lost Woods","rule":"can_use(Hookshot)"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(moved.get("file").and_then(Json::as_str), Some("logic/World/Overworld/Lost Woods.json"));
        let kf_text: String = fs::read_to_string(w.join("Overworld/Kokiri Forest.json")).unwrap();
        assert!(kf_text.contains("# Kokiri Forest, a test file."));
        assert!(kf_text.contains("# the sword"));
        assert!(rule_at(&kf_text, "KF Outside Deku Tree", LOCATIONS, "KF New Check").is_none());
        assert_eq!(rule_at(&fs::read_to_string(w.join("Overworld/Lost Woods.json")).unwrap(), "Lost Woods", LOCATIONS, "KF New Check").as_deref(), Some("can_use(Hookshot)"));

        let staged: Vec<(PB, String, String)> = prepare_world_writes(
            &w,
            &[
                WorldOp::Rename { old_name: "KF New Check".into(), new_name: "LW Renamed Check".into() },
                WorldOp::Upsert { name: "LW Renamed Check".into(), region: "Kokiri Forest".into(), rule: "is_adult".into() },
            ],
            None,
        )
        .unwrap();
        assert_eq!(staged.len(), 2);
        for (p, _, txt) in staged {
            fs::write(p, txt).unwrap();
        }
        let found: Json = find_location(Some(&d), "LW Renamed Check").unwrap();
        assert_eq!(found.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(found.get("region").and_then(Json::as_str), Some("Kokiri Forest"));
        assert_eq!(found.get("rule").and_then(Json::as_str), Some("is_adult"));

        let rm: Json = set_location(Some(&d), &js::parse(r#"{"name":"LW Renamed Check","remove":true}"#).unwrap()).unwrap();
        assert_eq!(rm.get("removed").and_then(Json::as_bool), Some(true));
        assert_eq!(find_location(Some(&d), "LW Renamed Check").unwrap().get("found").and_then(Json::as_bool), Some(false));

        let bad_rule: Fail = set_location(Some(&d), &js::parse(r#"{"name":"X","region":"Kokiri Forest","rule":"(is_child"}"#).unwrap()).unwrap_err();
        assert_eq!(bad_rule.status, 422);
        let bad_reg: Fail = set_location(Some(&d), &js::parse(r#"{"name":"X","region":"Moon","rule":"True"}"#).unwrap()).unwrap_err();
        assert_eq!(bad_reg.status, 422);
        let world: World = load(&w).unwrap();
        assert_eq!(world.default_region_for_area("Kokiri Forest", "KokiriForest").as_deref(), Some("Kokiri Forest"));
        let _ = fs::remove_dir_all(&d);
    }
}
