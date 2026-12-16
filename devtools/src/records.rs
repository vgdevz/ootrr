use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::time::{SystemTime as ST, UNIX_EPOCH as EPOCH};

use ootrr_core::json::{self, Json, Limits as JL};
use ootrr_core::settings::digest::sha256_hex as sha;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

const BIG: JL = JL { depth: 64, bytes: 1 << 30 };
pub const SHORT: usize = 16;

#[derive(Clone, Copy)]
pub struct Kind {
    pub noun: &'static str,
    pub plural: &'static str,
    pub keyed: bool,
    pub custom: &'static str,
    pub fresh: &'static str,
}

struct Item {
    at: usize,
    end: usize,
    id: String,
    rec: Json,
}

struct Doc {
    text: String,
    nl: &'static str,
    open: usize,
    close: usize,
    items: Vec<Item>,
    k: Kind,
}

fn bad_file(k: &Kind, m: &str) -> Fail {
    let shape: &str = if k.keyed { "set of records keyed by id" } else { "list of records" };
    Fail::new(422, &format!("the {} file is not a {shape}: {m}", k.plural))
}

pub fn hash(b: &[u8]) -> String {
    sha(b).chars().take(SHORT).collect()
}

pub fn rev(rec: &Json) -> String {
    hash(rec.to_string().as_bytes())
}

pub(crate) fn skip(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        i += 1;
    }
    i
}

pub(crate) fn close_of(b: &[u8], at: usize) -> Option<usize> {
    let mut depth: usize = 0;
    let mut s: bool = false;
    let mut esc: bool = false;
    for (i, c) in b.iter().enumerate().skip(at) {
        if s {
            if esc {
                esc = false;
            } else if *c == b'\\' {
                esc = true;
            } else if *c == b'"' {
                s = false;
            }
            continue;
        }
        match c {
            b'"' => s = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

pub(crate) fn string_end(b: &[u8], at: usize) -> Option<usize> {
    let mut esc: bool = false;
    for (i, c) in b.iter().enumerate().skip(at + 1) {
        if esc {
            esc = false;
        } else if *c == b'\\' {
            esc = true;
        } else if *c == b'"' {
            return Some(i + 1);
        }
    }
    None
}

fn load(text: String, k: Kind) -> Hr<Doc> {
    let b: &[u8] = text.as_bytes();
    let (lead, tail): (u8, u8) = if k.keyed { (b'{', b'}') } else { (b'[', b']') };
    let start: usize = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let open: usize = skip(b, start);
    if b.get(open) != Some(&lead) {
        return Err(bad_file(&k, &format!("it does not start with {}", lead as char)));
    }
    let mut items: Vec<Item> = Vec::new();
    let mut i: usize = skip(b, open + 1);
    let close: usize = loop {
        if items.is_empty() && b.get(i) == Some(&tail) {
            break i;
        }
        let at: usize = i;
        let mut key: Option<String> = None;
        if k.keyed {
            if b.get(i) != Some(&b'"') {
                return Err(bad_file(&k, &format!("byte {i} starts no key")));
            }
            let ke: usize = string_end(b, i).ok_or_else(|| bad_file(&k, &format!("the key at byte {i} never ends")))?;
            let kj: Json = json::parse_with(text.get(i..ke).unwrap_or(""), &BIG).map_err(|e| bad_file(&k, &e.to_string()))?;
            key = kj.as_str().map(str::to_string);
            i = skip(b, ke);
            if b.get(i) != Some(&b':') {
                return Err(bad_file(&k, &format!("byte {i} is not the : after a key")));
            }
            i = skip(b, i + 1);
        }
        if b.get(i) != Some(&b'{') {
            return Err(bad_file(&k, &format!("byte {i} starts no record")));
        }
        let end: usize = close_of(b, i).ok_or_else(|| bad_file(&k, &format!("the record at byte {i} never ends")))?;
        let rec: Json = json::parse_with(text.get(i..end).unwrap_or(""), &BIG).map_err(|e| bad_file(&k, &e.to_string()))?;
        let id: String = match key {
            Some(s) => s,
            None => rec.get("id").and_then(Json::as_str).ok_or_else(|| bad_file(&k, &format!("the record at byte {i} has no text id")))?.to_string(),
        };
        if items.iter().any(|x| x.id == id) {
            return Err(bad_file(&k, &format!("id {id} is there twice")));
        }
        items.push(Item { at, end, id, rec });
        i = skip(b, end);
        match b.get(i) {
            Some(b',') => i = skip(b, i + 1),
            Some(c) if *c == tail => break i,
            _ => return Err(bad_file(&k, &format!("byte {i} is neither , nor {}", tail as char))),
        }
    };
    if skip(b, close + 1) != b.len() {
        return Err(bad_file(&k, &format!("there is text after the closing {}", tail as char)));
    }
    let head: &[u8] = b.get(..b.len().min(4096)).unwrap_or(b);
    let nl: &'static str = if head.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    Ok(Doc { text, nl, open, close, items, k })
}

fn read(p: &P, k: Kind) -> Hr<Doc> {
    let text: String = fs::read_to_string(p).map_err(|e| Fail::new(409, &format!("the {} file {} cannot be read: {e}", k.plural, p.display())))?;
    load(text, k)
}

pub fn num(f: f64) -> String {
    let e: String = format!("{f:e}");
    let (m, x): (&str, &str) = e.split_once('e').unwrap_or((e.as_str(), "0"));
    let x: i32 = x.parse().unwrap_or(0);
    if (-4..16).contains(&x) {
        let s: String = f.to_string();
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        format!("{m}e{}{:02}", if x < 0 { '-' } else { '+' }, x.unsigned_abs())
    }
}

fn text(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn line(out: &mut String, nl: &str, lvl: usize) {
    out.push_str(nl);
    out.push_str(&" ".repeat(lvl));
}

fn put(v: &Json, lvl: usize, nl: &str, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(n) => out.push_str(&n.to_string()),
        Json::Num(f) => out.push_str(&num(*f)),
        Json::Str(s) => text(s, out),
        Json::Arr(a) if a.is_empty() => out.push_str("[]"),
        Json::Obj(m) if m.is_empty() => out.push_str("{}"),
        Json::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, nl, lvl + 1);
                put(x, lvl + 1, nl, out);
            }
            line(out, nl, lvl);
            out.push(']');
        }
        Json::Obj(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, nl, lvl + 1);
                text(k, out);
                out.push_str(": ");
                put(x, lvl + 1, nl, out);
            }
            line(out, nl, lvl);
            out.push('}');
        }
    }
}

