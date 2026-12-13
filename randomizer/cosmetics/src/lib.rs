use ootrr_game::{bfres, byml, elink, error, files, json, murmur, rng, romfs, rsizetable, sarc, tex, zs};

#[cfg(test)]
macro_rules! parts {
    ($run:ident, $($name:ident = $k:expr),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                $run($k)
            }
        )+
    };
}

pub mod battle_music;
pub mod collapse;
pub mod colors;
pub mod cosmetic;
pub mod fanfare;
pub mod hash_art;
pub mod hud_icon;
pub mod music_pack;
pub mod music_places;
pub mod sfx;
pub mod silence;
pub mod slink;
pub mod title_logo;

#[cfg(test)]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
