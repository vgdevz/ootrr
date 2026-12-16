use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};

type Row<'a> = (Option<&'a str>, &'a Json);

const ROWS: usize = 2;

struct Span {
    start: usize,
    val: usize,
    end: usize,
}

fn gap(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(|c| c.is_ascii_whitespace() || matches!(c, b',' | b':')) {
        i += 1;
    }
    i
}

fn end(b: &[u8], mut i: usize) -> usize {
    let (mut deep, mut quoted): (usize, bool) = (0, false);
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' if quoted => i += 1,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'{' | b'[' => deep += 1,
            b',' | b'}' | b']' if deep == 0 => return i,
            b'}' | b']' => deep -= 1,
            _ if deep == 0 && c.is_ascii_whitespace() => return i,
            _ => {}
        }
        i += 1;
        if deep == 0 && !quoted && matches!(c, b'"' | b'}' | b']') {
            return i;
        }
    }
    b.len()
}

fn spans(b: &[u8], at: usize, keyed: bool) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut i: usize = gap(b, at + 1);
    while b.get(i).is_some_and(|c| !matches!(c, b']' | b'}')) {
        let val: usize = if keyed { gap(b, end(b, i)) } else { i };
        let e: usize = end(b, val);
        out.push(Span { start: i, val, end: e });
        i = gap(b, e);
    }
    out
}

fn rows(j: &Json) -> Option<Vec<Row<'_>>> {
    match j {
        Json::Arr(a) => Some(a.iter().map(|v| (None, v)).collect()),
        Json::Obj(o) => Some(o.iter().map(|(k, v)| (Some(k.as_str()), v)).collect()),
        _ => None,
    }
}

fn value(text: &str, at: usize, old: &Json, new: &Json, depth: usize) -> Res<String> {
    let b: &[u8] = text.as_bytes();
    let stop: usize = end(b, at);
    if old == new {
        return Ok(text[at..stop].to_string());
    }
    let (Some(was), Some(now)): (Option<Vec<Row>>, Option<Vec<Row>>) = (rows(old), rows(new)) else {
        return Ok(new.to_string());
    };
    if depth == 0 || old.kind() != new.kind() {
        return Ok(new.to_string());
    }
    let keyed: bool = old.as_obj().is_some();
    let at_rows: Vec<Span> = spans(b, at, keyed);
    if at_rows.len() != was.len() {
        return Err(Error::Msg("the file's rows could not be found in its text".into()));
    }
    let before = |i: usize| &text[if i == 0 { at + 1 } else { at_rows[i - 1].end }..at_rows[i].start];
    let tail: &str = &text[at_rows.last().map_or(at + 1, |s| s.end)..stop - 1];
    let usual: String = match at_rows.len() {
        0 => format!("{tail}{}", tail.trim_start_matches(['\r', '\n'])),
        1 => before(0).to_string(),
        _ => before(1).to_string(),
    };
    let colon = |s: &Span| &text[end(b, s.start)..s.val];
    let named = |k: &str, c: &str, v: String| format!("{}{c}{v}", Json::from(k));
    let mut out: Vec<(&str, String)> = Vec::with_capacity(now.len());
    let (mut i, mut j): (usize, usize) = (0, 0);
    while i < was.len() || j < now.len() {
        if j == now.len() || (i < was.len() && was[i] != now[j] && was[i + 1..].contains(&now[j])) {
            i += 1;
        } else if i == was.len() || (was[i] != now[j] && now[j + 1..].contains(&was[i])) {
            let body: String = now[j].1.to_string();
            out.push((&usual, now[j].0.map_or(body.clone(), |k| named(k, at_rows.first().map_or(":", colon), body))));
            j += 1;
        } else {
            let s: &Span = &at_rows[i];
            let body: String = value(text, s.val, was[i].1, now[j].1, depth - 1)?;
            out.push((before(i), match now[j].0 {
                Some(k) if was[i].0 != Some(k) => named(k, colon(s), body),
                _ => format!("{}{body}", &text[s.start..s.val]),
            }));
            (i, j) = (i + 1, j + 1);
        }
    }
    let first: &str = if at_rows.is_empty() { &usual } else { before(0) };
    let mut full: String = text[at..at + 1].to_string();
    for (n, (lead, body)) in out.iter().enumerate() {
        if n == 0 {
            full.push_str(first);
        } else {
            full.push_str(if lead.contains(',') { "" } else { "," });
            full.push_str(lead);
        }
        full.push_str(body);
    }
    full.push_str(tail);
    full.push_str(&text[stop - 1..stop]);
    Ok(full)
}