pub fn record_text(rec: &Json, nl: &str) -> String {
    let mut out: String = String::new();
    put(rec, 1, nl, &mut out);
    out
}

fn entry(d: &Doc, id: &str, rec: &Json) -> String {
    let body: String = record_text(rec, d.nl);
    if !d.k.keyed {
        return body;
    }
    let mut out: String = String::new();
    text(id, &mut out);
    out.push_str(": ");
    out.push_str(&body);
    out
}

pub(crate) fn like(old: Option<&Json>, new: &Json) -> Json {
    match (old, new) {
        (Some(Json::Num(_)), Json::Int(n)) => Json::Num(*n as f64),
        (Some(Json::Arr(o)), Json::Arr(a)) => Json::Arr(a.iter().enumerate().map(|(i, x)| like(o.get(i), x)).collect()),
        (Some(o @ Json::Obj(_)), Json::Obj(m)) => Json::Obj(m.iter().map(|(k, x)| (k.clone(), like(o.get(k), x))).collect()),
        _ => new.clone(),
    }
}

fn joined(parts: &[&str]) -> String {
    parts.concat()
}

fn cut(t: &str, a: usize, b: usize) -> &str {
    t.get(a..b).unwrap_or("")
}

fn replaced(d: &Doc, k: usize, new: &str) -> String {
    let n: usize = d.text.len();
    joined(&[cut(&d.text, 0, d.items[k].at), new, cut(&d.text, d.items[k].end, n)])
}

