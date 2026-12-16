use super::check::list_item_ok;
use super::codec::{Rd, b32_decode, b32_encode, put_varint, unzig, zig};
use super::model::{Kind, Schema, Setting, Value};
use super::state::Vals;
use crate::error::{Error, Res};
use crate::murmur::murmur3_32;

pub const PREFIX: &str = "OOTRR";
pub const STRING_VERSION: u32 = 1;

fn tag(body: &[u8]) -> [u8; 2] {
    let h: u32 = murmur3_32(body, 0x4F4F_5452);
    ((h ^ (h >> 16)) as u16).to_be_bytes()
}

fn wrap(mut body: Vec<u8>) -> String {
    let t: [u8; 2] = tag(&body);
    body.extend_from_slice(&t);
    format!("{PREFIX}{STRING_VERSION}-{}", b32_encode(&body))
}

fn split_prefix(t: &str) -> Res<(u32, &str)> {
    let head: &str = t.get(..PREFIX.len()).unwrap_or("");
    if !head.eq_ignore_ascii_case(PREFIX) {
        return Err(Error::Format("settings string must start with OOTRR and a version"));
    }
    let rest: &str = &t[PREFIX.len()..];
    let end: usize = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    if end == 0 || !rest[end..].starts_with('-') {
        return Err(Error::Format("settings string has no version number"));
    }
    let v: u32 = rest[..end]
        .parse()
        .map_err(|_| Error::Format("settings string version is not a number"))?;
    Ok((v, &rest[end + 1..]))
}

impl Schema {
    fn enc(&self, s: &Setting, x: &Value) -> Res<Vec<u8>> {
        let mut p: Vec<u8> = Vec::new();
        match (s.kind, x) {
            (Kind::Toggle, Value::Bool(b)) => p.push(*b as u8),
            (Kind::Choice, Value::Str(c)) => {
                let i: usize = s.choice_wire(c).ok_or(Error::Format("choice vanished during encoding"))?;
                put_varint(&mut p, i as u64);
            }
            (Kind::Number, Value::Int(n)) => put_varint(&mut p, zig(*n)),
            (Kind::Multi, Value::Set(xs)) if s.ticked => {
                let mut off: Vec<usize> = s.choices.iter().enumerate().filter(|(_, c)| !xs.contains(&c.id)).map(|(i, c)| c.wire.unwrap_or(i)).collect();
                off.sort();
                put_varint(&mut p, off.len() as u64);
                for i in off {
                    put_varint(&mut p, i as u64);
                }
            }
            (Kind::Multi, Value::Set(xs)) => {
                put_varint(&mut p, xs.len() as u64);
                for c in xs {
                    let i: usize = s.choice_wire(c).ok_or(Error::Format("choice vanished during encoding"))?;
                    put_varint(&mut p, i as u64);
                }
            }
            (Kind::List, Value::Set(xs)) => {
                put_varint(&mut p, xs.len() as u64);
                for c in xs {
                    put_varint(&mut p, c.len() as u64);
                    p.extend_from_slice(c.as_bytes());
                }
            }
            _ => return Err(Error::Format("value does not match its setting kind")),
        }
        Ok(p)
    }

    pub fn encode(&self, v: &Vals) -> Res<String> {
        let mut n: Vals = v.clone();
        self.normalize(&mut n);
        self.validate(&n)?;
        let mut order: Vec<&Setting> = self.settings.iter().collect();
        order.sort_by_key(|s| s.num);
        let mut body: Vec<u8> = Vec::new();
        for s in order {
            let x: &Value = n.get(&s.id).ok_or(Error::Format("setting vanished during encoding"))?;
            // A legacy setting always reads as its default (normalize), so it is never written.
            if s.legacy || x == s.wire_value() || !self.enabled(s, &n) {
                continue;
            }
            let p: Vec<u8> = self.enc(s, x)?;
            put_varint(&mut body, s.num as u64);
            put_varint(&mut body, p.len() as u64);
            body.extend_from_slice(&p);
        }
        Ok(wrap(body))
    }

