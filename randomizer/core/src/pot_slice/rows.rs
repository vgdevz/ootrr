use crate::byml::Byml;
use crate::chest_slot::LIST;
use crate::error::Res;
use crate::flow_locations::dict_id;
use crate::pots::add_kept;
use crate::romfs::Romfs;
use crate::staging::{rewrite, Out};
use crate::zs;

/// Permanent rows for the holders that keep their item. A holder that grew back on every visit
/// saved none and gets a new one (`apply::give_one` made it its plain class).
pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, hashes: &[u64]) -> Res<()> {
    edit(rf, more, hashes, add_kept)
}

/// Permanent rows for ground spots whose actor saved none (pickups::NEW_ROWS), added when the
/// build swaps the actor for another pickup.
pub fn stage_new(rf: &mut Romfs, more: &mut Vec<Out>, hashes: &[u64]) -> Res<()> {
    edit(rf, more, hashes, add_kept)
}

/// The saved state of the gold twins: a permanent row for each revealed pickup, so a taken one
/// never returns, and the flag of each location, which a new game starts as off. A twin has no
/// row, like the `_Respawn` pots of the game, so breaking it saves nothing.
pub fn twins(y: &mut Byml, picks: &[u64], flags: &[String]) -> Res<usize> {
    let have: std::collections::HashMap<u64, i64> = crate::pot_slice::scan::resets(y);
    if let Some(h) = picks.iter().find(|h| have.contains_key(h)) {
        return Err(crate::error::Error::Msg(format!("gold twins: the flag list already has a row for the new hash {h}")));
    }
    let n: usize = add_kept(y, picks)?;
    Ok(n + crate::ap::saved::add_bools(y, flags)?)
}

pub fn stage_twins(rf: &mut Romfs, more: &mut Vec<Out>, picks: &[u64], flags: &[String]) -> Res<()> {
    if picks.is_empty() && flags.is_empty() {
        return Ok(());
    }
    with(rf, more, |y| twins(y, picks, flags))
}

fn edit(rf: &mut Romfs, more: &mut Vec<Out>, hashes: &[u64], f: fn(&mut Byml, &[u64]) -> Res<usize>) -> Res<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    with(rf, more, |y| f(y, hashes))
}

fn with(rf: &mut Romfs, more: &mut Vec<Out>, f: impl FnOnce(&mut Byml) -> Res<usize>) -> Res<()> {
    match more.iter().position(|o| o.path == LIST) {
        Some(i) => {
            let id: Option<u32> = dict_id(&more[i].z);
            let raw: Vec<u8> = rf.zs.decompress(&more[i].z)?;
            let mut y: Byml = Byml::parse(&raw)?;
            f(&mut y)?;
            let out: Vec<u8> = y.write()?;
            more[i].new = out.len();
            more[i].z = zs::compress_raw(&out, id)?;
        }
        None => {
            let o: Out = rewrite(rf, LIST, |raw| {
                let mut y: Byml = Byml::parse(raw)?;
                f(&mut y)?;
                y.write()
            })?;
            more.push(o);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Node;
    use crate::pots::{one_time, TABLE};

    #[test]
    fn the_row_edit_makes_each_collected_row_permanent_through_the_shared_helper() {
        let row = |h: u64, t: i32| {
            Node::Map(vec![
                ("ExtraByte".to_string(), Node::I32(3)),
                ("Hash".to_string(), Node::U64(h)),
                ("ResetTypeValue".to_string(), Node::I32(t)),
                ("SaveFileIndex".to_string(), Node::I32(0)),
            ])
        };
        let data: Node = Node::Map(vec![(TABLE.to_string(), Node::Arr(vec![row(1, 88), row(2, 280), row(3, 88)]))]);
        let mut y: Byml = Byml { root: Node::Map(vec![("Data".to_string(), data)]), version: 2, big: false };
        one_time(&mut y, &[1, 2]).unwrap();
        let t: &[Node] = y.root.get("Data").unwrap().get(TABLE).unwrap().as_arr().unwrap();
        assert_eq!(t[0].get("ResetTypeValue"), Some(&Node::I32(24)));
        assert_eq!(t[1].get("ResetTypeValue"), Some(&Node::I32(24)));
        assert!(t[0].get("ExtraByte").is_none() && t[1].get("ExtraByte").is_none());
        assert_eq!(t[2].get("ResetTypeValue"), Some(&Node::I32(88)));
        assert!(t[2].get("ExtraByte").is_some());
    }
}
