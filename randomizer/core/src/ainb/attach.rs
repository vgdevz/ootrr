use super::tab::PSZ;
use super::{Ainb, Attachment};
use crate::error::{Error, Res};

pub const COUNT: usize = 4;
pub const BASE: usize = 0x20;
const STR: usize = 3;

fn r16(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}

fn r32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn w32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn att_pe(t: &Attachment, k: usize) -> (u32, u32) {
    (r32(&t.blk, 4 + 8 * k), r32(&t.blk, 8 + 8 * k))
}

impl Ainb {
    pub fn att_range(&self, i: usize) -> (usize, usize) {
        let e: &[u8] = &self.els[i];
        (r32(e, BASE) as usize, r16(e, COUNT))
    }

    pub fn el_atts(&self, i: usize) -> Vec<usize> {
        let (b, n): (usize, usize) = self.att_range(i);
        if n == 0 {
            return Vec::new();
        }
        (b..b + n)
            .filter_map(|p| self.att_idx.get(4 * p..4 * p + 4).map(|s| r32(s, 0) as usize))
            .collect()
    }

    pub fn att_name(&self, j: usize) -> &str {
        self.atts.get(j).map_or("?", |t| self.s(r32(&t.hdr, 0)))
    }

    pub fn node_props_end(&self, k: usize) -> usize {
        let held: usize = self.atts.iter().map(|t| att_pe(t, k).1 as usize).sum();
        (self.props[k].len() / PSZ[k]).saturating_sub(held)
    }

    pub fn put_props(&mut self, k: usize, d: &[u8]) -> Res<u32> {
        if k >= 6 || d.len() % PSZ[k] != 0 {
            return Err(Error::Format("ainb: bad property records"));
        }
        let at: usize = self.node_props_end(k);
        if !d.is_empty() {
            let n: u32 = (d.len() / PSZ[k]) as u32;
            let o: usize = at * PSZ[k];
            self.props[k].splice(o..o, d.iter().copied());
            for t in &mut self.atts {
                let b: u32 = att_pe(t, k).0;
                if b as usize >= at {
                    w32(&mut t.blk, 4 + 8 * k, b + n);
                }
            }
        }
        Ok(at as u32)
    }

    pub fn copy_att(&mut self, src: &Ainb, j: usize) -> Res<usize> {
        let t: &Attachment = src.atts.get(j).ok_or(Error::Format("ainb: no such attachment"))?;
        let nm: &str = src.pool.get(r32(&t.hdr, 0)).ok_or(Error::Format("ainb: attachment name outside the pool"))?;
        let mut c: Attachment = t.clone();
        w32(&mut c.hdr, 0, self.pool.add(nm));
        for k in 0..6 {
            let (b, n): (u32, u32) = att_pe(t, k);
            let (bs, ns): (usize, usize) = (b as usize, n as usize);
            let mut d: Vec<u8> = src.props[k].get(bs * PSZ[k]..(bs + ns) * PSZ[k]).ok_or(Error::Format("ainb: attachment property range out of bounds"))?.to_vec();
            for r in d.chunks_mut(PSZ[k]) {
                let pn: &str = src.pool.get(r32(r, 0)).ok_or(Error::Format("ainb: property name outside the pool"))?;
                w32(r, 0, self.pool.add(pn));
                if k == STR {
                    let pv: &str = src.pool.get(r32(r, 8)).ok_or(Error::Format("ainb: property value outside the pool"))?;
                    w32(r, 8, self.pool.add(pv));
                }
            }
            w32(&mut c.blk, 4 + 8 * k, (self.props[k].len() / PSZ[k]) as u32);
            self.props[k].extend(d);
        }
        self.atts.push(c);
        Ok(self.atts.len() - 1)
    }

    pub fn att_str(&self, j: usize, name: &str) -> Option<&str> {
        let t: &Attachment = self.atts.get(j)?;
        let (b, n): (u32, u32) = att_pe(t, STR);
        let (bs, ns): (usize, usize) = (b as usize, n as usize);
        (bs..bs + ns).find_map(|g| {
            let e: &[u8] = self.props[STR].get(g * PSZ[STR]..(g + 1) * PSZ[STR])?;
            if self.s(r32(e, 0)) != name {
                return None;
            }
            Some(self.s(r32(e, 8)))
        })
    }

    pub fn set_att_str(&mut self, j: usize, name: &str, v: &str) -> Res<()> {
        let t: &Attachment = self.atts.get(j).ok_or(Error::Format("ainb: no such attachment"))?;
        let (b, n): (u32, u32) = att_pe(t, STR);
        let (bs, ns): (usize, usize) = (b as usize, n as usize);
        let g: usize = (bs..bs + ns)
            .find(|&g| self.props[STR].get(g * PSZ[STR]..g * PSZ[STR] + 4).is_some_and(|e| self.s(r32(e, 0)) == name))
            .ok_or(Error::Format("ainb: the attachment has no such string property"))?;
        let w: u32 = self.pool.add(v);
        w32(&mut self.props[STR], g * PSZ[STR] + 8, w);
        Ok(())
    }

