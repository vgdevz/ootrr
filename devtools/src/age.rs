use std::collections::BTreeMap as BM;

use ootrr_core::rule_ast::{Ast, Cmp, parse_rule};

use crate::words::Words;

const DEPTH: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Can {
    met: bool,
    unmet: bool,
}

const ANY: Can = Can { met: true, unmet: true };

fn sure(b: bool) -> Can {
    Can { met: b, unmet: !b }
}

fn not(c: Can) -> Can {
    Can { met: c.unmet, unmet: c.met }
}

fn all(v: impl Iterator<Item = Can>) -> Can {
    v.fold(sure(true), |a, b| Can { met: a.met && b.met, unmet: a.unmet || b.unmet })
}

struct Judge<'a> {
    w: &'a Words,
    age: &'static str,
}

impl Judge<'_> {
    fn helper(&self, n: &str, args: &[Ast], with: &BM<&str, String>, depth: usize) -> Can {
        match self.w.helpers.get(n) {
            Some(h) if h.params.len() == args.len() && depth < DEPTH => {
                let next: BM<&str, String> = h.params.iter().map(String::as_str).zip(args).filter_map(|(p, a)| Some((p, item(a, with)?))).collect();
                self.can(&h.body, &next, depth + 1)
            }
            _ => ANY,
        }
    }

    fn same(&self, l: &Ast, r: &Ast, with: &BM<&str, String>) -> Can {
        match (l, r) {
            (Ast::Name(n), Ast::Str(s)) | (Ast::Str(s), Ast::Name(n)) if n == "age" => sure(s == self.age),
            _ => match (item(l, with), item(r, with)) {
                (Some(a), Some(b)) if self.w.items.contains_key(&a) && self.w.items.contains_key(&b) => sure(a == b),
                _ => ANY,
            },
        }
    }

    fn can(&self, a: &Ast, with: &BM<&str, String>, depth: usize) -> Can {
        match a {
            Ast::Bool(b) => sure(*b),
            Ast::Name(n) if with.contains_key(n.as_str()) => ANY,
            Ast::Name(n) => self.helper(n, &[], with, depth),
            Ast::Call(n, _) if n == "at" || n == "here" => ANY,
            Ast::Call(n, v) => self.helper(n, v, with, depth),
            Ast::Not(x) => not(self.can(x, with, depth)),
            Ast::And(v) => all(v.iter().map(|x| self.can(x, with, depth))),
            Ast::Or(v) => not(all(v.iter().map(|x| not(self.can(x, with, depth))))),
            Ast::If(c, yes, no) => {
                let (c, y, n): (Can, Can, Can) = (self.can(c, with, depth), self.can(yes, with, depth), self.can(no, with, depth));
                Can { met: (c.met && y.met) || (c.unmet && n.met), unmet: (c.met && y.unmet) || (c.unmet && n.unmet) }
            }
            Ast::Cmp(l, r) => match &r[..] {
                [(Cmp::Eq, r)] => self.same(l, r, with),
                [(Cmp::Ne, r)] => not(self.same(l, r, with)),
                _ => ANY,
            },
            _ => ANY,
        }
    }
}

fn item(a: &Ast, with: &BM<&str, String>) -> Option<String> {
    match a {
        Ast::Name(n) => Some(with.get(n.as_str()).unwrap_or(n).clone()),
        _ => None,
    }
}

pub fn can(w: &Words, rule: &str, age: &'static str) -> bool {
    parse_rule(rule).map_or(true, |a| Judge { w, age }.can(&a, &BM::new(), 0).met)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::Helper;

    fn words() -> Words {
        let mut w: Words = Words::default();
        for (n, params, raw) in [
            ("is_child", "", "age == 'child'"),
            ("is_adult", "", "age == 'adult'"),
            ("can_attack", "", "is_adult or Sticks"),
            ("can_plant", "", "is_child and Beans"),
            ("_bow", "item", "item == Bow"),
            ("can_use", "item", "(_bow(item) and is_adult and item) or (item == Slingshot and is_child and item)"),
            ("turns", "", "turns"),
        ] {
            let params: Vec<String> = params.split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect();
            w.helpers.insert(n.to_string(), Helper { params, raw: raw.to_string(), body: parse_rule(raw).unwrap() });
        }
        for i in ["Bow", "Slingshot", "Sticks", "Beans"] {
            w.items.insert(i.to_string(), i.to_string());
        }
        w
    }

    fn ages(rule: &str) -> (bool, bool) {
        let w: Words = words();
        (can(&w, rule, "child"), can(&w, rule, "adult"))
    }

    #[test]
    fn a_rule_tells_the_ages_it_can_be_met_at() {
        for r in ["is_child", "is_child and Sticks", "age == 'child'", "not is_adult", "age != 'adult'", "can_plant", "can_use(Slingshot)", "Sticks if is_child else False"] {
            assert_eq!(ages(r), (true, false), "{r}");
        }
        for r in ["is_adult", "can_use(Bow)", "not is_child and Sticks", "is_adult and (is_child or Bow)"] {
            assert_eq!(ages(r), (false, true), "{r}");
        }
        for r in ["True", "Sticks", "is_child or Bow", "can_attack", "can_use(Bow) or can_use(Slingshot)", "'Beans Planted'", "not Sticks"] {
            assert_eq!(ages(r), (true, true), "{r}");
        }
    }

    #[test]
    fn what_can_t_be_judged_bars_no_age() {
        for r in ["no_such_helper(Bow)", "can_use(no_such_item) or no_such_item", "starting_age == 'child'", "here(is_adult)", "at('Somewhere', is_child)", "turns", "(Beans, 2)", "is_child and"] {
            assert_eq!(ages(r), (true, true), "{r}");
        }
        assert_eq!(ages("is_child and is_adult"), (false, false));
    }
}