    fn dec(&self, s: &Setting, p: &[u8], w: &mut Vec<String>) -> Res<Option<Value>> {
        let mut r: Rd = Rd::new(p);
        let out: Option<Value> = match s.kind {
            Kind::Toggle => {
                let b: u8 = r.take(1)?[0];
                if b > 1 {
                    return Err(Error::Format("toggle byte is not 0 or 1"));
                }
                Some(Value::Bool(b == 1))
            }
            Kind::Choice => {
                let i: u64 = r.varint()?;
                match u32::try_from(i).ok().and_then(|c| s.choice_by_wire(c)) {
                    Some(c) => Some(Value::Str(c.id.clone())),
                    None => {
                        w.push(format!("setting {} has an unknown choice {i}, default used", s.id));
                        None
                    }
                }
            }
            Kind::Number => {
                let n: i64 = unzig(r.varint()?);
                if n < s.min || n > s.max {
                    w.push(format!("setting {} value {n} is out of range, default used", s.id));
                    None
                } else {
                    Some(Value::Int(n))
                }
            }
            Kind::Multi => {
                let c: u64 = r.varint()?;
                if c > r.left() as u64 {
                    return Err(Error::Format("multi-select count exceeds its data"));
                }
                let mut xs: Vec<String> = Vec::new();
                for _ in 0..c {
                    let i: u64 = r.varint()?;
                    match u32::try_from(i).ok().and_then(|code| s.choice_by_wire(code)) {
                        Some(c) => xs.push(c.id.clone()),
                        None => w.push(format!("setting {} has an unknown choice {i}, skipped", s.id)),
                    }
                }
                if s.ticked {
                    let all: Vec<String> = s.choices.iter().map(|c| c.id.clone()).collect();
                    xs = all.into_iter().filter(|c| !xs.contains(c)).collect();
                }
                Some(Value::Set(xs))
            }
            Kind::List => {
                let c: u64 = r.varint()?;
                if c > r.left() as u64 || c > s.max_items as u64 {
                    return Err(Error::Format("list count is too large"));
                }
                let mut xs: Vec<String> = Vec::new();
                for _ in 0..c {
                    let l: u64 = r.varint()?;
                    if l > r.left() as u64 {
                        return Err(Error::Format("list entry exceeds its data"));
                    }
                    let b: &[u8] = r.take(l as usize)?;
                    let t: String = String::from_utf8(b.to_vec())
                        .map_err(|_| Error::Format("list entry is not valid text"))?;
                    if !list_item_ok(&t) {
                        return Err(Error::Format("list entry has characters that are not allowed"));
                    }
                    xs.push(t);
                }
                Some(Value::Set(xs))
            }
        };
        if !r.done() {
            return Err(Error::Format("a setting value has trailing bytes"));
        }
        Ok(out)
    }

    /// Whether `text` writes the setting numbers `nums`, in that order: which settings an older
    /// build wrote, before decode moves them to today's. None for text that is no settings string.
    pub fn writes(text: &str, nums: [u16; 2]) -> Option<[bool; 2]> {
        let (_, rest) = split_prefix(text.trim()).ok()?;
        let all: Vec<u8> = b32_decode(rest).ok()?;
        let mut r: Rd = Rd::new(&all[..all.len().checked_sub(2)?]);
        let mut out: [bool; 2] = [false; 2];
        while !r.done() {
            let num: u64 = r.varint().ok()?;
            let len: u64 = r.varint().ok()?;
            let p: &[u8] = r.take(usize::try_from(len).ok().filter(|l| *l <= r.left())?).ok()?;
            for (o, n) in out.iter_mut().zip(nums) {
                *o |= num == u64::from(n) && p == [1];
            }
        }
        Some(out)
    }

