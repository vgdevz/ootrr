use std::time::{Duration, Instant};

use ootrr_core::error::{Error as E, Res};

use crate::game::Game;
use crate::gdm;
use crate::place::{self, Place};
use crate::snap::Snap;

pub const RETRY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Reader {
    g: Option<Game>,
    target_pid: Option<u32>,
    tried: Option<Instant>,
    last_err: Option<String>,
}

impl Reader {
    pub fn new() -> Reader {
        Reader::default()
    }

    pub fn attached(&self) -> Option<u32> {
        self.g.as_ref().map(|g| g.pid())
    }

    pub fn target_pid(&self) -> Option<u32> {
        self.target_pid
    }

    pub fn set_target_pid(&mut self, pid: Option<u32>) {
        if self.target_pid != pid {
            self.target_pid = pid;
            self.tried = None;
            self.last_err = None;
            if pid.is_some() && self.g.as_ref().is_some_and(|g| Some(g.pid()) != pid) {
                self.g = None;
            }
        }
    }

    pub fn exe(&self) -> Option<std::path::PathBuf> {
        self.g.as_ref().and_then(|g| g.exe())
    }

    fn ensure(&mut self, now: Instant) -> Res<&Game> {
        if self.g.as_ref().is_some_and(|g| !g.alive()) {
            self.g = None;
        }
        if let Some(want) = self.target_pid
            && self.g.as_ref().is_some_and(|g| g.pid() != want)
        {
            self.g = None;
        }
        if self.g.is_none() {
            if self.tried.is_some_and(|t| now.saturating_duration_since(t) < RETRY) {
                return Err(E::Msg(self.last_err.clone().unwrap_or_else(|| "game not running".to_string())));
            }
            self.tried = Some(now);
            let res: Res<Game> = match self.target_pid {
                Some(want) => Game::attach_pid(want),
                None => Game::attach(),
            };
            match res {
                Ok(g) => self.g = Some(g),
                Err(e) => {
                    self.last_err = Some(e.to_string());
                    return Err(e);
                }
            }
        }
        self.g.as_ref().ok_or_else(|| E::Msg("game not running".to_string()))
    }

    pub fn place(&mut self, now: Instant) -> Res<Place> {
        let g: &Game = self.ensure(now)?;
        let base: Res<u64> = gdm::gdm(g);
        if !g.alive() {
            self.g = None;
            return Err(E::Msg("game not running".to_string()));
        }
        place::read(&|at, n| g.read(at, n), g.main, base?).ok_or_else(|| E::Msg("no map loaded yet".to_string()))
    }

    pub fn poll(&mut self, now: Instant) -> Res<Snap> {
        let g: &Game = self.ensure(now)?;
        match gdm::snap(g) {
            Ok(s) => Ok(s),
            Err(e) => {
                if !g.alive() {
                    self.g = None;
                    return Err(E::Msg("game not running".to_string()));
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_pid_updates_and_resets_retry_timer() {
        let mut r: Reader = Reader::new();
        assert_eq!(r.target_pid(), None);
        let now: Instant = Instant::now();
        r.tried = Some(now);
        r.last_err = Some("old".to_string());
        r.set_target_pid(None);
        assert_eq!(r.tried, Some(now));
        assert_eq!(r.last_err.as_deref(), Some("old"));
        r.set_target_pid(Some(1234));
        assert_eq!(r.target_pid(), Some(1234));
        assert_eq!(r.tried, None);
        assert_eq!(r.last_err, None);
        r.tried = Some(now);
        r.last_err = Some("stale".to_string());
        r.set_target_pid(Some(1234));
        assert_eq!(r.tried, Some(now));
        r.set_target_pid(None);
        assert_eq!(r.target_pid(), None);
        assert_eq!(r.tried, None);
        assert_eq!(r.last_err, None);
    }
}
