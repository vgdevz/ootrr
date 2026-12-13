use std::path::PathBuf as PB;

use ootrr_core::error::{Error, Res};

use crate::serve::PORT;

pub const USAGE: &str = "usage: ootrr-devtools [--serve] [<game folder or package>] [--update <folder or package>] [--mod <folder>]... [--longshot-mod <folder>] [--data <folder>] [--export-to <worktree>] [--port <number>] [--no-browser] [--no-live]";

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub game: Option<PB>,
    pub update: Option<PB>,
    pub mods: Vec<PB>,
    pub longshot_mod: Option<PB>,
    pub data: Option<PB>,
    pub export_to: Option<PB>,
    pub port: u16,
    pub quiet: bool,
    pub stdio: bool,
    pub no_live: bool,
    pub serve: bool,
}

impl Args {
    pub fn parse(v: impl Iterator<Item = String>) -> Res<Args> {
        let mut a: Args = Args { port: PORT, ..Args::default() };
        let mut v: std::iter::Peekable<Box<dyn Iterator<Item = String>>> = (Box::new(v.collect::<Vec<String>>().into_iter()) as Box<dyn Iterator<Item = String>>).peekable();
        while let Some(x) = v.next() {
            let mut value = || v.next_if(|n| !n.starts_with("--")).ok_or(Error::Format(USAGE));
            match x.as_str() {
                "--mod" => a.mods.push(PB::from(value()?)),
                "--longshot-mod" => a.longshot_mod = Some(PB::from(value()?)),
                "--data" => a.data = Some(PB::from(value()?)),
                "--export-to" => a.export_to = Some(PB::from(value()?)),
                "--update" => a.update = Some(PB::from(value()?)),
                "--port" => a.port = value()?.parse().map_err(|_| Error::Format(USAGE))?,
                "--no-browser" => a.quiet = true,
                "--stdio" => a.stdio = true,
                "--no-live" => a.no_live = true,
                "--serve" => a.serve = true,
                g if !g.starts_with("--") && a.game.is_none() => a.game = Some(PB::from(g)),
                _ => return Err(Error::Format(USAGE)),
            }
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(t: &str) -> Res<Args> {
        Args::parse(t.split_whitespace().map(str::to_string))
    }

    #[test]
    fn the_game_the_update_and_the_mods_are_told_apart() {
        let a: Args = parse("g --mod a --mod b --update u --port 5 --no-browser").unwrap();
        assert_eq!(a, Args { game: Some("g".into()), update: Some("u".into()), mods: vec!["a".into(), "b".into()], longshot_mod: None, data: None, export_to: None, port: 5, quiet: true, stdio: false, no_live: false, serve: false });
        assert_eq!(parse("--longshot-mod m").unwrap().longshot_mod, Some("m".into()));
        assert!(parse("--longshot-mod").is_err());
        assert_eq!(parse("--data d").unwrap().data, Some("d".into()));
        assert_eq!(parse("--export-to w").unwrap().export_to, Some("w".into()));
        assert!(parse("--modkit m").is_err());
        assert!(parse("--gs-data g").is_err());
        assert!(parse("--playtest t").is_err());
        assert_eq!(parse("").unwrap(), Args { port: PORT, ..Args::default() });
    }

    #[test]
    fn what_is_not_known_is_refused() {
        for t in ["g h", "--mod", "--port x", "--port 70000", "--what", "--mod --port 1"] {
            assert!(parse(t).is_err(), "{t}");
        }
    }

    #[test]
    fn serve_and_services_args_parse_without_breaking_existing_flags() {
        let s: Args = parse("--serve").unwrap();
        assert_eq!(s, Args { port: PORT, serve: true, ..Args::default() });
        let sp: Args = parse("--serve --port 47840 --no-browser").unwrap();
        assert_eq!(sp, Args { port: 47840, quiet: true, serve: true, ..Args::default() });
        let svc: Args = parse("game/romfs --longshot-mod modkit --data gs --port 47840 --no-browser").unwrap();
        assert_eq!(svc, Args { game: Some("game/romfs".into()), longshot_mod: Some("modkit".into()), data: Some("gs".into()), port: 47840, quiet: true, serve: false, ..Args::default() });
        assert!(parse("--stdio").unwrap().stdio);
        assert!(USAGE.contains("[--serve]"));
    }
}
