use std::path::PathBuf as PB;

use ootrr_core::error::{Error, Res};

use crate::serve::PORT;

pub const USAGE: &str = "usage: ootrr-devtools [<game folder or package>] [--update <folder or package>] [--mod <folder>]... [--modkit <folder>] [--data <folder>] [--gs-data <folder>] [--export-to <worktree>] [--port <number>] [--no-browser] [--no-live] [--playtest <folder>]";

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub game: Option<PB>,
    pub update: Option<PB>,
    pub mods: Vec<PB>,
    pub modkit: Option<PB>,
    pub data: Option<PB>,
    pub gs_data: Option<PB>,
    pub export_to: Option<PB>,
    pub port: u16,
    pub quiet: bool,
    pub stdio: bool,
    pub no_live: bool,
    pub playtest: Option<PB>,
}

impl Args {
    pub fn parse(v: impl Iterator<Item = String>) -> Res<Args> {
        let mut a: Args = Args { port: PORT, ..Args::default() };
        let mut v: std::iter::Peekable<Box<dyn Iterator<Item = String>>> = (Box::new(v.collect::<Vec<String>>().into_iter()) as Box<dyn Iterator<Item = String>>).peekable();
        while let Some(x) = v.next() {
            let mut value = || v.next_if(|n| !n.starts_with("--")).ok_or(Error::Format(USAGE));
            match x.as_str() {
                "--mod" => a.mods.push(PB::from(value()?)),
                "--modkit" => a.modkit = Some(PB::from(value()?)),
                "--data" => a.data = Some(PB::from(value()?)),
                "--gs-data" => a.gs_data = Some(PB::from(value()?)),
                "--export-to" => a.export_to = Some(PB::from(value()?)),
                "--update" => a.update = Some(PB::from(value()?)),
                "--port" => a.port = value()?.parse().map_err(|_| Error::Format(USAGE))?,
                "--no-browser" => a.quiet = true,
                "--stdio" => a.stdio = true,
                "--no-live" => a.no_live = true,
                "--playtest" => a.playtest = Some(PB::from(value()?)),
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
        assert_eq!(a, Args { game: Some("g".into()), update: Some("u".into()), mods: vec!["a".into(), "b".into()], modkit: None, data: None, gs_data: None, export_to: None, port: 5, quiet: true, stdio: false, no_live: false, playtest: None });
        assert_eq!(parse("--modkit m").unwrap().modkit, Some("m".into()));
        assert_eq!(parse("--data d").unwrap().data, Some("d".into()));
        assert_eq!(parse("--gs-data g").unwrap().gs_data, Some("g".into()));
        assert_eq!(parse("--export-to w").unwrap().export_to, Some("w".into()));
        assert_eq!(parse("--playtest t").unwrap().playtest, Some("t".into()));
        assert!(parse("--playtest").is_err());
        assert_eq!(parse("").unwrap(), Args { port: PORT, ..Args::default() });
    }

    #[test]
    fn what_is_not_known_is_refused() {
        for t in ["g h", "--mod", "--port x", "--port 70000", "--what", "--mod --port 1"] {
            assert!(parse(t).is_err(), "{t}");
        }
    }
}
