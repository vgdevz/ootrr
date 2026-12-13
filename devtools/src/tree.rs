use ootrr_core::json::Json;
use ootrr_core::rule_ast::Ast;

use crate::words::{Words, one_line};

const DEPTH_MAX: usize = 8;
const NODES_MAX: usize = 150;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub plain: String,
    pub raw: String,
    pub kids: Vec<Node>,
    pub looped: bool,
    pub cut: bool,
}

impl Node {
    pub fn to_json(&self) -> Json {
        Json::obj()
            .with("n", self.name.as_str().into())
            .with("plain", self.plain.as_str().into())
            .with("raw", self.raw.as_str().into())
            .with("kids", Json::Arr(self.kids.iter().map(Node::to_json).collect()))
            .with("loop", self.looped.into())
            .with("cut", self.cut.into())
    }
}

struct Walk<'a> {
    w: &'a Words,
    left: usize,
}

fn helper_of<'a>(w: &'a Words, a: &Ast, params: &[String]) -> Option<&'a str> {
    match a {
        Ast::Name(n) if !params.contains(n) && !n.starts_with('_') && w.helpers.get(n).is_some_and(|h| h.params.is_empty()) => Some(w.helpers.get_key_value(n)?.0.as_str()),
        Ast::Call(n, v) if !n.starts_with('_') && w.helpers.get(n).is_some_and(|h| h.params.len() == v.len()) => Some(w.helpers.get_key_value(n)?.0.as_str()),
        _ => None,
    }
}

fn found<'a>(w: &Words, a: &'a Ast, params: &[String], out: &mut Vec<&'a Ast>) {
    if helper_of(w, a, params).is_some() {
        out.push(a);
    }
    match a {
        Ast::Tuple(v) | Ast::List(v) | Ast::And(v) | Ast::Or(v) => v.iter().for_each(|x| found(w, x, params, out)),
        Ast::Call(_, v) => v.iter().for_each(|x| found(w, x, params, out)),
        Ast::Index(_, x) | Ast::Not(x) | Ast::Neg(x) => found(w, x, params, out),
        Ast::Cmp(l, rest) => {
            found(w, l, params, out);
            rest.iter().for_each(|(_, x)| found(w, x, params, out));
        }
        Ast::Bin(_, l, r) => {
            found(w, l, params, out);
            found(w, r, params, out);
        }
        Ast::If(c, y, n) => {
            found(w, c, params, out);
            found(w, y, params, out);
            found(w, n, params, out);
        }
        _ => {}
    }
}

impl Walk<'_> {
    fn kids(&mut self, a: &Ast, params: &[String], path: &mut Vec<String>) -> Vec<Node> {
        let mut at: Vec<&Ast> = Vec::new();
        found(self.w, a, params, &mut at);
        let mut out: Vec<Node> = Vec::new();
        for x in at {
            let n: Node = self.node(x, params, path);
            if !out.iter().any(|o| o.name == n.name) {
                out.push(n);
            }
        }
        out
    }

    fn node(&mut self, a: &Ast, params: &[String], path: &mut Vec<String>) -> Node {
        let name: String = self.w.say_with(a, params);
        let Some(h) = helper_of(self.w, a, params) else {
            return Node { name, ..Node::default() };
        };
        let def: &crate::words::Helper = &self.w.helpers[h];
        let raw: String = one_line(&def.raw);
        let plain: String = self.w.say_with(&def.body, &def.params);
        if path.iter().any(|p| p == h) {
            return Node { name, plain, raw, looped: true, ..Node::default() };
        }
        if path.len() >= DEPTH_MAX || self.left == 0 {
            return Node { name, plain, raw, cut: true, ..Node::default() };
        }
        self.left -= 1;
        path.push(h.to_string());
        let kids: Vec<Node> = self.kids(&def.body, &def.params, path);
        path.pop();
        Node { name, plain, raw, kids, ..Node::default() }
    }
}

pub fn build(w: &Words, a: &Ast) -> Vec<Node> {
    let parts: &[Ast] = match a {
        Ast::And(v) | Ast::Or(v) => v,
        _ => std::slice::from_ref(a),
    };
    let mut k: Walk = Walk { w, left: NODES_MAX };
    parts
        .iter()
        .map(|x| match helper_of(w, x, &[]) {
            Some(_) => k.node(x, &[], &mut Vec::new()),
            None => Node { name: w.say_with(x, &[]), kids: k.kids(x, &[], &mut Vec::new()), ..Node::default() },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::rule_ast::parse_rule;

    use crate::words::Helper;

    fn words() -> Words {
        let mut w: Words = Words::default();
        for (n, params, raw) in [
            ("is_child", "", "age == 'child'"),
            ("Bugs", "", "'Bugs' or Buy_Bottle_Bug"),
            ("can_plant_bugs", "", "is_child and Bugs"),
            ("can_child_attack", "", "is_child and (Slingshot or Sticks)"),
            ("loop_a", "", "loop_b"),
            ("loop_b", "", "loop_a"),
            ("can_use", "item", "has(item) and is_child"),
        ] {
            let params: Vec<String> = params.split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect();
            w.helpers.insert(n.to_string(), Helper { params, raw: raw.to_string(), body: parse_rule(raw).unwrap() });
        }
        w
    }

    fn tree(t: &str) -> Vec<Node> {
        build(&words(), &parse_rule(t).unwrap())
    }

    #[test]
    fn the_bean_patch_rule_opens_down_to_its_words() {
        let t: Vec<Node> = tree("can_plant_bugs and can_child_attack");
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].name, "can plant bugs");
        assert_eq!(t[0].plain, "being a child and Bugs");
        assert_eq!(t[0].raw, "is_child and Bugs");
        let k: Vec<&str> = t[0].kids.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(k, ["being a child", "Bugs"]);
        assert_eq!(t[0].kids[0].plain, "age is 'child'");
        assert_eq!(t[0].kids[1].plain, "the event \"Bugs\" or the event \"Buy Bottle Bug\"");
        assert_eq!(t[1].kids[0].name, "being a child");
    }

    #[test]
    fn a_word_inside_itself_is_shown_but_not_opened() {
        let t: Vec<Node> = tree("loop_a");
        assert_eq!(t[0].kids[0].name, "loop b");
        assert!(t[0].kids[0].kids[0].looped);
        assert!(t[0].kids[0].kids[0].kids.is_empty());
    }

    #[test]
    fn a_call_keeps_its_arguments_and_a_rule_of_one_part_has_one_node() {
        let t: Vec<Node> = tree("can_use(Slingshot) or is_child");
        assert_eq!(t[0].name, "can use Slingshot");
        assert_eq!(t[0].plain, "item and being a child");
        assert_eq!(tree("Bugs or Fish").iter().map(|n| n.name.as_str()).collect::<Vec<&str>>(), ["Bugs", "the event \"Fish\""]);
        assert_eq!(tree("Slingshot and Sticks")[0].kids, Vec::<Node>::new());
    }
}