pub fn patched(file: &str, new: &Json) -> Res<String> {
    let text: &str = file.trim_start_matches('\u{feff}');
    let old: Json = json::parse(text)?;
    let at: usize = gap(text.as_bytes(), 0);
    let out: String = format!("{}{}{}", &text[..at], value(text, at, &old, new, ROWS)?, &text[end(text.as_bytes(), at)..]);
    if json::parse(&out)? != *new {
        return Err(Error::Msg("the patched file does not read back as the edit".into()));
    }
    Ok(format!("{}{out}", &file[..file.len() - text.len()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDENTED: &str = "{\n \"format\": 1,\n \"retire\": [\"A\", \"B, C\"],\n \"locations\": [\n  {\"name\":\"A\"},\n  {\"name\":\"B, C\"}\n ],\n \"lost\": [{\"name\":\"D\"},{\"name\":\"E\"}],\n \"none\": []\n}\n";
    const FLUSH: &str = "{\r\n\"format\": 1,\r\n\"locations\": [\r\n{\"name\":\"A \\\"]\\\\\"},\r\n\r\n{\"name\": \"B\"},\r\n{\"name\":\"C\"}\r\n],\r\n\"lost\": [\r\n],\r\n\"kept\": {\r\n\"P\": \"1\",\r\n\"Q\":\"2\"\r\n}\r\n}\r\n";

    fn rows_of<'a>(doc: &'a mut Json, key: &str) -> &'a mut Vec<Json> {
        let Json::Obj(top) = doc else { panic!() };
        let Some((_, Json::Arr(a))) = top.iter_mut().find(|(k, _)| k == key) else { panic!() };
        a
    }

    fn after(text: &str, edit: impl Fn(&mut Json)) -> String {
        let mut doc: Json = json::parse(text).unwrap();
        edit(&mut doc);
        patched(text, &doc).unwrap()
    }

    fn row(n: &str) -> Json {
        Json::obj().with("name", n.into())
    }

    #[test]
    fn an_unchanged_file_keeps_every_byte() {
        for t in [INDENTED, FLUSH, "{}", " [1, 2 ,3]", "{\"a\":[\n1\n,2]}"] {
            assert_eq!(after(t, |_| {}), t);
        }
    }

    #[test]
    fn an_edited_row_is_the_only_change() {
        assert_eq!(after(INDENTED, |d| rows_of(d, "locations")[1] = row("Z")), INDENTED.replace("  {\"name\":\"B, C\"}", "  {\"name\":\"Z\"}"));
        assert_eq!(after(FLUSH, |d| rows_of(d, "locations")[2] = row("Z")), FLUSH.replace("{\"name\":\"C\"}", "{\"name\":\"Z\"}"));
        assert_eq!(after(FLUSH, |d| d.put("format", Json::Int(2))), FLUSH.replace("\"format\": 1", "\"format\": 2"));
    }

    #[test]
    fn a_byte_order_mark_stays_in_front() {
        assert_eq!(after("\u{feff}{\"a\":[1]}", |d| d.put("a", Json::Arr(vec![Json::Int(2)]))), "\u{feff}{\"a\":[2]}");
    }

    #[test]
    fn rows_come_and_go_in_the_layout_of_the_rest() {
        assert_eq!(after(INDENTED, |d| rows_of(d, "locations").push(row("Z"))), INDENTED.replace("\"B, C\"}\n", "\"B, C\"},\n  {\"name\":\"Z\"}\n"));
        assert_eq!(after(INDENTED, |d| rows_of(d, "locations").insert(0, row("Z"))), INDENTED.replace("  {\"name\":\"A\"}", "  {\"name\":\"Z\"},\n  {\"name\":\"A\"}"));
        assert_eq!(after(INDENTED, |d| drop(rows_of(d, "locations").remove(0))), INDENTED.replace("  {\"name\":\"A\"},\n", ""));
        assert_eq!(after(INDENTED, |d| drop(rows_of(d, "locations").pop())), INDENTED.replace(",\n  {\"name\":\"B, C\"}", ""));
        assert_eq!(after(INDENTED, |d| rows_of(d, "retire").push("F".into())), INDENTED.replace("\"B, C\"],", "\"B, C\", \"F\"],"));
        assert_eq!(after(INDENTED, |d| drop(rows_of(d, "retire").remove(0))), INDENTED.replace("\"A\", ", ""));
        assert_eq!(after(INDENTED, |d| rows_of(d, "none").push("F".into())), INDENTED.replace("\"none\": []", "\"none\": [\"F\"]"));
        assert_eq!(after(FLUSH, |d| rows_of(d, "lost").push(row("Z"))), FLUSH.replace("\"lost\": [\r\n]", "\"lost\": [\r\n{\"name\":\"Z\"}\r\n]"));
        assert_eq!(after(FLUSH, |d| rows_of(d, "locations").clear()), format!("{}{}", &FLUSH[..FLUSH.find("\r\n{\"name\"").unwrap()], &FLUSH[FLUSH.find("\r\n],").unwrap()..]));
    }

    #[test]
    fn a_keyed_row_can_change_its_value_its_key_or_be_new() {
        let kept = |d: &mut Json, v: Json| d.put("kept", v);
        let two = |p: &str, v: &str, q: &str| Json::obj().with(p, v.into()).with(q, "2".into());
        assert_eq!(after(FLUSH, |d| kept(d, two("P", "9", "Q"))), FLUSH.replace("\"P\": \"1\"", "\"P\": \"9\""));
        assert_eq!(after("{\"k\": {\"\\u0041\" : 1, \"B\":2}}", |d| d.put("k", Json::obj().with("A", Json::Int(3)).with("B", Json::Int(2)))), "{\"k\": {\"\\u0041\" : 3, \"B\":2}}");
        assert_eq!(after(FLUSH, |d| kept(d, two("P", "1", "R"))), FLUSH.replace("\"Q\":", "\"R\":"));
        assert_eq!(after(FLUSH, |d| kept(d, two("P", "1", "Q").with("S", "3".into()))), FLUSH.replace("\"Q\":\"2\"", "\"Q\":\"2\",\r\n\"S\": \"3\""));
        assert_eq!(after(FLUSH, |d| d.put("more", Json::Arr(vec!["x".into()]))), FLUSH.replace("\"2\"\r\n}\r\n}", "\"2\"\r\n},\r\n\"more\": [\"x\"]\r\n}"));
    }
}
