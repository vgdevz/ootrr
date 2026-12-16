use crate::byml::{Byml, Node};
use crate::difficulty::respawn::{CELL, CELLS};
use crate::error::{Error, Res};
use crate::qol::{edit_plain, Have};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const FILE: &str = "System/CombinationDataTableData/Redead_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const DELAY_FRAMES: f32 = 150.0;
pub const DELAY_KEY: &str = "DelayFinalDeathProceduresFrames";
pub const IS_DELAY_KEY: &str = "IsDelayFinalDeathProcedures";
pub const WAIT_SIGNAL_KEY: &str = "IsWaitForSignal";
pub const NOTE: &str = "ReDeads and Gibdos finish dying after about 5 seconds instead of waiting 30 seconds on the floor.";

pub fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let cell: &mut Node = y
        .root
        .get_mut(CELLS)
        .and_then(|c| c.get_mut(CELL))
        .ok_or(Error::Format("fast redead: the redead death table has no LifeDepleted cell"))?;
    if !cell.set(DELAY_KEY, Node::F32(DELAY_FRAMES))
        || !cell.set(IS_DELAY_KEY, Node::Bool(true))
        || !cell.set(WAIT_SIGNAL_KEY, Node::Bool(false))
    {
        return Err(Error::Format("fast redead: the redead LifeDepleted cell is not a map"));
    }
    y.write()
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    Ok(vec![edit_plain(rf, have, FILE, patch)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::{self, gates, respawn, swap_mix, Opts};
    use crate::sarc;

    const ALWAYS_RESPAWN_FILE: &str = "System/CombinationDataTableData/Redead_AlwaysRespawn_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";

    fn romfs() -> Option<Romfs> {
        let p: String = std::env::var("OOTRR_ROMFS").ok()?;
        let r: std::path::PathBuf = std::path::PathBuf::from(p);
        r.is_dir().then(|| Romfs::open(&r).unwrap())
    }

    fn make_table(delay: f32, is_delay: bool, wait: bool) -> Vec<u8> {
        let cell: Node = Node::Map(vec![
            ("$type".to_string(), Node::Str(respawn::CELL_TYPE.to_string())),
            (DELAY_KEY.to_string(), Node::F32(delay)),
            (IS_DELAY_KEY.to_string(), Node::Bool(is_delay)),
            (WAIT_SIGNAL_KEY.to_string(), Node::Bool(wait)),
            (respawn::KEPT.to_string(), Node::Bool(true)),
        ]);
        let cells: Node = Node::Map(vec![(CELL.to_string(), cell)]);
        let y: Byml = Byml {
            root: Node::Map(vec![("$parent".to_string(), Node::Str("Work/Parent.gyml".to_string())), (CELLS.to_string(), cells)]),
            version: 7,
            big: false,
        };
        y.write().unwrap()
    }

    #[test]
    fn patch_shortens_delay_clears_signal_wait_and_is_idempotent() {
        let raw: Vec<u8> = make_table(900.0, false, true);
        let out: Vec<u8> = patch(&raw).unwrap();
        let y: Byml = Byml::parse(&out).unwrap();
        let cell: &Node = y.root.get(CELLS).unwrap().get(CELL).unwrap();
        assert_eq!(cell.get(DELAY_KEY), Some(&Node::F32(DELAY_FRAMES)));
        assert_eq!(cell.get(IS_DELAY_KEY), Some(&Node::Bool(true)));
        assert_eq!(cell.get(WAIT_SIGNAL_KEY), Some(&Node::Bool(false)));
        assert_eq!(cell.get(respawn::KEPT), Some(&Node::Bool(true)));
        assert_eq!(patch(&out).unwrap(), out);
    }

    #[test]
    fn patch_composes_with_respawn_in_either_order() {
        let raw: Vec<u8> = make_table(900.0, false, true);
        let a: Vec<u8> = patch(&respawn::always(&raw).unwrap()).unwrap();
        let b: Vec<u8> = respawn::always(&patch(&raw).unwrap()).unwrap();
        for buf in [&a, &b] {
            let y: Byml = Byml::parse(buf).unwrap();
            let cell: &Node = y.root.get(CELLS).unwrap().get(CELL).unwrap();
            assert_eq!(cell.get(DELAY_KEY), Some(&Node::F32(DELAY_FRAMES)));
            assert_eq!(cell.get(IS_DELAY_KEY), Some(&Node::Bool(true)));
            assert_eq!(cell.get(WAIT_SIGNAL_KEY), Some(&Node::Bool(false)));
            assert_eq!(cell.get(respawn::KEPT), Some(&Node::Bool(false)));
            assert_eq!(cell.get(respawn::SAVED), Some(&Node::Bool(false)));
        }
    }

    #[test]
    fn patch_rejects_table_without_life_depleted_cell() {
        let y: Byml = Byml { root: Node::Map(vec![(CELLS.to_string(), Node::Map(Vec::new()))]), version: 7, big: false };
        let raw: Vec<u8> = y.write().unwrap();
        assert!(patch(&raw).is_err());
    }

    #[test]
    fn vanilla_redead_table_patches_cleanly_and_covers_redead_variants_and_gibdo() {
        let Some(mut rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read(FILE).unwrap();
        let before: Byml = Byml::parse(&raw).unwrap();
        let bcell: &Node = before.root.get(CELLS).unwrap().get(CELL).unwrap();
        assert_eq!(bcell.get(DELAY_KEY), Some(&Node::F32(900.0)));
        assert_eq!(bcell.get(IS_DELAY_KEY), Some(&Node::Bool(false)));
        assert_eq!(bcell.get(WAIT_SIGNAL_KEY), Some(&Node::Bool(true)));

        let out: Vec<u8> = patch(&raw).unwrap();
        let after: Byml = Byml::parse(&out).unwrap();
        let acell: &Node = after.root.get(CELLS).unwrap().get(CELL).unwrap();
        assert_eq!(acell.get(DELAY_KEY), Some(&Node::F32(DELAY_FRAMES)));
        assert_eq!(acell.get(IS_DELAY_KEY), Some(&Node::Bool(true)));
        assert_eq!(acell.get(WAIT_SIGNAL_KEY), Some(&Node::Bool(false)));
        assert_eq!(acell.get(respawn::KEPT), Some(&Node::Bool(true)));
        assert_eq!(acell.get("IsEmitDeathEffect"), Some(&Node::Bool(true)));

        let ar_raw: Vec<u8> = rf.read(ALWAYS_RESPAWN_FILE).unwrap();
        let ar: Byml = Byml::parse(&ar_raw).unwrap();
        assert_eq!(
            ar.root.get("$parent").and_then(|v| v.as_str()),
            Some("Work/System/CombinationDataTableData/Redead_game__death__DeathReasonProcedures.pp__CombinationDataTableData.gyml")
        );
        let ar_cell: &Node = ar.root.get(CELLS).unwrap().get(CELL).unwrap();
        assert_eq!(ar_cell.get(DELAY_KEY), None);
        assert_eq!(ar_cell.get(IS_DELAY_KEY), None);
        assert_eq!(ar_cell.get(WAIT_SIGNAL_KEY), None);

        for pack_path in [
            "Pack/Actor/Enemy_ReDead.pack.zs",
            "Pack/Actor/Enemy_ReDead_AlwaysRespawn.pack.zs",
            "Pack/Actor/Enemy_ReDead_ClimaxOnly.pack.zs",
            "Pack/Actor/Enemy_Gibdo.pack.zs",
        ] {
            let raw_pack: Vec<u8> = rf.read_zs(pack_path).unwrap();
            let entries: Vec<sarc::Entry> = sarc::parse(&raw_pack).unwrap();
            assert!(
                entries.iter().all(|e| !e.name.contains("DeathReasonProcedures")),
                "{pack_path} embeds a copy of DeathReasonProcedures"
            );
            let dp: &sarc::Entry = entries
                .iter()
                .find(|e| e.name == "Component/DeathParam/Enemy_ReDead.game__component__DeathParam.bgyml")
                .unwrap_or_else(|| panic!("{pack_path} lacks Enemy_ReDead DeathParam"));
            let dpy: Byml = Byml::parse(&dp.data).unwrap();
            assert_eq!(
                dpy.root.get("DeathProcedures").and_then(|v| v.as_str()),
                Some("Work/System/CombinationDataTableData/Redead_game__death__DeathReasonProcedures.pp__CombinationDataTableData.gyml")
            );
        }
    }

    #[test]
    fn difficulty_stage_emits_fast_redead_only_when_enemy_placement_or_guards_active() {
        let Some(mut rf) = romfs() else { return };
        let empty = |_: &str| -> Option<Vec<u8>> { None };

        let off: Vec<Out> = difficulty::stage(&mut rf, &Opts::default(), &empty, "seed").unwrap();
        assert!(off.iter().all(|o| o.path != FILE));

        let with_gates: Opts = Opts { gates: true, entrances: gates::Shuffle::Off, ..Opts::default() };
        let g_outs: Vec<Out> = difficulty::stage(&mut rf, &with_gates, &empty, "seed").unwrap();
        let g_out: &Out = g_outs.iter().find(|o| o.path == FILE).expect("gates build must stage fast redead");
        let gy: Byml = Byml::parse(&g_out.z).unwrap();
        assert_eq!(gy.root.get(CELLS).unwrap().get(CELL).unwrap().get(DELAY_KEY), Some(&Node::F32(DELAY_FRAMES)));

        let with_mix: Opts = Opts { mix: swap_mix::Mix::Shuffle, respawn: true, ..Opts::default() };
        let m_outs: Vec<Out> = difficulty::stage(&mut rf, &with_mix, &empty, "seed").unwrap();
        let m_out: &Out = m_outs.iter().find(|o| o.path == FILE).expect("mix+respawn build must stage fast redead");
        let my: Byml = Byml::parse(&m_out.z).unwrap();
        let mcell: &Node = my.root.get(CELLS).unwrap().get(CELL).unwrap();
        assert_eq!(mcell.get(DELAY_KEY), Some(&Node::F32(DELAY_FRAMES)));
        assert_eq!(mcell.get(IS_DELAY_KEY), Some(&Node::Bool(true)));
        assert_eq!(mcell.get(WAIT_SIGNAL_KEY), Some(&Node::Bool(false)));
        assert_eq!(mcell.get(respawn::KEPT), Some(&Node::Bool(false)));
    }
}
