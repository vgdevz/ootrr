use std::fmt::Write as W;
use std::path::{Path as P, PathBuf as PB};

use crate::error::{Error as E, Res};
use crate::modpack::Host;
use crate::settings::seed::SeedFile;
use crate::shelf::stage::{run_hunt, Done};
use crate::shelf::{audit, Job};
use crate::shops::layout::Layout;
use crate::slice::data::Data;
use crate::slice::edit::Built;

pub fn after(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, mut b: Built) -> Res<Built> {
    let p = crate::slice::support::plan(&seed.settings()?.settings)?;
    crate::shops::seed::check(&p.shops, seed)?;
    let Some(l) = crate::shops::seed::layout(seed)? else {
        return Ok(b);
    };
    let d: Data = crate::child_wallet::load(&seed.settings()?.settings)?;
    let jobs: Vec<Job> = crate::shops::jobs::of(&d, &l, &crate::slice::tier_order::shelf_views(&d, seed)?)?;
    let base: PB = b.root.join("romfs");
    let done: Done = run_hunt(romfs, Some(&base), load, mod_name, host, &jobs, &[], p.triforce)?;
    if done.root != b.root {
        return Err(E::Msg(format!("the shelf files went to {} and not to the seed mod {}", done.root.display(), b.root.display())));
    }
    let lines: Vec<String> = audit::run(romfs, &base, &jobs)?;
    b.counts.files += done.files;
    let _ = writeln!(b.report, "{}", lines_for(&l, &jobs, &done));
    for x in lines {
        let _ = writeln!(b.report, "  {x}");
    }
    Ok(b)
}

fn lines_for(l: &Layout, jobs: &[Job], done: &Done) -> String {
    let mut out: String = String::new();
    let deals: usize = jobs.iter().filter(|j| j.once()).count();
    let _ = writeln!(out, "{} shelf slots in 8 shops were written, {} of them special deals through {} new shelf actors, all read back. None of the shelf edits is tested in the game except one Kokiri Shop deal:", jobs.len(), deals, done.shelves.len());
    for p in l.places.iter().filter(|p| p.deal) {
        let shows: &str = if jobs.iter().any(|j| j.label == p.loc && j.tiered.is_some()) { " | shows the next tier you lack" } else { "" };
        let _ = writeln!(out, "  {} | {} | {} rupees | sold once{}", p.loc, p.item, p.price, shows);
    }
    out.push_str(&done.report);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::What;
    use crate::shops::data::{table, Slot, Table};
    use crate::shops::layout::Place;

    const TIERED: &str = "KF Shop Right Side Top Left";
    const PLAIN: &str = "KF Shop Right Side Bottom Left";

    fn place(loc: &str, item: &str, price: i32) -> Place {
        Place { loc: loc.to_string(), item: item.to_string(), actor: String::new(), price, deal: true, pool: String::new() }
    }

    fn job_at(loc: &str, what: What, tiered: Option<&'static str>) -> Job {
        let t: &Table = table().unwrap();
        let s: &Slot = t.slot(loc).unwrap();
        let mut j: Job = crate::shops::jobs::job(t, s, what).unwrap();
        j.tiered = tiered;
        j
    }

    #[test]
    fn the_report_says_a_tiered_deal_shows_the_next_tier_you_lack_and_leaves_plain_deals_as_before() {
        let l: Layout = Layout { places: vec![place(TIERED, "Progressive Wallet", 55), place(PLAIN, "Boomerang", 20)], cut: 0 };
        let jobs: Vec<Job> = vec![
            job_at(TIERED, What::Deal { item: "Item_Wallet_Large".into(), price: 55, model: None }, Some("Wallet")),
            job_at(PLAIN, What::Deal { item: "Item_Boomerang".into(), price: 20, model: None }, None),
        ];
        let done: Done = Done { root: PB::new(), files: 0, shelves: Vec::new(), report: String::new() };
        let out: String = lines_for(&l, &jobs, &done);
        let ls: Vec<&str> = out.lines().collect();
        let t: &str = ls.iter().find(|x| x.starts_with(&format!("  {TIERED} |"))).unwrap();
        assert_eq!(t, format!("  {TIERED} | Progressive Wallet | 55 rupees | sold once | shows the next tier you lack"));
        assert!(ls.contains(&format!("  {PLAIN} | Boomerang | 20 rupees | sold once").as_str()), "{out}");
        assert!(!ls.iter().any(|x| x.starts_with(&format!("  {PLAIN} |")) && x.contains("shows")), "{out}");
    }
}