fn added(d: &Doc, new: &str) -> String {
    let (t, n): (&str, usize) = (d.text.as_str(), d.text.len());
    match d.items.last() {
        Some(l) => joined(&[cut(t, 0, l.end), ",", d.nl, " ", new, cut(t, l.end, n)]),
        None => joined(&[cut(t, 0, d.open + 1), d.nl, " ", new, d.nl, cut(t, d.close, n)]),
    }
}

fn inserted(d: &Doc, k: usize, new: &str) -> String {
    match d.items.get(k) {
        Some(x) => joined(&[cut(&d.text, 0, x.at), new, ",", d.nl, " ", cut(&d.text, x.at, d.text.len())]),
        None => added(d, new),
    }
}

fn removed(d: &Doc, k: usize) -> String {
    let (t, n): (&str, usize) = (d.text.as_str(), d.text.len());
    let (a, b): (usize, usize) = match (d.items.len(), k) {
        (1, _) => (d.open + 1, d.close),
        (_, 0) => (d.items[0].at, d.items[1].at),
        _ => (d.items[k - 1].end, d.items[k].end),
    };
    joined(&[cut(t, 0, a), cut(t, b, n)])
}

pub(crate) fn save(p: &P, k: &Kind, text: &str) -> Hr<()> {
    let tmp: PB = p.with_extension("json.tmp");
    let fail = |e: std::io::Error| Fail::new(500, &format!("the {} file {} was not saved: {e}", k.plural, p.display()));
    fs::write(&tmp, text.as_bytes()).and_then(|_| fs::rename(&tmp, p)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        fail(e)
    })
}

fn new_id(d: &Doc) -> String {
    if d.k.keyed {
        let top: u32 = d.items.iter().filter_map(|x| x.id.strip_prefix(d.k.custom).and_then(|s| s.parse::<u32>().ok())).max().unwrap_or(0);
        return format!("{}{:02}", d.k.custom, top + 1);
    }
    let t: u128 = ST::now().duration_since(EPOCH).map(|x| x.as_nanos()).unwrap_or(0);
    let mut n: u32 = 0;
    loop {
        let id: String = format!("{}{}", d.k.fresh, hash(format!("{t} {n} {}", d.text.len()).as_bytes()));
        if !d.items.iter().any(|x| x.id == id) {
            return id;
        }
        n += 1;
    }
}

pub fn list(p: &P, k: Kind, map: Option<&str>) -> Hr<Json> {
    let d: Doc = read(p, k)?;
    let mut recs: Vec<(String, Json)> = Vec::new();
    let mut revs: Json = Json::obj();
    for x in d.items.iter().filter(|x| map.is_none_or(|m| x.rec.get("map").and_then(Json::as_str) == Some(m))) {
        revs.put(&x.id, rev(&x.rec).into());
        recs.push((x.id.clone(), x.rec.clone()));
    }
    let all: Json = if k.keyed { Json::Obj(recs) } else { Json::Arr(recs.into_iter().map(|r| r.1).collect()) };
    Ok(Json::obj().with("version", hash(d.text.as_bytes()).into()).with(k.plural, all).with("revs", revs))
}

pub(crate) fn stale_check(k: &Kind, id: &str, cur: &Json, stale: bool, given: Option<&str>) -> Hr<()> {
    let now: String = rev(cur);
    let (n, pl): (&str, &str) = (k.noun, k.plural);
    match given {
        Some(g) if g != now => Err(Fail::new(409, &format!("{n} {id} changed on disk since you read it; reload the {pl} and make the change again"))),
        None if stale => Err(Fail::new(409, &format!("the {pl} file changed on disk since you read it and the request has no rev for {n} {id}; reload the {pl} and make the change again"))),
        _ => Ok(()),
    }
}

fn custom_only(k: &Kind, id: &str) -> Hr<()> {
    if id.starts_with(k.custom) {
        Ok(())
    } else {
        Err(Fail::bad(&format!("only a custom {} (an id starting {}) can be changed here", k.noun, k.custom)))
    }
}

struct Seg {
    id: String,
    rec: Json,
    text: String,
}