    pub fn set_el_atts(&mut self, i: usize, ids: &[usize]) -> Res<()> {
        if i >= self.els.len() || ids.len() > 0xffff || ids.iter().any(|&j| j >= self.atts.len()) {
            return Err(Error::Format("ainb: bad attachment list"));
        }
        if self.att_range(i).1 != 0 {
            return Err(Error::Format("ainb: the element already has attachments"));
        }
        if ids.is_empty() {
            return Ok(());
        }
        if (i + 1..self.els.len()).any(|x| self.att_range(x).1 > 0) {
            return Err(Error::Format("ainb: a later element already has attachments"));
        }
        if self.att_idx.len() % 4 != 0 {
            return Err(Error::Format("ainb: bad attachment index list"));
        }
        let b: usize = self.att_idx.len() / 4;
        for &j in ids {
            self.att_idx.extend_from_slice(&(j as u32).to_le_bytes());
        }
        let e: &mut [u8] = &mut self.els[i];
        e[COUNT..COUNT + 2].copy_from_slice(&(ids.len() as u16).to_le_bytes());
        w32(e, BASE, b as u32);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{audit, graft};
    use super::super::tests::synth;
    use super::*;
    use crate::murmur::murmur3_32;

    fn make_att(a: &mut Ainb, name: &str, prop: &str, val: &str) -> usize {
        let mut hdr: [u8; 16] = [0; 16];
        let mut blk: [u8; 100] = [0; 100];
        w32(&mut hdr, 0, a.pool.add(name));
        w32(&mut hdr, 12, murmur3_32(name.as_bytes(), 0));
        for k in 0..6 {
            w32(&mut blk, 4 + 8 * k, (a.props[k].len() / PSZ[k]) as u32);
        }
        w32(&mut blk, 8 + 8 * STR, 1);
        let nm: u32 = a.pool.add(prop);
        let pv: u32 = a.pool.add(val);
        let mut r: Vec<u8> = Vec::with_capacity(PSZ[STR]);
        r.extend_from_slice(&nm.to_le_bytes());
        r.extend_from_slice(&0u32.to_le_bytes());
        r.extend_from_slice(&pv.to_le_bytes());
        a.props[STR].extend(r);
        a.atts.push(Attachment { hdr, blk });
        a.atts.len() - 1
    }

    #[test]
    fn an_attachment_round_trips_and_new_node_properties_go_before_it() {
        let mut a: Ainb = synth();
        let j: usize = make_att(&mut a, "ListenerChangePresetAttachment", "PresetName", "Normal");
        a.set_el_atts(1, &[j]).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let b: Vec<u8> = a.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!((&c.att_idx, &c.params, &c.props), (&a.att_idx, &a.params, &a.props));
        assert_eq!(c.atts.len(), a.atts.len());
        assert_eq!((&c.atts[j].hdr[..4], &c.atts[j].hdr[8..], &c.atts[j].blk[..56]), (&a.atts[j].hdr[..4], &a.atts[j].hdr[8..], &a.atts[j].blk[..56]));
        assert_eq!(c.write().unwrap(), b);
        assert_eq!(c.el_atts(1), vec![j]);
        assert_eq!(c.att_name(j), "ListenerChangePresetAttachment");
        let before: u32 = att_pe(&c.atts[j], STR).0;
        let mut d: Ainb = c.clone();
        let at: u32 = d.put_props(STR, &d.props[STR][..PSZ[STR]].to_vec()).unwrap();
        assert_eq!(at, before);
        assert_eq!(att_pe(&d.atts[j], STR).0, before + 1);
        assert!(d.set_el_atts(1, &[j]).is_err());
        assert!(d.set_el_atts(0, &[9]).is_err());
        assert_eq!(d.att_str(j, "PresetName"), Some("Normal"));
        d.set_att_str(j, "PresetName", "Target").unwrap();
        assert_eq!(d.att_str(j, "PresetName"), Some("Target"));
        assert!(d.set_att_str(j, "Missing", "x").is_err());
        let e: Ainb = Ainb::parse(&d.write().unwrap()).unwrap();
        assert_eq!(e.att_str(j, "PresetName"), Some("Target"));
    }

    #[test]
    fn graft_copies_element_attachments_and_keeps_existing_ones() {
        let mut src: Ainb = synth();
        let sj: usize = make_att(&mut src, "ListenerChangePresetAttachment", "PresetName", "Target");
        src.set_el_atts(1, &[sj]).unwrap();
        let mut dst: Ainb = synth();
        let k0: usize = make_att(&mut dst, "ListenerChangePresetAttachment", "PresetName", "First");
        dst.set_el_atts(0, &[k0]).unwrap();
        let k1: usize = make_att(&mut dst, "ListenerChangePresetAttachment", "PresetName", "Second");
        dst.set_el_atts(1, &[k1]).unwrap();
        let out: Vec<usize> = graft(&mut dst, &src, &[1], "graft att test").unwrap();
        assert!(audit(&dst).is_empty(), "{:?}", audit(&dst));
        assert_eq!(out.len(), 1);
        let kept0: usize = dst.el_atts(0)[0];
        let kept1: usize = dst.el_atts(1)[0];
        let copied: usize = dst.el_atts(out[0])[0];
        assert_eq!(dst.att_str(kept0, "PresetName"), Some("First"));
        assert_eq!(dst.att_str(kept1, "PresetName"), Some("Second"));
        assert_eq!(dst.att_name(copied), "ListenerChangePresetAttachment");
        assert_eq!(dst.att_str(copied, "PresetName"), Some("Target"));
        dst.set_att_str(copied, "PresetName", "Edited").unwrap();
        assert_eq!(dst.att_str(kept0, "PresetName"), Some("First"));
        assert_eq!(dst.att_str(kept1, "PresetName"), Some("Second"));
        let raw: Vec<u8> = dst.write().unwrap();
        let round: Ainb = Ainb::parse(&raw).unwrap();
        assert!(audit(&round).is_empty(), "{:?}", audit(&round));
        assert_eq!(round.write().unwrap(), raw);
        assert_eq!(round.att_str(round.el_atts(out[0])[0], "PresetName"), Some("Edited"));
    }
}
