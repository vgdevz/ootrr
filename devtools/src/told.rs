use std::collections::BTreeSet as BS;

use ootrr_core::rule_ast::{Ast, parse_rule};

use crate::words::Words;

const MEDAL: &str = "Medallion";

struct Walk<'a> {
    w: &'a Words,
    open: Vec<&'a str>,
    found: BS<String>,
}

impl<'a> Walk<'a> {
    fn name(&mut self, n: &str) {
        if let Some(i) = self.w.items.get(n).filter(|i| i.ends_with(MEDAL)) {
            self.found.insert(i.clone());
        }
        if let Some((k, h)) = self.w.helpers.get_key_value(n)
            && !self.open.contains(&k.as_str())
        {
            self.open.push(k);
            self.rule(&h.body);
            self.open.pop();
        }
    }

    fn value(&mut self, a: &Ast) {
        match a {
            Ast::Str(_) => {}
            Ast::List(v) | Ast::Tuple(v) => v.iter().for_each(|x| self.value(x)),
            _ => self.rule(a),
        }
    }

    fn rule(&mut self, a: &Ast) {
        match a {
            Ast::Name(n) => self.name(n),
            Ast::Str(s) => {
                self.found.insert(s.clone());
            }
            Ast::Tuple(v) | Ast::List(v) | Ast::And(v) | Ast::Or(v) => v.iter().for_each(|x| self.rule(x)),
            Ast::Call(n, v) => {
                self.name(n);
                match n.as_str() {
                    "at" => v.iter().skip(1).for_each(|x| self.rule(x)),
                    "here" => v.iter().for_each(|x| self.rule(x)),
                    _ => v.iter().for_each(|x| self.value(x)),
                }
            }
            Ast::Not(x) | Ast::Neg(x) => self.rule(x),
            Ast::Index(_, x) => self.value(x),
            Ast::Cmp(l, r) => {
                self.value(l);
                r.iter().for_each(|x| self.value(&x.1));
            }
            Ast::Bin(_, l, r) => {
                self.value(l);
                self.value(r);
            }
            Ast::If(c, y, n) => [c, y, n].into_iter().for_each(|x| self.rule(x)),
            Ast::Int(_) | Ast::Float(_) | Ast::Bool(_) => {}
        }
    }
}

pub fn events(w: &Words, rule: &str) -> BS<String> {
    let mut k: Walk = Walk { w, open: Vec::new(), found: BS::new() };
    if let Ok(a) = parse_rule(rule) {
        k.rule(&a);
    }
    k.found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::Helper;

    #[test]
    fn a_rule_s_events_and_medallions_are_found_through_its_helpers() {
        let mut w: Words = Words::default();
        for (n, raw) in [("is_adult", "age == 'adult'"), ("thawed", "'Water Done' and Shadow_Medallion"), ("turns", "turns and 'Round'")] {
            w.helpers.insert(n.to_string(), Helper { params: Vec::new(), raw: raw.to_string(), body: parse_rule(raw).unwrap() });
        }
        for (k, i) in [("Shadow_Medallion", "Shadow Medallion"), ("Bow", "Bow")] {
            w.items.insert(k.to_string(), i.to_string());
        }
        let told = |r: &str| events(&w, r).into_iter().collect::<Vec<String>>();
        for r in ["True", "is_adult", "is_adult and Bow", "at('Kakariko Village', is_adult)", "open_gate == 'closed'", "is_adult and"] {
            assert!(told(r).is_empty(), "{r} {:?}", told(r));
        }
        assert_eq!(told("is_adult and thawed"), ["Shadow Medallion", "Water Done"]);
        assert_eq!(told("at('Kakariko Village', 'Gate Open')"), ["Gate Open"]);
        assert_eq!(told("here('Gate Open')"), ["Gate Open"]);
        assert!(told("has_hearts('Gate Open')").is_empty());
        for r in ["age in ['child', 'adult']", "age in ('child', 'adult')", "has_hearts(['Gate Open', 'Round'])", "has_hearts(('Gate Open',))", "age == 'adult' and age in ['child']"] {
            assert!(told(r).is_empty(), "{r} {:?}", told(r));
        }
        assert_eq!(told("age in ['child'] and 'Gate Open'"), ["Gate Open"]);
        assert_eq!(told("turns or Shadow_Medallion"), ["Round", "Shadow Medallion"]);
    }
}