fn canonical(d: &Doc) -> bool {
    let segs: Vec<&str> = d.items.iter().map(|x| cut(&d.text, x.at, x.end)).collect();
    d.text == rebuilt(d, &segs)
}

fn rebuilt(d: &Doc, segs: &[&str]) -> String {
    let (head, tail): (&str, &str) = (cut(&d.text, 0, d.open + 1), cut(&d.text, d.close, d.text.len()));
    if segs.is_empty() {
        return joined(&[head, tail]);
    }
    let sep: String = format!(",{} ", d.nl);
    joined(&[head, d.nl, " ", &segs.join(&sep), d.nl, tail])
}

fn fresh_id(d: &Doc, segs: &[Seg]) -> String {
    let t: u128 = ST::now().duration_since(EPOCH).map(|x| x.as_nanos()).unwrap_or(0);
    let mut n: u32 = 0;
    loop {
        let id: String = format!("{}{}", d.k.fresh, hash(format!("{t} {n} {}", segs.len()).as_bytes()));
        if !segs.iter().any(|x| x.id == id) {
            return id;
        }
        n += 1;
    }
}

pub fn batch(p: &P, k: Kind, j: &Json) -> Hr<Json> {
    if k.keyed {
        return Err(Fail::bad(&format!("the {} file takes no batch", k.plural)));
    }
    let version: &str = body::text(j, "version")?;
    let ops: &[Json] = j.get("ops").and_then(Json::as_arr).ok_or_else(|| Fail::bad("ops must be a list of add and delete edits"))?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let d: Doc = read(p, k)?;
    if !canonical(&d) {
        return Err(Fail::new(422, &format!("the {} file is not laid out the way this program writes it, so a batch edit would rewrite all of it; nothing was changed", k.plural)));
    }
    let stale: bool = version != hash(d.text.as_bytes());
    let noun: &str = k.noun;
    let mut segs: Vec<Seg> = d.items.iter().map(|x| Seg { id: x.id.clone(), rec: x.rec.clone(), text: cut(&d.text, x.at, x.end).to_string() }).collect();
    let mut gone: Vec<Json> = Vec::new();
    let mut made: Vec<(String, Json)> = Vec::new();
    for (n, o) in ops.iter().enumerate() {
        let at_op = |f: Fail| Fail::new(f.status, &format!("edit {} of the batch: {}", n + 1, f.msg));
        match body::text(o, "op").map_err(at_op)? {
            "delete" => {
                let id: &str = body::text(o, "id").map_err(at_op)?;
                let at: usize = segs.iter().position(|x| x.id == id).ok_or_else(|| at_op(if stale { Fail::new(409, &format!("{noun} {id} was deleted on disk since you read it; reload the {}", k.plural)) } else { Fail::new(404, &format!("no {noun} has id {id}")) }))?;
                stale_check(&k, id, &segs[at].rec, stale, body::opt_text(o, "rev").map_err(at_op)?).map_err(at_op)?;
                let s: Seg = segs.remove(at);
                made.retain(|m| m.0 != s.id);
                gone.push(Json::obj().with("id", s.id.as_str().into()).with("index", Json::Int(at as i64)).with("text", record_text(&s.rec, "\n").as_str().into()));
            }
            "add" => {
                let parsed: Option<Json> = match o.get("raw") {
                    None => None,
                    Some(Json::Str(s)) => Some(json::parse_with(s, &BIG).map_err(|e| at_op(Fail::bad(&format!("raw is not a record: {e}"))))?),
                    Some(_) => return Err(at_op(Fail::bad("raw must be a text"))),
                };
                let rec: &Json = parsed.as_ref().or_else(|| o.get("record")).filter(|r| matches!(r, Json::Obj(_))).ok_or_else(|| at_op(Fail::bad("record must be an object")))?;
                let id: String = match rec.get("id") {
                    None => fresh_id(&d, &segs),
                    Some(Json::Str(s)) if !s.is_empty() => s.clone(),
                    Some(_) => return Err(at_op(Fail::bad("id must be a text"))),
                };
                custom_only(&k, &id).map_err(at_op)?;
                if segs.iter().any(|x| x.id == id) {
                    let why: &str = if stale { "was added on disk since you read it" } else { "exists already" };
                    return Err(at_op(Fail::new(409, &format!("{noun} {id} {why}"))));
                }
                let mut m: Vec<(String, Json)> = vec![("id".to_string(), id.as_str().into())];
                m.extend(rec.as_obj().unwrap_or(&[]).iter().filter(|e| e.0 != "id").cloned());
                let new: Json = Json::Obj(m);
                let s: Seg = Seg { id: id.clone(), text: entry(&d, &id, &new), rec: new.clone() };
                match o.get("index").and_then(Json::as_f64) {
                    Some(i) if i >= 0.0 && (i as usize) < segs.len() => segs.insert(i as usize, s),
                    _ => segs.push(s),
                }
                made.push((id, new));
            }
            _ => return Err(at_op(Fail::bad("a batch holds only add and delete edits"))),
        }
    }
    let out: String = rebuilt(&d, &segs.iter().map(|s| s.text.as_str()).collect::<Vec<&str>>());
    let changed: bool = out != d.text;
    let after: Doc = if changed {
        let check: Doc = load(out.clone(), k).map_err(|f| Fail::new(500, &format!("refused to save: the edit would break the file ({})", f.msg)))?;
        if check.items.len() != segs.len() {
            return Err(Fail::new(500, "refused to save: the edit would change the number of records wrongly"));
        }
        save(p, &k, &out)?;
        read(p, k)?
    } else {
        d
    };
    let mut added: Vec<Json> = Vec::new();
    for (id, new) in &made {
        let rec: Option<&Json> = after.items.iter().find(|x| &x.id == id).map(|x| &x.rec);
        if rec != Some(new) {
            return Err(Fail::new(500, &format!("{noun} {id} reads back different from what was saved")));
        }
        added.push(Json::obj().with("id", id.as_str().into()).with("rev", rev(new).into()));
    }
    Ok(Json::obj()
        .with("op", "batch".into())
        .with("version", hash(after.text.as_bytes()).into())
        .with("changed", changed.into())
        .with("reapplied", (stale && changed).into())
        .with("deleted", Json::Arr(gone))
        .with("added", Json::Arr(added)))
}

