use std::fs;
use std::path::Path as P;
use std::sync::Arc;

use ootrr_core::colors::{self, Colors};
use ootrr_core::cosmetic::{Cosmetics, Music};
use ootrr_core::sfx::Sfx;
use ootrr_core::error::{Error, Res};
use ootrr_core::modpack::Host;
use ootrr_core::json::{self, Json};
use ootrr_core::settings::presets::{self, Preset};
use ootrr_core::settings::seed::SeedFile;
use ootrr_core::settings::{Loaded, Settings};
use ootrr_core::slice::generate::LIMIT;
use ootrr_core::slice::watch::Live;
use ootrr_core::slice::{self, plando, scan, BuildCounts, Built, GenOpts, Generated};

use ootrr_web::game_input::{self, Found, Prepared, Source};

use crate::gen_progress;

fn arg<'a>(a: &'a [String], i: usize, what: &'static str) -> Res<&'a str> {
    a.get(i).map(|s| s.as_str()).ok_or(Error::Format(what))
}

fn resolve(t: &str) -> Res<Loaded> {
    if t.starts_with("OOTRR") {
        return Settings::decode(t);
    }
    if let Some(p) = presets::builtin()?.into_iter().find(|p| p.id == t) {
        return Ok(Loaded { settings: p.apply(&Settings::default())?, warnings: Vec::new() });
    }
    let p: &P = P::new(t);
    if !p.is_file() {
        return Err(Error::Msg(format!("{t} is not a settings string, a preset id or a file")));
    }
    let text: String = fs::read_to_string(p)?;
    let j: Json = json::parse(&text)?;
    if j.get("id").is_some() {
        let pr: Preset = presets::parse(&text)?;
        return Ok(Loaded { settings: pr.apply(&Settings::default())?, warnings: Vec::new() });
    }
    Settings::from_json(&j)
}

pub fn generate(a: &[String]) -> Res<()> {
    let s: Loaded = resolve(arg(a, 0, "missing settings string, preset id or file")?)?;
    let seed: &str = arg(a, 1, "missing seed")?;
    let out: &str = arg(a, 2, "missing out file")?;
    let mut o: GenOpts = GenOpts { extras: true, ..GenOpts::default() };
    let mut spoiler: Option<&str> = None;
    let mut race: bool = false;
    let mut i: usize = 3;
    while i < a.len() {
        match a[i].as_str() {
            "--race" => race = true,
            "--spoiler" => {
                i += 1;
                spoiler = Some(arg(a, i, "--spoiler needs a file")?);
                o.spoiler = true;
            }
            "--plando" => {
                i += 1;
                o.plando.push(plando::parse(arg(a, i, "--plando needs Location=Item")?)?);
            }
            "--plando-file" => {
                i += 1;
                let t: String = fs::read_to_string(arg(a, i, "--plando-file needs a file")?)?;
                let (items, foes): (Vec<plando::Entry>, Vec<ootrr_core::enemy_rando::swap_plando::Entry>) = plando::read_file(&t)?;
                o.plando.extend(items);
                o.enemies.extend(foes);
            }
            x if x == ootrr_core::enemy_rando::swap_plando::FLAG => {
                i += 1;
                o.enemies.push(ootrr_core::enemy_rando::swap_plando::parse(arg(a, i, "--plando-enemy needs Map:hash=Kind")?)?);
            }
            x if x == ootrr_core::giver_test::FLAG => return Err(ootrr_core::giver_test::bare_flag()),
            x if x.starts_with(&format!("{}=", ootrr_core::giver_test::FLAG)) => o.giver = Some(x[ootrr_core::giver_test::FLAG.len() + 1..].to_string()),
            other => return Err(Error::Msg(format!("unknown option {other}"))),
        }
        i += 1;
    }
    for w in &s.warnings {
        eprintln!("warning: {w}");
    }
    let live: Arc<Live> = Arc::new(Live::default());
    o.limit = Some(LIMIT);
    o.live = Some(Arc::clone(&live));
    if race && spoiler.is_some() {
        return Err(Error::Msg(ootrr_core::race::NO_SPOILER.to_string()));
    }
    let line: gen_progress::Line = gen_progress::start(live);
    if race {
        let r = ootrr_core::race::generate(&s.settings, seed, &o);
        line.stop();
        let (g, rf) = r?;
        fs::write(out, rf.to_text())?;
        print!("{}", g.report.replace(&g.seed_file.seed, &rf.seed));
        println!("race file: {out} (no spoiler log; build it with ootrr build)");
        println!("seed hash: {}", rf.icon_names().join(", "));
        return Ok(());
    }
    let r: Res<Generated> = slice::generate_with(&s.settings, seed, &o);
    line.stop();
    let g: Generated = r?;
    g.seed_file.write(P::new(out))?;
    if let (Some(p), Some(t)) = (spoiler, &g.spoiler) {
        fs::write(p, t)?;
    }
    print!("{}", g.report);
    println!("seed file: {out}");
    Ok(())
}

