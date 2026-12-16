use std::fmt::Arguments as Args;

use crate::ainb::{audit, Ainb};
use crate::byml::Byml;
use crate::error::{Error as E, Res};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Bytes,
    Params,
    Props,
    Ins,
    Links,
}

pub fn kept(k: Keep, a: &Ainb, back: &Ainb) -> bool {
    match k {
        Keep::Bytes => true,
        Keep::Params => back.params == a.params,
        Keep::Props => back.params == a.params && back.props == a.props,
        Keep::Ins => back.params == a.params && back.ins == a.ins,
        Keep::Links => back.params == a.params && back.ins == a.ins && back.outs == a.outs && back.qids == a.qids,
    }
}

pub fn sound(a: &Ainb, head: Args, sep: &str) -> Res<()> {
    let bad: Vec<String> = audit(a);
    if bad.is_empty() {
        return Ok(());
    }
    Err(E::Msg(format!("{head}{}", bad.join(sep))))
}

pub fn graph(a: &Ainb, k: Keep, e: E) -> Res<Vec<u8>> {
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !kept(k, a, &back) {
        return Err(e);
    }
    Ok(out)
}

pub fn byml(y: &Byml, e: E) -> Res<Vec<u8>> {
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(e);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::tests::synth;
    use crate::byml::Node;

    #[test]
    fn a_sound_graph_passes_and_a_broken_one_is_named_with_the_head_and_the_separator() {
        let a: Ainb = synth();
        assert!(sound(&a, format_args!("head: "), "; ").is_ok());
        let mut b: Ainb = synth();
        b.params[0].pl[2] = [3, 5];
        b.params[1].pl[0] = [0, 4];
        let all: Vec<String> = audit(&b);
        assert!(all.len() >= 2, "{all:?}");
        let e: String = sound(&b, format_args!("head {}: ", 7), " | ").unwrap_err().to_string();
        assert_eq!(e, E::Msg(format!("head 7: {}", all.join(" | "))).to_string());
    }

    #[test]
    fn graph_gives_the_bytes_of_write_at_every_level() {
        let a: Ainb = synth();
        let want: Vec<u8> = a.write().unwrap();
        for k in [Keep::Bytes, Keep::Params, Keep::Props, Keep::Ins, Keep::Links] {
            assert_eq!(graph(&a, k, E::Format("no")).unwrap(), want, "{k:?}");
        }
    }

    #[test]
    fn each_level_compares_its_own_parts_and_no_others() {
        let a: Ainb = synth();
        let mut params: Ainb = synth();
        params.params[0].pl[2] = [9, 9];
        let mut props: Ainb = synth();
        props.props[0].push(1);
        let mut ins: Ainb = synth();
        ins.ins[0].push(1);
        let mut outs: Ainb = synth();
        outs.outs[0].push(1);
        let mut qids: Ainb = synth();
        qids.qids.push(1);
        let all: [Keep; 5] = [Keep::Bytes, Keep::Params, Keep::Props, Keep::Ins, Keep::Links];
        let seen = |b: &Ainb| -> Vec<bool> { all.iter().map(|k| kept(*k, &a, b)).collect() };
        assert_eq!(seen(&a), vec![true, true, true, true, true]);
        assert_eq!(seen(&params), vec![true, false, false, false, false]);
        assert_eq!(seen(&props), vec![true, true, false, true, true]);
        assert_eq!(seen(&ins), vec![true, true, true, false, false]);
        assert_eq!(seen(&outs), vec![true, true, true, true, false]);
        assert_eq!(seen(&qids), vec![true, true, true, true, false]);
    }

    #[test]
    fn graph_passes_on_the_error_of_a_written_graph_that_does_not_parse() {
        let mut a: Ainb = synth();
        a.ins[0].push(1);
        let out: Vec<u8> = a.write().unwrap();
        let want: String = Ainb::parse(&out).err().unwrap().to_string();
        assert_ne!(want, E::Format("mine").to_string());
        assert_eq!(graph(&a, Keep::Bytes, E::Format("mine")).unwrap_err().to_string(), want);
    }

    #[test]
    fn byml_gives_the_bytes_of_write_and_refuses_a_tree_that_does_not_read_back_equal() {
        let good: Byml = Byml { root: Node::Map(vec![("A".to_string(), Node::F32(1.5)), ("B".to_string(), Node::Str("x".to_string()))]), version: 7, big: false };
        assert_eq!(byml(&good, E::Format("no")).unwrap(), good.write().unwrap());
        let bad: Byml = Byml { root: Node::Map(vec![("A".to_string(), Node::F32(f32::NAN))]), version: 7, big: false };
        assert!(bad.write().is_ok());
        assert_eq!(byml(&bad, E::Msg("mine".to_string())).unwrap_err().to_string(), "mine");
    }
}