    pub fn decode(&self, text: &str) -> Res<(Vals, Vec<String>)> {
        let (ver, rest) = split_prefix(text.trim())?;
        if ver != STRING_VERSION {
            return Err(Error::Msg(format!(
                "settings string version {ver} is not supported, this build reads version {STRING_VERSION}"
            )));
        }
        let all: Vec<u8> = b32_decode(rest)?;
        if all.len() < 2 {
            return Err(Error::Format("settings string is too short"));
        }
        let (body, ck) = all.split_at(all.len() - 2);
        if tag(body) != ck {
            return Err(Error::Format("settings string checksum mismatch, it was mistyped or damaged"));
        }
        let mut v: Vals = self.wire_defaults();
        let mut w: Vec<String> = Vec::new();
        let mut r: Rd = Rd::new(body);
        let mut last: Option<u64> = None;
        let mut chosen: bool = false;
        let mut trade: Option<bool> = None;
        let mut skulls: Option<u64> = None;
        let mut skulls_set: bool = false;
        let mut mix: Option<crate::enemy_rando::swap_mix::Mix> = None;
        while !r.done() {
            let num: u64 = r.varint()?;
            let len: u64 = r.varint()?;
            if num > u16::MAX as u64 || len > r.left() as u64 {
                return Err(Error::Format("settings string entry is malformed"));
            }
            let p: &[u8] = r.take(len as usize)?;
            if last.is_some_and(|l| num <= l) {
                return Err(Error::Format("settings string entries are out of order or repeated"));
            }
            last = Some(num);
            match self.by_num(num as u16) {
                None if num as u16 == crate::open_world::trade_shuffle::OLD.0 => trade = Some(p == [1]),
                None if num as u16 == crate::slice::skulls::OLD.0 => skulls = Some(Rd::new(p).varint()?),
                None if num as u16 == crate::enemy_rando::swap_mix::OLD.0 => mix = crate::enemy_rando::swap_mix::old_index(Rd::new(p).varint()?),
                None => match super::list::retired_num(num as u16) {
                    Some(id) => w.push(format!("setting number {num} ({id}) was removed, its value is ignored")),
                    None => w.push(format!("unknown setting number {num} ignored")),
                },
                Some(s) => {
                    chosen |= s.id == crate::door_gate::SETTING;
                    skulls_set |= s.id == crate::slice::skulls::SETTING;
                    if let Some(x) = self.dec(s, p, &mut w)? {
                        v.insert(s.id.clone(), x);
                    }
                }
            }
        }
        crate::door_gate::legacy(&mut v, chosen);
        crate::open_world::trade_shuffle::merge_old(&mut v, trade, &mut w);
        crate::slice::skulls::merge_old(&mut v, skulls, skulls_set);
        crate::enemy_rando::swap_mix::merge_old(&mut v, mix, &mut w);
        self.normalize(&mut v);
        self.validate(&v)?;
        Ok((v, w))
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::Group;
    use super::*;
    use crate::rng::Rng;

    fn sch() -> Schema {
        Schema {
            version: 1,
            groups: vec![Group { id: "g".into(), label: "G".into(), tip: "t".into() }],
            settings: vec![
                Setting::choice(1, "mode", "g", "Mode", "off").tip("t").opts(&[("off", "Off"), ("stones", "Stones"), ("both", "Both")]),
                Setting::number(2, "stones", "g", "Stones", 3, -5, 300).tip("t").when("mode", "stones"),
                Setting::toggle(3, "hunt", "g", "Hunt", false).tip("t"),
                Setting::number(4, "count", "g", "Count", 30, 1, 999).tip("t").when_on("hunt"),
                Setting::multi(6, "items", "g", "Items").tip("t").opts(&[("b", "B"), ("a", "A"), ("c", "C")]),
                Setting::list(200, "skip", "g", "Skip", 3).tip("t"),
            ],
        }
    }

    fn entry(body: &mut Vec<u8>, num: u64, p: &[u8]) {
        put_varint(body, num);
        put_varint(body, p.len() as u64);
        body.extend_from_slice(p);
    }

    fn vals(s: &Schema, edits: &[(&str, Value)]) -> Vals {
        let mut v: Vals = s.defaults();
        for (k, x) in edits {
            v.insert(k.to_string(), x.clone());
        }
        s.normalize(&mut v);
        v
    }

    #[test]
    fn defaults_make_a_short_string() {
        let s: Schema = sch();
        let t: String = s.encode(&s.defaults()).unwrap();
        assert!(t.starts_with("OOTRR1-"));
        assert!(t.len() < 16, "{t}");
        assert_eq!(s.decode(&t).unwrap().0, vals(&s, &[]));
    }

    #[test]
    fn round_trip_every_kind() {
        let s: Schema = sch();
        let cases: Vec<Vals> = vec![
            vals(&s, &[("mode", Value::s("both"))]),
            vals(&s, &[("mode", Value::s("stones")), ("stones", Value::Int(-5))]),
            vals(&s, &[("mode", Value::s("stones")), ("stones", Value::Int(300))]),
            vals(&s, &[("hunt", Value::Bool(true)), ("count", Value::Int(999))]),
            vals(&s, &[("items", Value::set(&["a", "c"]))]),
            vals(&s, &[("skip", Value::set(&["Deku Tree Compass Chest", "Zora's Domain"]))]),
            vals(&s, &[
                ("mode", Value::s("stones")),
                ("stones", Value::Int(1)),
                ("hunt", Value::Bool(true)),
                ("items", Value::set(&["b", "a", "c"])),
                ("skip", Value::set(&["x"])),
            ]),
        ];
        for v in cases {
            let t: String = s.encode(&v).unwrap();
            let (back, w) = s.decode(&t).unwrap();
            assert_eq!(back, v, "{t}");
            assert!(w.is_empty());
            assert_eq!(s.encode(&back).unwrap(), t);
        }
    }

    #[test]
    fn encoding_is_deterministic_and_canonical() {
        let s: Schema = sch();
        let a: Vals = vals(&s, &[("items", Value::set(&["c", "a"])), ("mode", Value::s("both"))]);
        let mut b: Vals = s.defaults();
        b.insert("mode".into(), Value::s("both"));
        b.insert("stones".into(), Value::Int(2));
        b.insert("count".into(), Value::Int(77));
        b.insert("items".into(), Value::set(&["a", "c", "a"]));
        assert_eq!(s.encode(&a).unwrap(), s.encode(&b).unwrap());
        for _ in 0..3 {
            assert_eq!(s.encode(&a).unwrap(), s.encode(&a).unwrap());
        }
    }

    #[test]
    fn decoder_is_forgiving_about_case_and_spacing() {
        let s: Schema = sch();
        let v: Vals = vals(&s, &[("mode", Value::s("both"))]);
        let t: String = s.encode(&v).unwrap();
        let spaced: String = format!("  {}  ", t.to_lowercase().replace("-", "-\n "));
        assert_eq!(s.decode(&spaced).unwrap().0, v);
    }

    #[test]
    fn retired_numbers_are_never_reused() {
        for (n, id) in super::super::list::RETIRED {
            assert!(crate::settings::schema().settings.iter().all(|s| s.num != n && s.id != id), "setting number {n} ({id}) is retired");
        }
    }

    #[test]
    fn unknown_settings_and_choices_warn_instead_of_failing() {
        let s: Schema = sch();
        let mut body: Vec<u8> = Vec::new();
        entry(&mut body, 1, &[2]);
        entry(&mut body, 5, &[1, 2, 3]);
        entry(&mut body, 6, &[3, 0, 9, 2]);
        entry(&mut body, 99, &[7, 7, 7]);
        let (v, w) = s.decode(&wrap(body)).unwrap();
        assert_eq!(v["mode"], Value::s("both"));
        assert_eq!(v["items"], Value::set(&["b", "c"]));
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w.iter().any(|m| m.contains("unknown setting number 5")));
        assert!(w.iter().any(|m| m.contains("unknown setting number 99")));
        assert!(w.iter().any(|m| m.contains("unknown choice 9")));
    }

