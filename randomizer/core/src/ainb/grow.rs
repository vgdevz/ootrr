use super::build::LINKED;
use super::tab::{INSZ, OUTSZ, PSZ};
use super::Ainb;
use crate::error::{Error, Res};

pub const S32: usize = 0;
pub const BOOL: usize = 1;
pub const F32: usize = 2;
pub const STR: usize = 3;
pub const CONST: u32 = 0x180_0000;

impl Ainb {
    pub fn prop_str(&self, i: usize, name: &str) -> Option<&str> {
        let b: usize = self.params.get(i)?.pe[STR][0] as usize;
        let n: usize = self.params.get(i)?.pe[STR][1] as usize;
        (b..b + n).find_map(|g| {
            if self.prop_name(STR, g)? != name {
                return None;
            }
            let e: &[u8] = self.props[STR].get(g * PSZ[STR]..(g + 1) * PSZ[STR])?;
            Some(self.s(u32::from_le_bytes([e[8], e[9], e[10], e[11]])))
        })
    }

    fn prop_4(&self, k: usize, i: usize, name: &str) -> Option<[u8; 4]> {
        let g: usize = self.find_prop(k, i, name)?;
        let e: &[u8] = self.props[k].get(g * PSZ[k]..(g + 1) * PSZ[k])?;
        Some([e[8], e[9], e[10], e[11]])
    }

    fn set_prop_4(&mut self, k: usize, i: usize, name: &str, v: [u8; 4], err: &'static str) -> Res<()> {
        let g: usize = self.find_prop(k, i, name).ok_or(Error::Format(err))?;
        let e: &mut [u8] = self.props[k].get_mut(g * PSZ[k]..(g + 1) * PSZ[k]).ok_or(Error::Format("ainb: property out of range"))?;
        e[8..12].copy_from_slice(&v);
        Ok(())
    }

    pub fn prop_s32(&self, i: usize, name: &str) -> Option<i32> {
        Some(i32::from_le_bytes(self.prop_4(S32, i, name)?))
    }

    pub fn set_prop_s32(&mut self, i: usize, name: &str, v: i32) -> Res<()> {
        self.set_prop_4(S32, i, name, v.to_le_bytes(), "ainb: the element has no such s32 property")
    }

    pub fn prop_bool(&self, i: usize, name: &str) -> Option<bool> {
        Some(u32::from_le_bytes(self.prop_4(BOOL, i, name)?) != 0)
    }

    pub fn set_prop_bool(&mut self, i: usize, name: &str, v: bool) -> Res<()> {
        self.set_prop_4(BOOL, i, name, u32::from(v).to_le_bytes(), "ainb: the element has no such bool property")
    }

    pub fn prop_f32(&self, i: usize, name: &str) -> Option<f32> {
        Some(f32::from_le_bytes(self.prop_4(F32, i, name)?))
    }

    pub fn set_prop_f32(&mut self, i: usize, name: &str, v: f32) -> Res<()> {
        self.set_prop_4(F32, i, name, v.to_le_bytes(), "ainb: the element has no such f32 property")
    }

    pub fn set_prop_str(&mut self, i: usize, name: &str, v: &str) -> Res<()> {
        let off: u32 = self.pool.add(v);
        self.set_prop_4(STR, i, name, off.to_le_bytes(), "ainb: the element has no such str property")
    }

    fn find_prop(&self, k: usize, i: usize, name: &str) -> Option<usize> {
        let b: usize = self.params.get(i)?.pe[k][0] as usize;
        let n: usize = self.params.get(i)?.pe[k][1] as usize;
        (b..b + n).find(|&g| self.prop_name(k, g) == Some(name))
    }