fn check_cosmetics(seed: &SeedFile, cos: &Cosmetics) -> Res<()> {
    let l: Loaded = seed.settings()?;
    if !cos.battle_music && l.settings.flag(ootrr_core::difficulty::NO_BOTTLES).unwrap_or(false) {
        return Err(Error::Msg("Battle music: keep Battle music on while No bottles in combat is on, so ordinary fights know you are in combat.".into()));
    }
    Ok(())
}

pub fn build(a: &[String]) -> Res<()> {
    let mut rest: Vec<String> = Vec::new();
    let mut host: Host = Host::Eden;
    let mut cos: Cosmetics = Cosmetics::default();
    let mut update: Option<String> = None;
    let mut with_update: bool = false;
    let mut i: usize = 0;
    while i < a.len() {
        if a[i] == "--update" {
            update = Some(a.get(i + 1).cloned().ok_or(Error::Format("missing folder or package after --update"))?);
            i += 2;
            continue;
        }
        if a[i] == "--include-update" {
            with_update = true;
            i += 1;
            continue;
        }
        if a[i] == "--music" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing mode after --music"))?;
            cos.music = Music::parse(v).ok_or(Error::Format("--music is off, grouped, anywhere or none"))?;
            i += 2;
            continue;
        }
        if a[i] == "--n64-rom" {
            cos.n64_rom = Some(a.get(i + 1).map(std::path::PathBuf::from).ok_or(Error::Format("missing file after --n64-rom"))?);
            i += 2;
            continue;
        }
        if a[i] == "--no-battle-music" {
            cos.battle_music = false;
            i += 1;
            continue;
        }
        if a[i] == "--no-fanfares" {
            cos.fanfares = false;
            i += 1;
            continue;
        }
        if a[i] == "--song-card" {
            cos.now_playing = true;
            i += 1;
            continue;
        }
        if a[i] == "--block-music" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing track after --block-music"))?;
            cos.music_blocked.insert(v.to_string());
            i += 2;
            continue;
        }
        if a[i] == "--custom-music" {
            cos.custom_music = Some(a.get(i + 1).map(std::path::PathBuf::from).ok_or(Error::Format("missing folder after --custom-music"))?);
            i += 2;
            continue;
        }
        if a[i] == "--sfx" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing mode after --sfx"))?;
            cos.sfx = Sfx::parse(v).ok_or(Error::Format("--sfx is off, grouped or anywhere"))?;
            i += 2;
            continue;
        }
        if a[i] == "--colors" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing mode after --colors"))?;
            cos.colors = Colors::parse(v).ok_or(Error::Format("--colors is off, custom, random or shared"))?;
            i += 2;
            continue;
        }
        if a[i] == "--no-title-logo" {
            cos.title = false;
            i += 1;
            continue;
        }
        if a[i] == "--no-hud-icon" {
            cos.icon = false;
            i += 1;
            continue;
        }
        if a[i] == "--flair" {
            cos.flair = true;
            i += 1;
            continue;
        }
        if a[i] == "--color-part" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing part=color after --color-part"))?;
            let (k, c): (&str, &str) = v.split_once('=').ok_or(Error::Format("--color-part takes part=color, as boots=#804020, used with --colors custom"))?;
            cos.parts.extend(colors::parse_picks(&[(k.to_string(), c.to_string())])?);
            i += 2;
            continue;
        }
        if a[i] == "--cosmetic-seed" {
            cos.seed = a.get(i + 1).cloned().ok_or(Error::Format("missing text after --cosmetic-seed"))?;
            i += 2;
            continue;
        }
        if a[i] == "--host" {
            let v: &str = a.get(i + 1).map(|s| s.as_str()).ok_or(Error::Format("missing host after --host"))?;
            host = Host::parse(v).ok_or(Error::Format("--host is eden, hookshot, longshot or nx2navi"))?;
            i += 2;
            continue;
        }
        rest.push(a[i].clone());
        i += 1;
    }
    let (seed, race): (SeedFile, Option<ootrr_core::race::RaceFile>) = ootrr_core::race::open(&fs::read_to_string(arg(&rest, 0, "missing seed file")?)?)?;
    check_cosmetics(&seed, &cos)?;
    // A race seed always shows its hash, which is drawn with the Randomizer line.
    let hash: Option<Vec<usize>> = race.as_ref().map(|_| ootrr_core::race::icons(&seed));
    if hash.is_some() {
        cos.title = true;
    }
    let game: &str = arg(&rest, 1, "missing romfs_root")?;
    let load: &str = arg(&rest, 2, "missing load_dir")?;
    let name: String = ootrr_core::mod_out::fill_name(arg(&rest, 3, "missing mod_name")?, &seed.seed);
    let name: &str = name.as_str();
    let source: Option<Source> = match game_input::check(P::new(game), update.as_deref().map(P::new)) {
        Found::Ok(s) => Some(s),
        Found::Refused(why) => return Err(Error::Msg(format!("game: {why}"))),
        Found::Unknown(_) if with_update => return Err(Error::Msg("--include-update needs a v1.0.0 game with a separate v1.1.1 update, or a package holding both".into())),
        Found::Unknown(_) => None,
    };
    if with_update && !source.as_ref().is_some_and(|s| s.has_update()) {
        return Err(Error::Msg("--include-update needs a separate v1.1.1 update (--update, or a package holding it)".into()));
    }
    if update.is_some() && source.as_ref().is_some_and(|s| s.update.is_none()) {
        println!("--update is not needed: the game is already v1.1.1, so it is ignored");
    }
    let prepared: Option<Prepared> = match &source {
        Some(s) => {
            if let Some(step) = s.step() {
                println!("{step}");
            }
            Some(game_input::prepare(s).map_err(Error::Msg)?)
        }
        None => None,
    };
    let romfs: &P = prepared.as_ref().map(|p| p.romfs.as_path()).unwrap_or(P::new(game));
    if cos.title {
        let target: std::path::PathBuf = if host.no_title() { P::new(load).join(name) } else { P::new(load).join(ootrr_core::TITLE_ID).join(name) };
        let taken: Vec<String> = if hash.is_none() { ootrr_core::mod_merge::title_taken(P::new(load), name)? } else { Vec::new() };
        if taken.is_empty() {
            ootrr_core::title_logo::preflight(&target, romfs)?;
        } else {
            println!("Title screen: kept from {}, so the Randomizer line is not drawn.", taken.join(", "));
            cos.title = false;
        }
    }
    if cos.icon {
        let target: std::path::PathBuf = if host.no_title() { P::new(load).join(name) } else { P::new(load).join(ootrr_core::TITLE_ID).join(name) };
        let taken: Vec<String> = ootrr_core::mod_merge::icon_taken(P::new(load), name)?;
        if taken.is_empty() {
            ootrr_core::hud_icon::preflight(&target, romfs)?;
        } else {
            println!("Item button: menu textures kept from {}, so the OOTRR icon is not drawn.", taken.join(", "));
            cos.icon = false;
        }
    }
    let flair_scores: Option<(u8, u8)> = if cos.flair {
        let s: ootrr_core::settings::Settings = seed.settings()?.settings;
        Some(ootrr_core::settings::scores::totals(s.values()))
    } else {
        None
    };
    let mut flair_hook = |rf: &mut ootrr_core::romfs::Romfs, work: &P, outs: &mut Vec<ootrr_core::staging::Out>| -> Res<()> {
        if let Some((r, d)) = flair_scores {
            ootrr_core::flair::stage(rf, work, outs, r, d)?;
        }
        Ok(())
    };
    let b: Built = if flair_scores.is_some() {
        slice::build_for_with(&seed, romfs, P::new(load), name, host, Some(&mut flair_hook))?
    } else {
        slice::build_for(&seed, romfs, P::new(load), name, host)?
    };
    let c: &BuildCounts = &b.counts;
    print!("{}", b.report);
    if cos.title {
        for n in ootrr_core::title_logo::apply_with(&b.root, P::new(romfs), hash.as_deref())? {
            println!("{n}");
        }
    }
    if cos.icon {
        for n in ootrr_core::hud_icon::apply(&b.root, P::new(romfs))? {
            println!("{n}");
        }
    }
    if cos.flair {
        ootrr_core::flair::hud::apply_bntx(&b.root, P::new(romfs))?;
    }
    for n in ootrr_core::now_playing::cosmetics(&b.root, P::new(romfs), &cos)? {
        println!("{n}");
    }
    let merged: ootrr_core::mod_merge::Merged = ootrr_core::mod_merge::apply(&b.root, romfs, P::new(load), name)?;
    for n in &merged.notes {
        println!("{n}");
    }
    ootrr_core::mod_out::write_mod_toml(&b.root, name, &seed, &merged)?;
    if let (true, Some(s)) = (with_update, &source) {
        let n: usize = game_input::add_update(s, &b.root).map_err(Error::Msg)?;
        println!("added {n} v1.1.1 update files to the mod. Do not share this mod: it now holds game files.");
    }
    let zip: std::path::PathBuf = b.root.with_file_name(format!("{name}.zip"));
    let zn: u64 = ootrr_core::mod_out::zip_dir(&b.root, name, &zip)?;
    println!("zip of the mod ({:.1} MB): {}", zn as f64 / 1_048_576.0, zip.display());
    println!("changed {} of {} placed chests", c.changed, c.placed);
    Ok(())
}

