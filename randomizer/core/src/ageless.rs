pub mod anim;
pub mod equip;
#[cfg(test)]
mod logic;
pub mod player;
pub mod pouch;
pub mod utility;

use std::path::Path as P;

use crate::error::Res;
use crate::romfs::Romfs;
use crate::settings::{Setting, Settings};
use crate::staging::Out;

pub const NOTE: &str = "Ageless items are enabled. Child and Adult Link can equip and use the selected cross-age items, and the logic accounts for them.";

pub const KOKIRI_SWORD: &str = "ageless_kokiri_sword";
pub const MASTER_SWORD: &str = "ageless_master_sword";
pub const GIANTS_KNIFE: &str = "ageless_giants_knife";
pub const BIGGORON_SWORD: &str = "ageless_biggoron_sword";
pub const DEKU_SHIELD: &str = "ageless_deku_shield";
pub const HYLIAN_SHIELD: &str = "ageless_hylian_shield";
pub const STICKS: &str = "ageless_sticks";
pub const BOOMERANG: &str = "ageless_boomerang";
pub const HAMMER: &str = "ageless_hammer";
pub const HOOKSHOT: &str = "ageless_hookshot";
pub const SLINGSHOT: &str = "ageless_slingshot";
pub const BOW: &str = "ageless_bow";
pub const STRENGTH: &str = "ageless_strength";

pub const KOKIRI_SWORD_NUM: u16 = 630;
pub const MASTER_SWORD_NUM: u16 = 631;
pub const GIANTS_KNIFE_NUM: u16 = 632;
pub const BIGGORON_SWORD_NUM: u16 = 633;
pub const DEKU_SHIELD_NUM: u16 = 634;
pub const HYLIAN_SHIELD_NUM: u16 = 635;
pub const STICKS_NUM: u16 = 641;
pub const BOOMERANG_NUM: u16 = 642;
pub const HAMMER_NUM: u16 = 643;
pub const HOOKSHOT_NUM: u16 = 644;
pub const SLINGSHOT_NUM: u16 = 645;
pub const BOW_NUM: u16 = 646;
pub const STRENGTH_NUM: u16 = 647;

pub const ALL_IDS: [&str; 13] = [
    KOKIRI_SWORD,
    MASTER_SWORD,
    GIANTS_KNIFE,
    BIGGORON_SWORD,
    DEKU_SHIELD,
    HYLIAN_SHIELD,
    STICKS,
    BOOMERANG,
    HAMMER,
    HOOKSHOT,
    SLINGSHOT,
    BOW,
    STRENGTH,
];

pub const SWORD_IDS: [&str; 4] = [KOKIRI_SWORD, MASTER_SWORD, GIANTS_KNIFE, BIGGORON_SWORD];
pub const SHIELD_IDS: [&str; 2] = [DEKU_SHIELD, HYLIAN_SHIELD];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opts {
    pub kokiri_sword: bool,
    pub master_sword: bool,
    pub giants_knife: bool,
    pub biggoron_sword: bool,
    pub deku_shield: bool,
    pub hylian_shield: bool,
    pub sticks: bool,
    pub boomerang: bool,
    pub hammer: bool,
    pub hookshot: bool,
    pub slingshot: bool,
    pub bow: bool,
    pub strength: bool,
}

impl Opts {
    pub fn all() -> Opts {
        Opts {
            kokiri_sword: true,
            master_sword: true,
            giants_knife: true,
            biggoron_sword: true,
            deku_shield: true,
            hylian_shield: true,
            sticks: true,
            boomerang: true,
            hammer: true,
            hookshot: true,
            slingshot: true,
            bow: true,
            strength: true,
        }
    }

    pub fn any(&self) -> bool {
        self.kokiri_sword
            || self.master_sword
            || self.giants_knife
            || self.biggoron_sword
            || self.deku_shield
            || self.hylian_shield
            || self.sticks
            || self.boomerang
            || self.hammer
            || self.hookshot
            || self.slingshot
            || self.bow
            || self.strength
    }

    pub fn child_needs_adult_anims(&self) -> bool {
        self.master_sword
            || self.giants_knife
            || self.biggoron_sword
            || self.hylian_shield
            || self.hammer
            || self.hookshot
            || self.bow
            || self.strength
    }