    #[test]
    fn unknown_choice_index_for_a_single_choice_falls_back_to_default() {
        let s: Schema = sch();
        let mut body: Vec<u8> = Vec::new();
        entry(&mut body, 1, &[40]);
        let (v, w) = s.decode(&wrap(body)).unwrap();
        assert_eq!(v["mode"], Value::s("off"));
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn out_of_range_number_falls_back_with_a_warning() {
        let s: Schema = sch();
        let mut body: Vec<u8> = Vec::new();
        entry(&mut body, 1, &[1]);
        let mut p: Vec<u8> = Vec::new();
        put_varint(&mut p, zig(5000));
        entry(&mut body, 2, &p);
        let (v, w) = s.decode(&wrap(body)).unwrap();
        assert_eq!(v["stones"], Value::Int(3));
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn stale_values_of_disabled_settings_are_dropped() {
        let s: Schema = sch();
        let mut body: Vec<u8> = Vec::new();
        let mut p: Vec<u8> = Vec::new();
        put_varint(&mut p, zig(2));
        entry(&mut body, 2, &p);
        let (v, _) = s.decode(&wrap(body)).unwrap();
        assert_eq!(v["stones"], Value::Int(3));
    }

    #[test]
    fn bad_prefix_and_versions_are_rejected() {
        let s: Schema = sch();
        let good: String = s.encode(&s.defaults()).unwrap();
        let body: &str = good.split_once('-').unwrap().1;
        for t in ["", "OOTRR", "OOTRR1", "OOTRR1-", "XOTRR1-AAAA", "OOTRR-AAAA", "OOTRRx-AAAA", "OOTRR2-AAAA", "OOTRR0-AAAA", "OOTRR99999999999-AAAA"] {
            assert!(s.decode(t).is_err(), "accepted {t:?}");
        }
        let future: String = format!("OOTRR2-{body}");
        let e: String = s.decode(&future).unwrap_err().to_string();
        assert!(e.contains("version 2"), "{e}");
        assert!(s.decode(&format!("ootrr1-{body}")).is_ok());
    }

    #[test]
    fn damage_is_detected() {
        let s: Schema = sch();
        let v: Vals = vals(&s, &[("mode", Value::s("stones")), ("stones", Value::Int(2)), ("items", Value::set(&["a"]))]);
        let t: String = s.encode(&v).unwrap();
        let (head, body) = t.split_at(7);
        let alpha: &[char] = &['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'];
        for i in 0..body.len() {
            for a in alpha {
                let mut c: Vec<char> = body.chars().collect();
                if c[i] == *a {
                    continue;
                }
                c[i] = *a;
                let m: String = format!("{head}{}", c.iter().collect::<String>());
                assert!(s.decode(&m).is_err(), "mutation at {i} to {a} was accepted");
            }
        }
        for n in 0..body.len() {
            assert!(s.decode(&format!("{head}{}", &body[..n])).is_err(), "prefix {n} accepted");
        }
    }

    #[test]
    fn malformed_bodies_are_errors_not_panics() {
        let s: Schema = sch();
        let raw: Vec<Vec<u8>> = vec![vec![1], vec![1, 5, 0], vec![1, 1], vec![255; 11]];
        for b in raw {
            assert!(s.decode(&wrap(b.clone())).is_err(), "accepted raw body {b:?}");
        }
        let entries: Vec<Vec<(u64, Vec<u8>)>> = vec![
            vec![(3, vec![7])],
            vec![(3, vec![1, 1])],
            vec![(3, vec![])],
            vec![(1, vec![1, 1])],
            vec![(6, vec![200, 1])],
            vec![(6, vec![3])],
            vec![(6, vec![1])],
            vec![(200, vec![100])],
            vec![(200, vec![1, 9, 1])],
            vec![(200, vec![1, 2, 0xFF, 0xFE])],
            vec![(200, vec![1, 1, b'"'])],
            vec![(200, vec![1, 0])],
            vec![(200, vec![1, 1, b'a', 0])],
            vec![(2, vec![0]), (1, vec![0])],
            vec![(1, vec![0]), (1, vec![0])],
            vec![(70000, vec![0])],
        ];
        for es in entries {
            let mut body: Vec<u8> = Vec::new();
            for (n, p) in &es {
                entry(&mut body, *n, p);
            }
            assert!(s.decode(&wrap(body)).is_err(), "accepted entries {es:?}");
        }
    }

    #[test]
    fn random_bodies_never_panic() {
        let s: Schema = sch();
        let mut r: Rng = Rng::from_seed(5);
        for _ in 0..3000 {
            let n: usize = r.below(24) as usize;
            let b: Vec<u8> = (0..n).map(|_| (r.next_u64() % 8) as u8).collect();
            let _ = s.decode(&wrap(b));
        }
        for _ in 0..3000 {
            let n: usize = r.below(24) as usize;
            let b: Vec<u8> = (0..n).map(|_| r.next_u64() as u8).collect();
            let _ = s.decode(&wrap(b));
        }
    }

    #[test]
    fn an_old_string_with_the_retired_gear_deals_setting_still_imports() {
        let real: &Schema = crate::settings::schema();
        assert!(real.by_num(63).is_none() && real.get("shop_deal_gear").is_none());
        let mut v: Vals = real.defaults();
        v.insert("shuffle_shops".to_string(), Value::s("deals_2"));
        real.normalize(&mut v);
        let t: String = real.encode(&v).unwrap();
        let (_, rest) = split_prefix(&t).unwrap();
        let all: Vec<u8> = b32_decode(rest).unwrap();
        let mut r: Rd = Rd::new(&all[..all.len() - 2]);
        let mut es: Vec<(u64, Vec<u8>)> = vec![(63, vec![1])];
        while !r.done() {
            let num: u64 = r.varint().unwrap();
            let len: u64 = r.varint().unwrap();
            es.push((num, r.take(len as usize).unwrap().to_vec()));
        }
        es.sort();
        let mut body: Vec<u8> = Vec::new();
        for (num, p) in &es {
            entry(&mut body, *num, p);
        }
        let (got, w) = real.decode(&wrap(body)).unwrap();
        assert_eq!(got, v);
        assert_eq!(w, vec!["setting number 63 (shop_deal_gear) was removed, its value is ignored".to_string()]);
        let j: crate::json::Json = crate::json::parse("{\"shuffle_shops\": \"deals_2\", \"shop_deal_gear\": true}").unwrap();
        let l: crate::settings::Loaded = crate::settings::Settings::from_json(&j).unwrap();
        assert_eq!(l.settings.get("shuffle_shops"), Some(&Value::s("deals_2")));
        assert_eq!(l.warnings, vec!["setting shop_deal_gear was removed, its value is ignored".to_string()]);
    }

    /// Setting 53 gave each trade hand in one extra item and left the trade items in their chain.
    /// A string or file that turned it on now shuffles the trade items, as 171 always did.
    #[test]
    fn the_old_trade_checks_turn_the_trade_shuffle_on_and_old_seeds_are_refused() {
        use crate::open_world::trade_shuffle::{refuse_old, MERGED, NUM, OLD, SETTING};
        let real: &Schema = crate::settings::schema();
        assert!(real.by_num(OLD.0).is_none() && real.get(OLD.1).is_none());
        assert_eq!(real.by_num(NUM).map(|s| s.id.as_str()), Some(SETTING));
        // A string with the NPC rewards on, which both settings need, plus `nums`.
        let mut v: Vals = real.wire_defaults();
        v.insert("shuffle_rewards".to_string(), Value::s("supported"));
        let base: String = real.encode(&v).unwrap();
        let string = |nums: &[u16]| -> String {
            let (_, rest) = split_prefix(&base).unwrap();
            let all: Vec<u8> = b32_decode(rest).unwrap();
            let mut r: Rd = Rd::new(&all[..all.len() - 2]);
            let mut es: Vec<(u64, Vec<u8>)> = nums.iter().map(|n| (u64::from(*n), vec![1])).collect();
            while !r.done() {
                let num: u64 = r.varint().unwrap();
                let len: u64 = r.varint().unwrap();
                es.push((num, r.take(len as usize).unwrap().to_vec()));
            }
            es.sort();
            let mut body: Vec<u8> = Vec::new();
            for (num, p) in &es {
                entry(&mut body, *num, p);
            }
            wrap(body)
        };
        // The old checks alone, the old shuffle, today's setting, neither: the value and whether
        // the import says it changed, then whether a seed made with the string still builds.
        for (nums, on, said, builds) in [(&[OLD.0][..], true, true, false), (&[OLD.0, NUM], true, false, true), (&[NUM], true, false, true), (&[], false, false, true)] {
            let t: String = string(nums);
            let (v, w) = real.decode(&t).unwrap();
            assert_eq!(v.get(SETTING), Some(&Value::Bool(on)), "{nums:?}");
            assert_eq!(w.iter().any(|x| x == MERGED), said, "{nums:?}: {w:?}");
            assert_eq!(w.len(), usize::from(said), "{nums:?}: {w:?}");
            assert_eq!(refuse_old(&t).is_ok(), builds, "{nums:?}");
            // Written again, the string only carries today's setting.
            let again: String = real.encode(&v).unwrap();
            assert_eq!(Schema::writes(&again, [OLD.0, NUM]), Some([false, on]), "{nums:?}");
        }
        assert!(refuse_old("pinned").is_ok(), "text that is no settings string is judged elsewhere");
        for (old, new, on) in [("true", "false", true), ("true", "true", true), ("false", "true", false), ("false", "false", false)] {
            let j: crate::json::Json = crate::json::parse(&format!("{{\"shuffle_rewards\": \"supported\", \"{}\": {old}, \"{SETTING}\": {new}}}", OLD.1)).unwrap();
            let l: crate::settings::Loaded = crate::settings::Settings::from_json(&j).unwrap();
            assert_eq!(l.settings.get(SETTING), Some(&Value::Bool(on)), "{old} {new}");
            assert_eq!(l.warnings, if old == "true" && new == "false" { vec![MERGED.to_string()] } else { vec![] }, "{old} {new}");
        }
    }

    #[test]
    fn an_old_string_with_the_zora_ambush_or_the_bean_pitch_still_imports() {
        use crate::difficulty::{BEAN_PITCH, BEAN_PITCH_NUM, ZORA_AMBUSH, ZORA_AMBUSH_NUM};
        let real: &Schema = crate::settings::schema();
        for (n, id) in [(ZORA_AMBUSH_NUM, ZORA_AMBUSH), (BEAN_PITCH_NUM, BEAN_PITCH)] {
            assert!(real.by_num(n).is_none() && real.get(id).is_none());
            assert_eq!(super::super::list::retired_num(n), Some(id));
        }
        let v: Vals = real.defaults();
        let t: String = real.encode(&v).unwrap();
        let (_, rest) = split_prefix(&t).unwrap();
        let all: Vec<u8> = b32_decode(rest).unwrap();
        let mut r: Rd = Rd::new(&all[..all.len() - 2]);
        let mut es: Vec<(u64, Vec<u8>)> = vec![(u64::from(ZORA_AMBUSH_NUM), vec![1]), (u64::from(BEAN_PITCH_NUM), vec![1])];
        while !r.done() {
            let num: u64 = r.varint().unwrap();
            let len: u64 = r.varint().unwrap();
            es.push((num, r.take(len as usize).unwrap().to_vec()));
        }
        es.sort();
        let mut body: Vec<u8> = Vec::new();
        for (num, p) in &es {
            entry(&mut body, *num, p);
        }
        let (got, w) = real.decode(&wrap(body)).unwrap();
        assert_eq!(got, v);
        assert_eq!(w, vec![format!("setting number {ZORA_AMBUSH_NUM} ({ZORA_AMBUSH}) was removed, its value is ignored"), format!("setting number {BEAN_PITCH_NUM} ({BEAN_PITCH}) was removed, its value is ignored")]);
        let j: crate::json::Json = crate::json::parse("{\"zora_ambush\": true, \"bean_pitch\": true}").unwrap();
        let l: crate::settings::Loaded = crate::settings::Settings::from_json(&j).unwrap();
        assert_eq!(l.settings.encode().unwrap(), crate::settings::Settings::default().encode().unwrap());
        assert_eq!(l.warnings.len(), 2);
        assert!(l.warnings.iter().all(|x| x.ends_with("was removed, its value is ignored")));
    }

    #[test]
    fn an_old_string_with_the_enemy_sizes_settings_still_imports() {
        use crate::difficulty::{SIZES, SIZES_HEALTH, SIZES_HEALTH_NUM, SIZES_NUM};
        let real: &Schema = crate::settings::schema();
        let v: Vals = real.defaults();
        let t: String = real.encode(&v).unwrap();
        let (_, rest) = split_prefix(&t).unwrap();
        let all: Vec<u8> = b32_decode(rest).unwrap();
        let mut r: Rd = Rd::new(&all[..all.len() - 2]);
        let mut es: Vec<(u64, Vec<u8>)> = vec![(u64::from(SIZES_NUM), vec![2]), (u64::from(SIZES_HEALTH_NUM), vec![1])];
        while !r.done() {
            let num: u64 = r.varint().unwrap();
            let len: u64 = r.varint().unwrap();
            es.push((num, r.take(len as usize).unwrap().to_vec()));
        }
        es.sort();
        let mut body: Vec<u8> = Vec::new();
        for (num, p) in &es {
            entry(&mut body, *num, p);
        }
        let (got, w) = real.decode(&wrap(body)).unwrap();
        assert_eq!(got, v);
        assert_eq!(w, vec![format!("setting number {SIZES_NUM} ({SIZES}) was removed, its value is ignored"), format!("setting number {SIZES_HEALTH_NUM} ({SIZES_HEALTH}) was removed, its value is ignored")]);
    }

    const ADULT_CLOSED: &str = "OOTRR1-AIAQCJQBAETQCAJTAEAU4AICNEAQBBYBAEACMTI";
    const ADULT_OPEN: &str = "OOTRR1-AIAQCAYBAATACAJHAEATGAIBJYAQE2IBACDQCAIAQMIQ";

    fn aged(age: &str, f: &str) -> crate::settings::Settings {
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set("starting_age", Value::s(age)).unwrap();
        s.set("open_forest", Value::s(f)).unwrap();
        s.finish().unwrap()
    }

    #[test]
    fn the_default_string_is_unchanged() {
        let t: String = crate::settings::Settings::default().encode().unwrap();
        assert_eq!(t, "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B");
    }

    #[test]
    fn child_and_random_strings_with_either_forest_are_unchanged() {
        let want: [(&str, &str, &str); 4] = [
            ("child", "closed", "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B"),
            ("child", "open", "OOTRR1-AMAQAJQBAETQCAJTAEAU4AICNEAQBBYBAEAPUAIBABK4Y"),
            ("random", "closed", "OOTRR1-AIAQEJQBAETQCAJTAEAU4AICNEAQBBYBAEAPUAIBAAQ3U"),
            ("random", "open", "OOTRR1-AIAQEAYBAATACAJHAEATGAIBJYAQE2IBACDQCAIA7IAQCAAO2Q"),
        ];
        for (age, f, t) in want {
            assert_eq!(aged(age, f).encode().unwrap(), t, "{age} {f}");
        }
    }

    #[test]
    fn old_adult_strings_decode_to_an_open_forest_without_a_warning() {
        for t in [ADULT_CLOSED, ADULT_OPEN] {
            let l: crate::settings::Loaded = crate::settings::Settings::decode(t).unwrap();
            assert!(l.warnings.is_empty(), "{t}: {:?}", l.warnings);
            assert_eq!(l.settings.get("starting_age"), Some(&Value::s("adult")), "{t}");
            assert_eq!(l.settings.get("open_forest"), Some(&Value::s("open")), "{t}");
        }
    }

    #[test]
    fn adult_with_an_open_forest_encodes_to_the_adult_closed_string() {
        let want: &str = "OOTRR1-AIAQCJQBAETQCAJTAEAU4AICNEAQBBYBAEAPUAIBACNAO";
        assert_eq!(aged("adult", "open").encode().unwrap(), want);
        assert_eq!(aged("adult", "closed").encode().unwrap(), want);
    }

    fn boxes(ids: &[&str]) -> Schema {
        let mut s: Schema = sch();
        let all: Vec<(&str, &str)> = ids.iter().map(|i| (*i, *i)).collect();
        s.settings.push(Setting::multi(7, "places", "g", "Places").tip("t").opts(&all).all_ticked());
        s
    }

    #[test]
    fn a_ticked_multi_with_every_box_ticked_writes_nothing() {
        let s: Schema = boxes(&["a", "b", "c"]);
        assert_eq!(s.defaults().get("places"), Some(&Value::set(&["a", "b", "c"])));
        assert_eq!(s.encode(&s.defaults()).unwrap(), sch().encode(&sch().defaults()).unwrap());
        let t: String = s.encode(&s.defaults()).unwrap();
        assert_eq!(s.decode(&t).unwrap().0, s.defaults());
    }

    #[test]
    fn unticked_boxes_round_trip_and_a_missing_entry_reads_all_ticked() {
        let s: Schema = boxes(&["a", "b", "c"]);
        for on in [&["a", "c"][..], &["b"], &[]] {
            let v: Vals = vals(&s, &[("places", Value::set(on))]);
            let t: String = s.encode(&v).unwrap();
            let (back, w): (Vals, Vec<String>) = s.decode(&t).unwrap();
            assert_eq!(back, v, "{on:?}");
            assert!(w.is_empty());
            assert_eq!(s.encode(&back).unwrap(), t);
        }
        let none: String = s.encode(&vals(&s, &[("places", Value::set(&[]))])).unwrap();
        assert_ne!(none, s.encode(&s.defaults()).unwrap());
        assert_eq!(s.decode(&none).unwrap().0.get("places"), Some(&Value::set(&[])));
        assert_eq!(s.decode(&sch().encode(&sch().defaults()).unwrap()).unwrap().0.get("places"), Some(&Value::set(&["a", "b", "c"])));
    }

    #[test]
    fn a_box_added_later_reads_ticked_in_an_old_string() {
        let old: Schema = boxes(&["a", "b", "c"]);
        let new: Schema = boxes(&["a", "b", "c", "d"]);
        let t: String = old.encode(&vals(&old, &[("places", Value::set(&["a"]))])).unwrap();
        assert_eq!(new.decode(&t).unwrap().0.get("places"), Some(&Value::set(&["a", "d"])));
        let none: String = old.encode(&vals(&old, &[("places", Value::set(&[]))])).unwrap();
        assert_eq!(new.decode(&none).unwrap().0.get("places"), Some(&Value::set(&["d"])));
    }

    #[test]
    fn reordered_choices_with_wire_preserve_encoded_bytes_and_round_trip() {
        let orig: Schema = Schema {
            version: 1,
            groups: vec![Group { id: "g".into(), label: "G".into(), tip: "t".into() }],
            settings: vec![
                Setting::choice(1, "mode", "g", "Mode", "off")
                    .tip("t")
                    .opt("off", "Off", "")
                    .opt("a", "A", "")
                    .opt("b", "B", ""),
                Setting::multi(2, "boxes", "g", "Boxes")
                    .tip("t")
                    .opt("x", "X", "")
                    .opt("y", "Y", "")
                    .opt("z", "Z", "")
                    .all_ticked(),
            ],
        };
        let reordered: Schema = Schema {
            version: 1,
            groups: vec![Group { id: "g".into(), label: "G".into(), tip: "t".into() }],
            settings: vec![
                Setting::choice(1, "mode", "g", "Mode", "off")
                    .tip("t")
                    .opt("off", "Off", "")
                    .wire_code(0)
                    .opt("c", "C", "")
                    .wire_code(3)
                    .opt("b", "B", "")
                    .wire_code(2)
                    .opt("a", "A", "")
                    .wire_code(1),
                Setting::multi(2, "boxes", "g", "Boxes")
                    .tip("t")
                    .opt("z", "Z", "")
                    .wire_code(2)
                    .opt("x", "X", "")
                    .wire_code(0)
                    .opt("y", "Y", "")
                    .wire_code(1)
                    .all_ticked(),
            ],
        };
        assert_eq!(reordered.problems(), Vec::<String>::new());
        for choice in ["off", "a", "b"] {
            let v_orig: Vals = vals(&orig, &[("mode", Value::s(choice))]);
            let v_re: Vals = vals(&reordered, &[("mode", Value::s(choice))]);
            let t_orig: String = orig.encode(&v_orig).unwrap();
            let t_re: String = reordered.encode(&v_re).unwrap();
            assert_eq!(t_orig, t_re, "{choice}");
            let (back_re, w_re): (Vals, Vec<String>) = reordered.decode(&t_orig).unwrap();
            assert!(w_re.is_empty(), "{choice}: {w_re:?}");
            assert_eq!(back_re.get("mode"), Some(&Value::s(choice)), "{choice}");
            let (back_orig, w_orig): (Vals, Vec<String>) = orig.decode(&t_re).unwrap();
            assert!(w_orig.is_empty(), "{choice}: {w_orig:?}");
            assert_eq!(back_orig.get("mode"), Some(&Value::s(choice)), "{choice}");
        }
        let v_c: Vals = vals(&reordered, &[("mode", Value::s("c"))]);
        let t_c: String = reordered.encode(&v_c).unwrap();
        let (back_c, w_c): (Vals, Vec<String>) = reordered.decode(&t_c).unwrap();
        assert!(w_c.is_empty(), "{w_c:?}");
        assert_eq!(back_c.get("mode"), Some(&Value::s("c")));
        for on in [&["x", "z"][..], &["y"], &[]] {
            let v_orig: Vals = vals(&orig, &[("boxes", Value::set(on))]);
            let v_re: Vals = vals(&reordered, &[("boxes", Value::set(on))]);
            let t_orig: String = orig.encode(&v_orig).unwrap();
            let t_re: String = reordered.encode(&v_re).unwrap();
            assert_eq!(t_orig, t_re, "{on:?}");
            let (back, w): (Vals, Vec<String>) = reordered.decode(&t_orig).unwrap();
            assert!(w.is_empty(), "{on:?}: {w:?}");
            assert_eq!(back.get("boxes"), v_re.get("boxes"), "{on:?}");
        }
    }
}
