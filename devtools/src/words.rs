use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::json::Json;
use ootrr_core::logic_val::Val;
use ootrr_core::rule_ast::{Ast, Bop, Cmp, parse_rule};

use crate::tree::{self, Node};

const DEFS_MAX: usize = 14;

pub struct Helper {
    pub params: Vec<String>,
    pub raw: String,
    pub body: Ast,
}

#[derive(Default)]
pub struct Words {
    pub helpers: BM<String, Helper>,
    pub items: BM<String, String>,
    pub settings: BM<String, Val>,
    pub labels: BM<String, String>,
    pub groups: BM<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Def {
    pub name: String,
    pub raw: String,
    pub plain: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub plain: String,
    pub all: bool,
    pub parts: Vec<String>,
    pub defs: Vec<Def>,
    pub unexplained: Vec<String>,
    pub tree: Vec<Node>,
}

struct Teller<'a> {
    w: &'a Words,
    defs: Vec<Def>,
    unexplained: Vec<String>,
    seen: BS<String>,
    more: bool,
    params: &'a [String],
    depth: usize,
}

pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn spaced(n: &str) -> String {
    n.replace('_', " ")
}

fn cmp_word(c: &Cmp) -> &'static str {
    match c {
        Cmp::Eq => "is",
        Cmp::Ne => "is not",
        Cmp::Lt => "is below",
        Cmp::Le => "is at most",
        Cmp::Gt => "is above",
        Cmp::Ge => "is at least",
        Cmp::In => "is one of",
        Cmp::NotIn => "is none of",
    }
}

fn bop_word(b: &Bop) -> &'static str {
    match b {
        Bop::Add => "+",
        Bop::Sub => "-",
        Bop::Mul => "*",
        Bop::Div => "/",
        Bop::Floor => "//",
        Bop::Rem => "%",
    }
}

fn float(f: f64) -> String {
    format!("{f:?}")
}

impl Words {
    fn on_off(&self, n: &str) -> bool {
        matches!(self.settings.get(n), Some(Val::Bool(_)))
    }

    fn item(&self, n: &str) -> String {
        self.items.get(n).cloned().unwrap_or_else(|| spaced(n))
    }

    fn setting(&self, n: &str) -> String {
        match self.labels.get(n) {
            Some(l) => format!("the setting \"{l}\" ({n})"),
            None => format!("the setting {n}"),
        }
    }

    pub fn say_with(&self, a: &Ast, params: &[String]) -> String {
        let mut t: Teller = Teller { w: self, defs: Vec::new(), unexplained: Vec::new(), seen: BS::new(), more: false, params, depth: 0 };
        t.say(a, 0)
    }

    pub fn explain(&self, text: &str) -> Said {
        let a: Ast = match parse_rule(text) {
            Ok(a) => a,
            Err(e) => return Said { unexplained: vec![format!("the rule can't be read ({e})")], ..Said::default() },
        };
        let mut t: Teller = Teller { w: self, defs: Vec::new(), unexplained: Vec::new(), seen: BS::new(), more: false, params: &[], depth: 0 };
        let (parts, plain): (Vec<String>, String) = match &a {
            Ast::And(v) | Ast::Or(v) => {
                let parts: Vec<String> = v.iter().map(|x| t.say(x, 0)).collect();
                let each: Vec<String> = v.iter().zip(&parts).map(|(x, s)| if matches!(x, Ast::And(_) | Ast::Or(_)) { format!("({s})") } else { s.clone() }).collect();
                let plain: String = each.join(if matches!(a, Ast::And(_)) { " and " } else { " or " });
                (parts, plain)
            }
            _ => (Vec::new(), t.say(&a, 0)),
        };
        Said { plain, all: matches!(a, Ast::And(_)), parts, defs: t.defs, unexplained: t.unexplained, tree: tree::build(self, &a) }
    }
}

impl Said {
    pub fn add_to(&self, j: Json) -> Json {
        let defs: Vec<Json> = self.defs.iter().map(|d| Json::obj().with("n", d.name.as_str().into()).with("raw", d.raw.as_str().into()).with("plain", d.plain.as_str().into())).collect();
        j.with("plain", self.plain.as_str().into())
            .with("all", self.all.into())
            .with("parts", Json::strs(self.parts.iter().map(String::as_str)))
            .with("defs", Json::Arr(defs))
            .with("tree", Json::Arr(self.tree.iter().map(Node::to_json).collect()))
            .with("unexplained", Json::strs(self.unexplained.iter().map(String::as_str)))
    }
}

impl<'a> Teller<'a> {
    fn bad(&mut self, what: &str) -> String {
        if !self.unexplained.iter().any(|u| u == what) {
            self.unexplained.push(what.to_string());
        }
        format!("[?{what}]")
    }