    pub fn add_bool_input(&mut self, i: usize, name: &str, v: bool) -> Res<bool> {
        if i >= self.params.len() {
            return Err(Error::Format("ainb: no such element"));
        }
        if self.find_in(i, BOOL, name).is_some() {
            return Ok(false);
        }
        let key: String = name.to_lowercase();
        let ids: Vec<usize> = self.input_ids(i, BOOL);
        let at: usize = ids
            .iter()
            .find(|&&g| self.input(BOOL, g).is_some_and(|x| self.s(x.name).to_lowercase() > key))
            .copied()
            .unwrap_or(self.params[i].ioe[BOOL][0] as usize + self.params[i].ioe[BOOL][1] as usize);
        let nm: u32 = self.pool.add(name);
        let mut rec: Vec<u8> = Vec::with_capacity(INSZ[BOOL]);
        rec.extend_from_slice(&nm.to_le_bytes());
        rec.extend_from_slice(&(-1i16).to_le_bytes());
        rec.extend_from_slice(&0i16.to_le_bytes());
        rec.extend_from_slice(&CONST.to_le_bytes());
        rec.extend_from_slice(&u32::from(v).to_le_bytes());
        let o: usize = at * INSZ[BOOL];
        self.ins[BOOL].splice(o..o, rec);
        self.params[i].ioe[BOOL][1] += 1;
        for j in i + 1..self.params.len() {
            self.params[j].ioe[BOOL][0] += 1;
        }
        Ok(true)
    }

    fn input_at(&self, i: usize, kind: usize, name: &str) -> Res<(usize, super::Input)> {
        if i >= self.params.len() {
            return Err(Error::Format("ainb: no such element"));
        }
        let g: usize = self.find_in(i, kind, name).ok_or(Error::Format("ainb: the element has no such input"))?;
        let x: super::Input = self.input(kind, g).ok_or(Error::Format("ainb: input out of range"))?;
        Ok((g, x))
    }

    pub fn set_bool_default(&mut self, i: usize, name: &str, v: bool) -> Res<bool> {
        let (g, x): (usize, super::Input) = self.input_at(i, BOOL, name)?;
        let val: [u8; 4] = u32::from(v).to_le_bytes();
        let changed: bool = x.val != val;
        if changed {
            self.set_in_val(BOOL, g, &val)?;
        }
        Ok(changed)
    }

    fn force_val(&mut self, i: usize, kind: usize, name: &str, val: [u8; 4]) -> Res<bool> {
        let (g, x): (usize, super::Input) = self.input_at(i, kind, name)?;
        let mut cut: bool = false;
        if x.src != -1 {
            let mut hit: Option<(usize, usize)> = None;
            for k in 0..super::param::GROUPS {
                let found: Option<usize> = self.params[i]
                    .group(k)
                    .iter()
                    .position(|q| q.a as i32 == i32::from(x.src) && self.pool.get(q.b) == Some(name));
                if let Some(j) = found {
                    hit = Some((k, j));
                    break;
                }
            }
            let (k, j): (usize, usize) = hit.ok_or(Error::Format("ainb: the linked input has no matching plug"))?;
            self.params[i].remove_plug(k, j)?;
            cut = true;
        }
        let o: usize = g * INSZ[kind];
        let rec: &mut [u8] = self.ins[kind].get_mut(o..o + INSZ[kind]).ok_or(Error::Format("ainb: input out of range"))?;
        rec[4..6].copy_from_slice(&(-1i16).to_le_bytes());
        rec[6..8].copy_from_slice(&0i16.to_le_bytes());
        rec[8..12].copy_from_slice(&CONST.to_le_bytes());
        self.set_in_val(kind, g, &val)?;
        Ok(cut)
    }

    pub fn force_bool(&mut self, i: usize, name: &str, v: bool) -> Res<bool> {
        self.force_val(i, BOOL, name, u32::from(v).to_le_bytes())
    }

    pub fn force_f32(&mut self, i: usize, name: &str, v: f32) -> Res<bool> {
        self.force_val(i, F32, name, v.to_le_bytes())
    }

    pub fn force_s32(&mut self, i: usize, name: &str, v: i32) -> Res<bool> {
        self.force_val(i, S32, name, v.to_le_bytes())
    }