pub fn preview(a: &[String]) -> Res<()> {
    let romfs: &str = arg(a, 0, "missing romfs_root")?;
    let out: &str = arg(a, 1, "missing out_dir")?;
    let mode: Colors = Colors::parse(arg(a, 2, "missing mode")?).ok_or(Error::Format("the mode is off, custom, random or shared"))?;
    let pairs: Vec<(String, String)> = a.iter().skip(4).filter_map(|x| x.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let picks: colors::Picks = colors::parse_picks(&pairs)?;
    for l in colors::preview(P::new(romfs), P::new(out), mode, &picks, arg(a, 3, "missing seed text")?)? {
        println!("{l}");
    }
    Ok(())
}

pub fn scan_cmd(a: &[String]) -> Res<()> {
    let root: &str = arg(a, 0, "missing romfs_root")?;
    let out: &str = arg(a, 1, "missing out file")?;
    let s = scan(P::new(root))?;
    let mut t: String = scan::to_json(&s).pretty();
    t.push('\n');
    fs::write(out, t)?;
    print!("{}", scan::summary(&s));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn seed_with(no_bottles: bool) -> SeedFile {
        let mut s: Settings = Settings::default();
        s.set(ootrr_core::difficulty::NO_BOTTLES, ootrr_core::settings::Value::Bool(no_bottles)).unwrap();
        SeedFile::new("s", &s, "oot-remake:test", BTreeMap::new()).unwrap()
    }

    fn args(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_bottles_in_combat_refuses_no_battle_music() {
        let on: SeedFile = seed_with(true);
        let off: SeedFile = seed_with(false);
        let want: &str = "Battle music: keep Battle music on while No bottles in combat is on, so ordinary fights know you are in combat.";
        let no_battle: Cosmetics = Cosmetics { battle_music: false, ..Cosmetics::default() };
        let with_battle: Cosmetics = Cosmetics { battle_music: true, ..Cosmetics::default() };
        let silent: Cosmetics = Cosmetics { music: Music::Silent, ..Cosmetics::default() };
        assert_eq!(check_cosmetics(&on, &no_battle).unwrap_err().to_string(), want);
        assert!(check_cosmetics(&on, &Cosmetics::default()).is_ok());
        assert!(check_cosmetics(&on, &with_battle).is_ok());
        assert!(check_cosmetics(&on, &silent).is_ok());
        assert!(check_cosmetics(&off, &no_battle).is_ok());

        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_cli_slice_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let sp: std::path::PathBuf = d.join("seed.ootrr");
        fs::write(&sp, on.to_text()).unwrap();
        let st: String = sp.display().to_string();
        let g: String = d.join("missing_game").display().to_string();
        let l: String = d.join("mods").display().to_string();
        let e: Error = build(&args(&[&st, &g, &l, "x", "--no-battle-music"])).unwrap_err();
        assert_eq!(e.to_string(), want);
        let silent_err: Error = build(&args(&[&st, &g, &l, "x", "--music", "none"])).unwrap_err();
        assert!(!silent_err.to_string().contains("Battle music:"), "{silent_err}");
        let _ = fs::remove_dir_all(&d);
    }
}