    fn name(&mut self, n: &str, as_value: bool) -> String {
        let w: &Words = self.w;
        match n {
            "age" => return "Link's age".to_string(),
            "at_day" => return "it is day".to_string(),
            "at_night" => return "it is night".to_string(),
            "at_dampe_time" => return "it is Dampe's time of night".to_string(),
            _ => {}
        }
        if self.params.iter().any(|p| p == n) {
            return n.to_string();
        }
        if w.helpers.get(n).is_some_and(|h| h.params.is_empty()) {
            return match n {
                "is_child" => "being a child".to_string(),
                "is_adult" => "being an adult".to_string(),
                _ => self.helper(n, &[]),
            };
        }
        if let Some(i) = w.items.get(n) {
            return i.clone();
        }
        if w.settings.contains_key(n) {
            return if as_value || !w.on_off(n) { w.setting(n) } else { format!("{} is on", w.setting(n)) };
        }
        if n.chars().next().is_some_and(char::is_uppercase) {
            return format!("the event \"{}\"", spaced(n));
        }
        self.bad(n)
    }

    fn helper(&mut self, n: &str, args: &[String]) -> String {
        let w: &'a Words = self.w;
        let words: String = spaced(n).trim().to_string();
        if let Some(h) = w.helpers.get(n)
            && !self.seen.contains(n)
            && !n.starts_with('_')
            && self.depth <= 1
        {
            if self.defs.len() >= DEFS_MAX {
                if !self.more {
                    self.more = true;
                    self.defs.push(Def { name: "(more)".to_string(), raw: String::new(), plain: format!("more helpers are used than the {DEFS_MAX} shown here") });
                }
            } else {
                self.seen.insert(n.to_string());
                let name: String = if h.params.is_empty() { n.to_string() } else { format!("{n}({})", h.params.join(", ")) };
                self.defs.push(Def { name, raw: one_line(&h.raw), plain: String::new() });
                let at: usize = self.defs.len() - 1;
                let was: &[String] = std::mem::replace(&mut self.params, &h.params);
                self.depth += 1;
                let plain: String = self.say(&h.body, 0);
                self.depth -= 1;
                self.params = was;
                self.defs[at].plain = plain;
            }
        }
        match args {
            [] => words,
            [a] => format!("{words} {a}"),
            _ => format!("{words} ({})", args.join(", ")),
        }
    }

    fn value(&mut self, a: &Ast) -> String {
        match a {
            Ast::Name(n) if self.w.settings.contains_key(n) || self.w.helpers.contains_key(n) => self.name(n, true),
            Ast::Name(n) => self.w.item(n),
            Ast::Str(s) => format!("'{s}'"),
            _ => self.say(a, 3),
        }
    }

    fn values(&mut self, v: &[Ast]) -> String {
        v.iter().map(|x| self.value(x)).collect::<Vec<String>>().join(", ")
    }

    fn say(&mut self, a: &Ast, ctx: u8) -> String {
        match a {
            Ast::Bool(true) => "nothing is needed".to_string(),
            Ast::Bool(false) => "never".to_string(),
            Ast::Name(n) => self.name(n, false),
            Ast::Str(s) => format!("the event \"{s}\""),
            Ast::Int(n) => n.to_string(),
            Ast::Float(f) => float(*f),
            Ast::Tuple(v) => match &v[..] {
                [Ast::Name(n), Ast::Int(k)] => format!("{k} x {}", self.w.item(n)),
                _ => format!("({})", self.values(v)),
            },
            Ast::List(v) => format!("[{}]", self.values(v)),
            Ast::Not(x) => match &**x {
                Ast::Name(n) if self.w.on_off(n) && !self.w.helpers.contains_key(n) && !self.w.items.contains_key(n) && !self.params.iter().any(|p| p == n) => {
                    format!("{} is off", self.w.setting(n))
                }
                x => format!("not {}", self.say(x, 3)),
            },
            Ast::Neg(x) => format!("-{}", self.say(x, 3)),
            Ast::And(v) | Ast::Or(v) => {
                let and: bool = matches!(a, Ast::And(_));
                let parts: Vec<String> = v.iter().map(|x| self.say(x, if and { 2 } else { 1 })).collect();
                let s: String = parts.join(if and { " and " } else { " or " });
                if ctx >= 1 { format!("({s})") } else { s }
            }
            Ast::Cmp(l, rest) => {
                let mut s: String = self.value(l);
                for (op, x) in rest {
                    let r: String = self.value(x);
                    s.push_str(&format!(" {} {r}", cmp_word(op)));
                }
                if ctx == 3 { format!("({s})") } else { s }
            }
            Ast::Bin(op, l, r) => {
                let l: String = self.value(l);
                let r: String = self.value(r);
                format!("({l} {} {r})", bop_word(op))
            }
            Ast::If(c, yes, no) => {
                let y: String = self.say(yes, 3);
                let c: String = self.say(c, 3);
                let n: String = self.say(no, 3);
                format!("({y} if {c} else {n})")
            }
            Ast::Index(n, x) => {
                let x: String = self.value(x);
                format!("{} entry {x}", self.w.setting(n))
            }
            Ast::Call(n, v) => self.call(n, v),
        }
    }