    pub fn adult_needs_child_anims(&self) -> bool {
        self.kokiri_sword || self.deku_shield || self.sticks || self.boomerang || self.slingshot
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        let pairs: [(&'static str, bool); 13] = [
            (KOKIRI_SWORD, self.kokiri_sword),
            (MASTER_SWORD, self.master_sword),
            (GIANTS_KNIFE, self.giants_knife),
            (BIGGORON_SWORD, self.biggoron_sword),
            (DEKU_SHIELD, self.deku_shield),
            (HYLIAN_SHIELD, self.hylian_shield),
            (STICKS, self.sticks),
            (BOOMERANG, self.boomerang),
            (HAMMER, self.hammer),
            (HOOKSHOT, self.hookshot),
            (SLINGSHOT, self.slingshot),
            (BOW, self.bow),
            (STRENGTH, self.strength),
        ];
        for (k, on) in pairs {
            if on {
                out.push((k, "true"));
            }
        }
        out
    }
}

pub fn settings() -> Vec<Setting> {
    vec![
        Setting::toggle(KOKIRI_SWORD_NUM, KOKIRI_SWORD, "world", "Ageless Kokiri Sword", false)
            .tip("Adult Link can equip and use the Kokiri Sword."),
        Setting::toggle(MASTER_SWORD_NUM, MASTER_SWORD, "world", "Ageless Master Sword", false)
            .tip("Child Link can equip and use the Master Sword."),
        Setting::toggle(GIANTS_KNIFE_NUM, GIANTS_KNIFE, "world", "Ageless Giant's Knife", false)
            .tip("Child Link can equip and use the Giant's Knife."),
        Setting::toggle(BIGGORON_SWORD_NUM, BIGGORON_SWORD, "world", "Ageless Biggoron's Sword", false)
            .tip("Child Link can equip and use Biggoron's Sword."),
        Setting::toggle(DEKU_SHIELD_NUM, DEKU_SHIELD, "world", "Ageless Deku Shield", false)
            .tip("Adult Link can equip and use the Deku Shield."),
        Setting::toggle(HYLIAN_SHIELD_NUM, HYLIAN_SHIELD, "world", "Ageless Hylian Shield", false)
            .tip("Child Link holds the Hylian Shield upright on his arm like Adult Link instead of crouching under it, and logic counts Child Link as shielded with it."),
        Setting::toggle(STICKS_NUM, STICKS, "world", "Ageless Sticks", false)
            .tip("Adult Link can equip and use Deku Sticks."),
        Setting::toggle(BOOMERANG_NUM, BOOMERANG, "world", "Ageless Boomerang", false)
            .tip("Adult Link can equip and use the Boomerang. Contains minor video and audio FX bugs."),
        Setting::toggle(HAMMER_NUM, HAMMER, "world", "Ageless Hammer", false)
            .tip("Child Link can equip and use the Megaton Hammer. Contains minor video and audio FX bugs."),
        Setting::toggle(HOOKSHOT_NUM, HOOKSHOT, "world", "Ageless Hookshot", false)
            .tip("Child Link can equip and use the Hookshot and Longshot. Contains minor video and audio FX bugs."),
        Setting::toggle(SLINGSHOT_NUM, SLINGSHOT, "world", "Ageless Slingshot", false)
            .tip("Adult Link can equip and use the Fairy Slingshot."),
        Setting::toggle(BOW_NUM, BOW, "world", "Ageless Bow", false)
            .tip("Child Link can equip and use the Fairy Bow and elemental arrows. Contains minor video and audio FX bugs."),
        Setting::toggle(STRENGTH_NUM, STRENGTH, "world", "Ageless Strength", false)
            .tip("Child Link can use the Silver and Golden Gauntlets, and Adult Link can use the Goron's Bracelet. Some world rules still check strength directly, so logic may stay slightly stricter. Contains minor video and audio FX bugs."),
    ]
}

fn flag(s: &Settings, id: &str, bad: &mut Vec<String>) -> bool {
    match s.flag(id) {
        Ok(v) => v,
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    }
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Opts {
    Opts {
        kokiri_sword: flag(s, KOKIRI_SWORD, bad),
        master_sword: flag(s, MASTER_SWORD, bad),
        giants_knife: flag(s, GIANTS_KNIFE, bad),
        biggoron_sword: flag(s, BIGGORON_SWORD, bad),
        deku_shield: flag(s, DEKU_SHIELD, bad),
        hylian_shield: flag(s, HYLIAN_SHIELD, bad),
        sticks: flag(s, STICKS, bad),
        boomerang: flag(s, BOOMERANG, bad),
        hammer: flag(s, HAMMER, bad),
        hookshot: flag(s, HOOKSHOT, bad),
        slingshot: flag(s, SLINGSHOT, bad),
        bow: flag(s, BOW, bad),
        strength: flag(s, STRENGTH, bad),
    }
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, o: &Opts, master_sword_item: bool) -> Res<()> {
    if !o.any() {
        return Ok(());
    }
    pouch::stage(rf, late, work, o, master_sword_item)?;
    player::stage(rf, late, work, o)?;
    anim::stage(rf, late, o)?;
    equip::stage(rf, late, work, o)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_opts_are_all_off() {
        let o: Opts = Opts::default();
        assert!(!o.any());
        assert!(o.logic().is_empty());
    }

    #[test]
    fn all_opts_emit_all_logic_flags() {
        let o: Opts = Opts::all();
        assert!(o.any());
        assert_eq!(o.logic().len(), ALL_IDS.len());
        for (k, v) in o.logic() {
            assert_eq!(v, "true");
            assert!(ALL_IDS.contains(&k));
        }
    }

    #[test]
    fn tooltips_follow_project_rules() {
        for s in settings() {
            assert!(!s.tip.is_empty() && s.tip.ends_with('.'), "{}: {}", s.id, s.tip);
            assert!(!s.tip.contains(';') && !s.tip.contains('\u{2014}'), "{}: {}", s.id, s.tip);
        }
    }

    #[test]
    fn full_seed_build_with_all_ageless_items_succeeds() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for id in ALL_IDS {
            s.set(id, crate::settings::Value::Bool(true)).unwrap();
        }
        s.set(crate::sot_swap::SETTING, crate::settings::Value::Bool(true)).unwrap();
        s.set(crate::master_sword::SETTING, crate::settings::Value::Bool(true)).unwrap();
        let g: crate::slice::Generated = crate::slice::generate::generate_data(&d, &s, "ageless-all", &crate::slice::GenOpts::default()).unwrap();
        let load: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-ageless-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let built: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, P::new(&root), &load, "ageless-all").unwrap();
        let out: std::path::PathBuf = built.root.join("romfs");
        for f in [
            pouch::POUCH_TABLE,
            player::CHILD_PACK,
            player::ADULT_PACK,
            player::BASE_PACK,
            anim::CHILD_AGELESS_PATH,
            anim::CHILD_AGELESS_02_PATH,
            anim::ADULT_AGELESS_PATH,
            crate::pickup_pack::rows::POUCH_INFO,
            crate::pickup_pack::rows::ACTOR_INFO,
            "Pack/Actor/Weapon_Shield_Deku.pack.zs",
            "Pack/Actor/Weapon_Shield_Hylian.pack.zs",
            "Pack/Actor/Weapon_Sword_Biggoron.pack.zs",
            "Pack/Actor/Weapon_Sword_Giant.pack.zs",
            "Pack/Actor/Weapon_Boomerang.pack.zs",
            "Pack/Actor/NormalArrow.pack.zs",
            "Pack/Actor/Item_Sword_Master.pack.zs",
            "Pack/Actor/Armor_Adult_Gauntlet_Silver.pack.zs",
            "Pack/Actor/Armor_Adult_Gauntlet_Gold.pack.zs",
            crate::rsizetable::TABLE_PATH,
        ] {
            let p: std::path::PathBuf = f.split('/').fold(out.clone(), |a, x| a.join(x));
            assert!(p.is_file(), "missing {f}");
        }
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let rst_p: std::path::PathBuf = crate::rsizetable::TABLE_PATH.split('/').fold(out.clone(), |a, x| a.join(x));
        let rst: crate::rsizetable::Rst = crate::rsizetable::Rst::parse(&rf.zs.decompress(&std::fs::read(&rst_p).unwrap()).unwrap()).unwrap();
        for f in [anim::CHILD_AGELESS_PATH, anim::CHILD_AGELESS_02_PATH, anim::ADULT_AGELESS_PATH] {
            let fp: std::path::PathBuf = f.split('/').fold(out.clone(), |a, x| a.join(x));
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&fp).unwrap()).unwrap();
            let clips: usize = crate::fres::bin::u16_at(&raw, 0xe2).unwrap() as usize;
            let budget: usize = rst.get(f).unwrap() as usize;
            assert!(budget >= raw.len() + clips * 1400, "{f}: budget={budget} raw={} clips={clips}", raw.len());
        }
        let _ = std::fs::remove_dir_all(&load);
    }
}