pub fn edit(p: &P, k: Kind, j: &Json) -> Hr<Json> {
    let op: &str = body::text(j, "op")?;
    if op == "batch" {
        return batch(p, k, j);
    }
    let version: &str = body::text(j, "version")?;
    let given: Option<&str> = body::opt_text(j, "rev")?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let d: Doc = read(p, k)?;
    let stale: bool = version != hash(d.text.as_bytes());
    let noun: &str = k.noun;
    let pos = |id: &str| d.items.iter().position(|x| x.id == id);
    let gone = |id: &str| {
        if stale {
            Fail::new(409, &format!("{noun} {id} was deleted on disk since you read it; reload the {}", k.plural))
        } else {
            Fail::new(404, &format!("no {noun} has id {id}"))
        }
    };
    let mut gone_at: Option<(usize, String)> = None;
    let (id, out, saved): (String, String, Option<Json>) = match op {
        "add" => {
            let parsed: Option<Json> = match j.get("raw") {
                None => None,
                Some(Json::Str(s)) => Some(json::parse_with(s, &BIG).map_err(|e| Fail::bad(&format!("raw is not a record: {e}")))?),
                Some(_) => return Err(Fail::bad("raw must be a text")),
            };
            let rec: &Json = parsed.as_ref().or_else(|| j.get("record")).filter(|r| matches!(r, Json::Obj(_))).ok_or_else(|| Fail::bad("record must be an object"))?;
            let given_id: Option<&Json> = if k.keyed { j.get("id") } else { rec.get("id") };
            let id: String = match given_id {
                None => new_id(&d),
                Some(Json::Str(s)) if !s.is_empty() => s.clone(),
                Some(_) => return Err(Fail::bad("id must be a text")),
            };
            custom_only(&k, &id)?;
            if pos(&id).is_some() {
                let why: &str = if stale { "was added on disk since you read it" } else { "exists already" };
                return Err(Fail::new(409, &format!("{noun} {id} {why}")));
            }
            let new: Json = if k.keyed {
                rec.clone()
            } else {
                let mut m: Vec<(String, Json)> = vec![("id".to_string(), id.as_str().into())];
                m.extend(rec.as_obj().unwrap_or(&[]).iter().filter(|e| e.0 != "id").cloned());
                Json::Obj(m)
            };
            let out: String = match j.get("index").and_then(Json::as_f64) {
                Some(n) if n >= 0.0 => inserted(&d, n as usize, &entry(&d, &id, &new)),
                _ => added(&d, &entry(&d, &id, &new)),
            };
            (id, out, Some(new))
        }
        "update" => {
            let id: &str = body::text(j, "id")?;
            custom_only(&k, id)?;
            let at: usize = pos(id).ok_or_else(|| gone(id))?;
            let cur: &Json = &d.items[at].rec;
            stale_check(&k, id, cur, stale, given)?;
            let set: &[(String, Json)] = match j.get("record") {
                None => &[],
                Some(Json::Obj(m)) => m,
                Some(_) => return Err(Fail::bad("record must be an object")),
            };
            let unset: Vec<&str> = match j.get("unset") {
                None => Vec::new(),
                Some(Json::Arr(a)) => a.iter().map(|x| x.as_str().ok_or_else(|| Fail::bad("unset must be a list of field names"))).collect::<Hr<Vec<&str>>>()?,
                Some(_) => return Err(Fail::bad("unset must be a list of field names")),
            };
            if !k.keyed && (set.iter().any(|(f, v)| f == "id" && v.as_str() != Some(id)) || unset.contains(&"id")) {
                return Err(Fail::bad("an update cannot change or remove id"));
            }
            let mut new: Json = cur.clone();
            for (f, v) in set {
                let w: Json = like(cur.get(f), v);
                new.put(f, w);
            }
            if let Json::Obj(m) = &mut new {
                m.retain(|(f, _)| !unset.contains(&f.as_str()));
            }
            let out: String = if new == *cur { d.text.clone() } else { replaced(&d, at, &entry(&d, id, &new)) };
            (id.to_string(), out, Some(new))
        }
        "delete" => {
            let id: &str = body::text(j, "id")?;
            custom_only(&k, id)?;
            let at: usize = pos(id).ok_or_else(|| gone(id))?;
            stale_check(&k, id, &d.items[at].rec, stale, given)?;
            gone_at = Some((at, record_text(&d.items[at].rec, "\n")));
            (id.to_string(), removed(&d, at), None)
        }
        _ => return Err(Fail::bad("op must be add, update or delete")),
    };
    let changed: bool = out != d.text;
    if changed {
        let check: Doc = load(out.clone(), k).map_err(|f| Fail::new(500, &format!("refused to save: the edit would break the file ({})", f.msg)))?;
        let want: usize = if op == "delete" { d.items.len() - 1 } else if op == "add" { d.items.len() + 1 } else { d.items.len() };
        if check.items.len() != want {
            return Err(Fail::new(500, "refused to save: the edit would change the number of records wrongly"));
        }
        save(p, &k, &out)?;
    }
    let after: Doc = if changed { read(p, k)? } else { d };
    let rec: Json = after.items.iter().find(|x| x.id == id).map(|x| x.rec.clone()).unwrap_or(Json::Null);
    if rec != saved.unwrap_or(Json::Null) {
        return Err(Fail::new(500, &format!("{noun} {id} reads back different from what was saved")));
    }
    let r: Json = if rec == Json::Null { Json::Null } else { rev(&rec).into() };
    let mut out: Json = Json::obj()
        .with("op", op.into())
        .with("id", id.as_str().into())
        .with("record", rec)
        .with("rev", r)
        .with("version", hash(after.text.as_bytes()).into())
        .with("changed", changed.into())
        .with("reapplied", (stale && changed).into());
    if let Some((at, t)) = gone_at {
        out.put("index", Json::Int(at as i64));
        out.put("text", t.as_str().into());
    }
    Ok(out)
}