    fn group(&self, a: &Ast) -> Option<String> {
        let (Ast::Name(n) | Ast::Str(n)): &Ast = a else {
            return None;
        };
        let g: &Vec<String> = self.w.groups.get(n)?;
        let more: String = if g.len() > 4 { format!(", and {} more", g.len() - 4) } else { String::new() };
        let first: Vec<&str> = g.iter().take(4).map(String::as_str).collect();
        Some(format!("the group \"{n}\" ({}{more})", first.join(", ")))
    }

    fn call(&mut self, n: &str, v: &[Ast]) -> String {
        match (n, v) {
            ("here", [x, ..]) => return format!("somewhere in this area: {}", self.say(x, 3)),
            ("at", [Ast::Str(area), x, ..]) => return format!("in the area \"{area}\": {}", self.say(x, 3)),
            _ => {}
        }
        if self.w.helpers.get(n).is_some_and(|h| h.params.len() == v.len()) {
            let args: Vec<String> = v.iter().map(|x| self.value(x)).collect();
            return self.helper(n, &args);
        }
        match (n, v) {
            ("has", [x, Ast::Int(k), ..]) => format!("{k} x {}", self.value(x)),
            ("has", [x, ..]) => self.value(x),
            ("has_any_of" | "has_all_of", [_, ..]) => {
                let xs: &[Ast] = match v {
                    [Ast::Tuple(x) | Ast::List(x)] => x,
                    _ => v,
                };
                format!("{}{}", if n == "has_any_of" { "any of " } else { "all of " }, self.values(xs))
            }
            ("count" | "item_count", [x, ..]) => format!("how many {} you have", self.value(x)),
            ("has_group" | "count_group", [g, rest @ ..]) => match (self.group(g), n, rest) {
                (Some(g), "count_group", _) => format!("how many different items of {g} you have"),
                (Some(g), _, [Ast::Int(k), ..]) => format!("{k} of {g}"),
                (Some(g), _, _) => format!("any of {g}"),
                (None, _, _) => self.bad(&format!("{n}(...)")),
            },
            _ => self.bad(&format!("{n}(...)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        let mut w: Words = Words::default();
        for (n, params, raw) in [("is_child", "", "age == 'child'"), ("can_blast", "", "has(Bombs) or (Coins, 2)"), ("can_use", "item", "has(item)")] {
            let params: Vec<String> = params.split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect();
            w.helpers.insert(n.to_string(), Helper { params, raw: raw.to_string(), body: parse_rule(raw).unwrap() });
        }
        w.items.insert("Zeldas_Letter".to_string(), "Zelda's Letter".to_string());
        w.settings.insert("open_gate".to_string(), Val::Bool(false));
        w.settings.insert("bridge".to_string(), Val::Str("vanilla".to_string()));
        w.labels.insert("bridge".to_string(), "Rainbow Bridge".to_string());
        w.groups.insert("stones".to_string(), ["A", "B", "C", "D", "E"].map(str::to_string).to_vec());
        w
    }

    fn plain(t: &str) -> String {
        words().explain(t).plain
    }

    #[test]
    fn rules_read_as_sentences() {
        assert_eq!(plain("is_child and (Zeldas_Letter or not open_gate)"), "being a child and (Zelda's Letter or the setting open_gate is off)");
        assert_eq!(plain("bridge == 'open'"), "the setting \"Rainbow Bridge\" (bridge) is 'open'");
        assert_eq!(plain("here(open_gate)"), "somewhere in this area: the setting open_gate is on");
        assert_eq!(plain("has_group(stones, 2)"), "2 of the group \"stones\" (A, B, C, D, and 1 more)");
        assert_eq!(plain("'Zelda Met' and True"), "the event \"Zelda Met\" and nothing is needed");
        assert_eq!(plain("(Coins, 2)"), "2 x Coins");
    }

    #[test]
    fn helpers_are_shown_beside_the_rule_that_uses_them() {
        let s: Said = words().explain("can_blast and can_use(Zeldas_Letter)");
        assert_eq!(s.plain, "can blast and can use Zelda's Letter");
        assert!(s.all);
        assert_eq!(s.parts.len(), 2);
        let n: Vec<&str> = s.defs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(n, ["can_blast", "can_use(item)"]);
        assert_eq!(s.defs[0].plain, "Bombs or 2 x Coins");
        assert_eq!(s.defs[1].plain, "item");
        assert!(s.unexplained.is_empty());
    }

    #[test]
    fn what_is_not_known_is_said_and_listed() {
        let s: Said = words().explain("strange and odd(1) and strange");
        assert_eq!(s.plain, "[?strange] and [?odd(...)] and [?strange]");
        assert_eq!(s.unexplained, ["strange", "odd(...)"]);
        assert!(words().explain("a and").unexplained[0].starts_with("the rule can't be read"));
    }
}