    pub fn link_bool(&mut self, i: usize, name: &str, src: i16, out: i16) -> Res<()> {
        let g: usize = self.find_in(i, BOOL, name).ok_or(Error::Format("ainb: the element has no such input"))?;
        let x: super::Input = self.input(BOOL, g).ok_or(Error::Format("ainb: input out of range"))?;
        if x.src != -1 {
            return Err(Error::Format("ainb: input is already linked"));
        }
        if src >= 0 {
            let out_u: u32 = u32::try_from(out).map_err(|_| Error::Format("ainb: output index out of range"))?;
            let p: &super::Param = self.params.get(src as usize).ok_or(Error::Format("ainb: output element out of range"))?;
            if out_u >= p.ioe[BOOL][3] {
                return Err(Error::Format("ainb: output index out of range"));
            }
            let out_off: usize = (p.ioe[BOOL][2] + out_u) as usize * OUTSZ[BOOL];
            let out_rec: &mut [u8] = self.outs[BOOL].get_mut(out_off..out_off + OUTSZ[BOOL]).ok_or(Error::Format("ainb: output out of range"))?;
            let word: u32 = u32::from_le_bytes([out_rec[0], out_rec[1], out_rec[2], out_rec[3]]) | LINKED;
            out_rec.copy_from_slice(&word.to_le_bytes());
        }
        let b: u32 = self.pool.add(name);
        self.params[i].add_plug(0, 0, super::Plug { a: src as u32, b, extra: vec![0; 8] })?;
        let o: usize = g * INSZ[BOOL];
        let rec: &mut [u8] = self.ins[BOOL].get_mut(o..o + INSZ[BOOL]).ok_or(Error::Format("ainb: input out of range"))?;
        rec[4..6].copy_from_slice(&src.to_le_bytes());
        rec[6..8].copy_from_slice(&out.to_le_bytes());
        rec[8..12].copy_from_slice(&0u32.to_le_bytes());
        if src >= 0 && self.query_pos(src as usize).is_some() {
            let mut want: Vec<u16> = Vec::new();
            for k in 0..6 {
                for gid in self.input_ids(i, k) {
                    if let Some(inp) = self.input(k, gid)
                        && inp.src >= 0
                        && let Some(pos) = self.query_pos(inp.src as usize)
                        && !want.contains(&(pos as u16))
                    {
                        want.push(pos as u16);
                    }
                }
            }
            let qs: usize = u16::from_le_bytes([self.els[i][0x24], self.els[i][0x25]]) as usize;
            let qn: usize = u16::from_le_bytes([self.els[i][0x26], self.els[i][0x27]]) as usize;
            if want.len() <= qn {
                for (idx, &qp) in want.iter().enumerate() {
                    let qoff: usize = (qs + idx) * 4;
                    let slot: &mut [u8] = self.qids.get_mut(qoff..qoff + 4).ok_or(Error::Format("ainb: qids out of range"))?;
                    slot[0..2].copy_from_slice(&qp.to_le_bytes());
                    slot[2..4].copy_from_slice(&0u16.to_le_bytes());
                }
                self.els[i][0x26..0x28].copy_from_slice(&(want.len() as u16).to_le_bytes());
            } else {
                let base: usize = self.qids.len() / 4;
                if base > 0xffff {
                    return Err(Error::Format("ainb: query list too long"));
                }
                for &qp in &want {
                    self.qids.extend_from_slice(&qp.to_le_bytes());
                    self.qids.extend_from_slice(&0u16.to_le_bytes());
                }
                self.els[i][0x24..0x26].copy_from_slice(&(base as u16).to_le_bytes());
                self.els[i][0x26..0x28].copy_from_slice(&(want.len() as u16).to_le_bytes());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{node, synth};
    use super::super::{audit, Ainb, Plug};
    use super::*;

    fn flag(v: bool) -> Vec<u8> {
        u32::from(v).to_le_bytes().to_vec()
    }

    fn name_prop(a: &mut Ainb, i: usize, value: &str) {
        let pn: u32 = a.pool.add("InstanceName");
        let pv: u32 = a.pool.add(value);
        a.params[i].pe[STR] = [(a.props[STR].len() / PSZ[STR]) as u32, 1];
        a.props[STR].extend_from_slice(&pn.to_le_bytes());
        a.props[STR].extend_from_slice(&0u32.to_le_bytes());
        a.props[STR].extend_from_slice(&pv.to_le_bytes());
    }

    fn link(a: &mut Ainb, i: usize, name: &str, src: i16, plug: i16) {
        let g: usize = a.find_in(i, BOOL, name).unwrap();
        let o: usize = g * INSZ[BOOL];
        a.ins[BOOL][o + 4..o + 6].copy_from_slice(&src.to_le_bytes());
        a.ins[BOOL][o + 6..o + 8].copy_from_slice(&plug.to_le_bytes());
        a.ins[BOOL][o + 8..o + 12].copy_from_slice(&0u32.to_le_bytes());
    }

    #[test]
    fn the_sword_patch_points_the_step_input_of_the_draw_gate_at_the_press() {
        use crate::door_open as d;
        let mut a: Ainb = synth();
        let att: usize = node(&mut a, d::ATTENTION, 0, &[]);
        name_prop(&mut a, att, d::SWORD);
        let cn: Vec<u8> = a.pool.add(d::CHALLENGE).to_le_bytes().to_vec();
        let sn: Vec<u8> = a.pool.add(d::STEP).to_le_bytes().to_vec();
        let chk: usize = node(&mut a, d::STEP_CHECK, 0, &[(STR, "ChallengeName", cn), (STR, "ChallengeStepName", sn)]);
        let and: usize = node(&mut a, "OperateAND", 0, &[(BOOL, "BoolMulti", flag(false))]);
        link(&mut a, and, "BoolMulti", -100, 2);
        for (n, p) in [(chk as u16, 2u16), (att as u16, 2u16)] {
            a.multi.extend_from_slice(&n.to_le_bytes());
            a.multi.extend_from_slice(&p.to_le_bytes());
            a.multi.extend_from_slice(&0u32.to_le_bytes());
        }
        let req: usize = node(&mut a, d::REQUEST, 0, &[(BOOL, "EventRequestTrigger", flag(false))]);
        name_prop(&mut a, req, d::DRAW);
        link(&mut a, req, "EventRequestTrigger", and as i16, 1);
        assert_eq!(d::multi_entry(&a, 0), Some((chk as u16, 2)));
        d::patch_sword(&mut a).unwrap();
        assert_eq!(d::multi_entry(&a, 0), Some((att as u16, 2)));
        assert_eq!(d::multi_entry(&a, 1), Some((att as u16, 2)));
        assert!(d::patch_sword(&mut a).is_err());
        let b: Vec<u8> = a.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert_eq!(d::multi_entry(&c, 0), Some((att as u16, 2)));
        let mut plain: Ainb = synth();
        assert!(d::patch_sword(&mut plain).is_err());
    }

    #[test]
    fn the_pedestal_patch_keeps_the_adult_sword_alive() {
        use crate::door_open as d;
        let mut a: Ainb = synth();
        let src: usize = node(&mut a, "InvBool.module", 0, &[]);
        let x: usize = node(&mut a, d::ATTENTION, 0, &[(BOOL, "Logic_Create", flag(true)), (BOOL, "Logic_Delete", flag(false))]);
        name_prop(&mut a, x, d::ADULT_SWORD);
        link(&mut a, x, "Logic_Delete", src as i16, 0);
        let b: u32 = a.pool.add("Logic_Delete");
        a.params[x].add_plug(0, 0, Plug { a: src as u32, b, extra: Vec::new() }).unwrap();
        d::patch_pedestal(&mut a).unwrap();
        let i = a.input(BOOL, a.find_in(x, BOOL, "Logic_Delete").unwrap()).unwrap();
        assert_eq!((i.src, i.flags, i.val), (-1, CONST, flag(false)));
        assert!(a.params[x].group(0).is_empty());
        assert!(d::patch_pedestal(&mut a).is_err());
        assert!(audit(&a).is_empty());
    }

    #[test]
    fn the_door_patch_turns_linked_inputs_into_constants_and_drops_their_plugs() {
        let mut a: Ainb = synth();
        let src: usize = node(&mut a, "Source", 0, &[]);
        let x: usize = node(
            &mut a,
            crate::door_open::GATE,
            0,
            &[(BOOL, "isOpen", flag(false)), (BOOL, "IsSkipAnim", flag(false)), (BOOL, "isClose", flag(true))],
        );
        let pn: u32 = a.pool.add("InstanceName");
        let pv: u32 = a.pool.add(crate::door_open::DOOR);
        a.params[x].pe[STR] = [(a.props[STR].len() / PSZ[STR]) as u32, 1];
        a.props[STR].extend_from_slice(&pn.to_le_bytes());
        a.props[STR].extend_from_slice(&0u32.to_le_bytes());
        a.props[STR].extend_from_slice(&pv.to_le_bytes());
        for name in crate::door_open::INPUTS {
            let g: usize = a.find_in(x, BOOL, name).unwrap();
            let o: usize = g * INSZ[BOOL];
            a.ins[BOOL][o + 4..o + 6].copy_from_slice(&(src as i16).to_le_bytes());
            a.ins[BOOL][o + 6..o + 8].copy_from_slice(&1i16.to_le_bytes());
            a.ins[BOOL][o + 8..o + 12].copy_from_slice(&0u32.to_le_bytes());
            let b: u32 = a.pool.add(name);
            let n: usize = a.params[x].group(0).len();
            a.params[x].add_plug(0, n, Plug { a: src as u32, b, extra: Vec::new() }).unwrap();
        }
        assert_eq!(a.params[x].group(0).len(), 2);
        assert_eq!(crate::door_open::door_element(&a), Some(x));
        assert_eq!(crate::door_open::patch(&mut a).unwrap(), 2);
        assert!(a.params[x].group(0).is_empty());
        for name in crate::door_open::INPUTS {
            let i = a.input(BOOL, a.find_in(x, BOOL, name).unwrap()).unwrap();
            assert_eq!(i.src, -1, "{name}");
            assert_eq!(i.flags, CONST, "{name}");
            assert_eq!(i.val, flag(true), "{name}");
        }
        assert_eq!(a.input(BOOL, a.find_in(x, BOOL, "isClose").unwrap()).unwrap().val, flag(true));
        assert!(audit(&a).is_empty());
        let b: Vec<u8> = a.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert!(crate::door_open::patch(&mut a).is_err());
        let mut plain: Ainb = synth();
        assert!(crate::door_open::patch(&mut plain).is_err());
        assert!(crate::door_open::door_element(&plain).is_none());
    }

    #[test]
    fn a_bool_input_lands_in_name_order_and_later_elements_shift() {
        let mut a: Ainb = synth();
        let x: usize = node(&mut a, "Probe", 0, &[(1, "Alpha", flag(false)), (1, "Zulu", flag(false))]);
        let y: usize = node(&mut a, "Probe2", 0, &[(1, "Other", flag(true))]);
        assert!(audit(&a).is_empty());
        assert!(a.add_bool_input(x, "Mike", true).unwrap());
        assert!(audit(&a).is_empty());
        let names: Vec<String> = a.input_ids(x, BOOL).into_iter().map(|g| a.s(a.input(BOOL, g).unwrap().name).to_string()).collect();
        assert_eq!(names, vec!["Alpha", "Mike", "Zulu"]);
        let m: usize = a.find_in(x, BOOL, "Mike").unwrap();
        assert_eq!(a.input(BOOL, m).unwrap().val, flag(true));
        assert_eq!(a.input(BOOL, a.find_in(y, BOOL, "Other").unwrap()).unwrap().val, flag(true));
        assert!(!a.add_bool_input(x, "Mike", false).unwrap());
        let b: Vec<u8> = a.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert_eq!(c.params, a.params);
        assert_eq!(c.ins, a.ins);
        assert!(audit(&c).is_empty());
    }

    #[test]
    fn link_bool_marks_source_output_and_rewires_query_list() {
        let mut a: Ainb = synth();
        let q1: usize = a.add_node(&super::super::build::Spec::query("QueryA", "q1").out(1, "Flag")).unwrap();
        let mut q2_spec: super::super::build::Spec = super::super::build::Spec::query("QueryB", "q2");
        q2_spec = q2_spec.spare(1, "Out");
        let q2: usize = a.add_node(&q2_spec).unwrap();
        let sel: usize = a
            .add_node(
                &super::super::build::Spec::composite(7, "sel")
                    .linked(1, "Input", q1, 0),
            )
            .unwrap();
        a.force_bool(sel, "Input", false).unwrap();
        a.link_bool(sel, "Input", q2 as i16, 0).unwrap();
        let out_off: usize = a.params[q2].ioe[BOOL][2] as usize * OUTSZ[BOOL];
        let w: u32 = u32::from_le_bytes(a.outs[BOOL][out_off..out_off + 4].try_into().unwrap());
        assert_ne!(w & LINKED, 0);
        let qs: usize = u16::from_le_bytes([a.els[sel][0x24], a.els[sel][0x25]]) as usize;
        let qn: usize = u16::from_le_bytes([a.els[sel][0x26], a.els[sel][0x27]]) as usize;
        assert_eq!(qn, 1);
        let qv: u16 = u16::from_le_bytes([a.qids[qs * 4], a.qids[qs * 4 + 1]]);
        assert_eq!(qv as usize, a.query_pos(q2).unwrap());
    }

    #[test]
    fn a_name_that_sorts_last_goes_to_the_end() {
        let mut a: Ainb = synth();
        let x: usize = node(&mut a, "Probe", 0, &[(1, "Logic_Create", flag(true)), (1, "RespawnTrigger", flag(false))]);
        a.add_bool_input(x, "Unlock", true).unwrap();
        let names: Vec<String> = a.input_ids(x, BOOL).into_iter().map(|g| a.s(a.input(BOOL, g).unwrap().name).to_string()).collect();
        assert_eq!(names, vec!["Logic_Create", "RespawnTrigger", "Unlock"]);
        assert!(audit(&a).is_empty());
    }

    #[test]
    fn set_bool_default_updates_linked_and_unlinked_values_without_clearing_links() {
        let mut a: Ainb = synth();
        let q: usize = a.add_node(&super::super::build::Spec::query("QueryA", "def#q").out(1, "Flag")).unwrap();
        let el: usize = a
            .add_node(
                &super::super::build::Spec::node("ActorLogicSimpleActor", "def#el")
                    .linked(1, "Logic_Create", q, 0)
                    .idle(1, "Logic_Delete", flag(false)),
            )
            .unwrap();
        let plugs_before: Vec<Plug> = a.params[el].group(0).to_vec();
        let qids_before: Vec<u8> = a.qids.clone();
        assert!(a.set_bool_default(el, "Logic_Create", true).unwrap());
        let g: usize = a.find_in(el, BOOL, "Logic_Create").unwrap();
        let x: super::super::Input = a.input(BOOL, g).unwrap();
        assert_eq!((x.src, x.plug, x.flags, x.val), (q as i16, 0, 0, flag(true)));
        assert_eq!(a.params[el].group(0), plugs_before.as_slice());
        assert_eq!(a.qids, qids_before);
        assert!(!a.set_bool_default(el, "Logic_Create", true).unwrap());
        assert!(a.set_bool_default(el, "Logic_Create", false).unwrap());
        assert_eq!(a.input(BOOL, g).unwrap().val, flag(false));
        assert!(a.set_bool_default(el, "Logic_Create", true).unwrap());
        assert!(a.set_bool_default(el, "Logic_Delete", true).unwrap());
        let gd: usize = a.find_in(el, BOOL, "Logic_Delete").unwrap();
        let xd: super::super::Input = a.input(BOOL, gd).unwrap();
        assert_eq!((xd.src, xd.flags, xd.val), (-1, CONST, flag(true)));
        assert!(audit(&a).is_empty());
        let b: Vec<u8> = a.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        let xc: super::super::Input = c.input(BOOL, c.find_in(el, BOOL, "Logic_Create").unwrap()).unwrap();
        assert_eq!((xc.src, xc.plug, xc.flags, xc.val), (q as i16, 0, 0, flag(true)));
        assert!(a.set_bool_default(el, "Missing", true).is_err());
        assert!(a.set_bool_default(a.els.len(), "Logic_Create", true).is_err());
    }
}
