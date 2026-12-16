use std::path::PathBuf as PB;

pub const VAR: &str = "OOTRR_ROMFS";
/// `all`, or a comma list of the heavy feature groups (module names) to run, like `giver_test,difficulty`.
pub const TESTS: &str = "OOTRR_TESTS";

const KNOWN: [&str; 2] = ["C:/o/nup dump/updates/131072/romfs", "D:/Oot/romfs"];

/// Feature groups whose game-file tests each take a minute or more. They sit behind `OOTRR_TESTS`.
/// The groups not listed here (the build pipeline, settings, logic, the game readers) always run.
const HEAVY: [&str; 16] = [
    "flow_extra", "giver_test", "difficulty", "boss_souls", "pickup_pack", "key_colors", "scrubs_b", "qol", "colors", "sfx", "ocarina_hold",
    "open_world", "pot_slice", "battle_music", "now_playing", "horde",
];

/// Whether the test called `name` (its full path, like `difficulty::tests::x`) may read the game now.
pub fn wanted(name: &str, want: Option<&str>, matrix_run: bool) -> bool {
    let group: &str = name.split("::").next().unwrap_or("");
    if !HEAVY.contains(&group) {
        return true;
    }
    if group == "flow_extra" && matrix_run {
        return true;
    }
    match want.map(str::trim) {
        Some("all") => true,
        Some(list) => list.split(',').any(|g| g.trim() == group),
        None => false,
    }
}

/// Whether the running test may read the game now. A test on the main thread has no name and always may.
fn allowed() -> bool {
    let Some(n) = std::thread::current().name().map(str::to_string) else { return true };
    let want = std::env::var(TESTS).ok();
    let matrix = ["OOTRR_MATRIX_RESULT", "OOTRR_MATRIX_NIGHTLY"].iter().any(|v| std::env::var_os(v).is_some());
    wanted(&n, want.as_deref(), matrix)
}

/// `OOTRR_ROMFS` as the tests that read it directly see it: unset for a heavy test that was not asked for.
pub fn env_os() -> Option<std::ffi::OsString> {
    if allowed() { std::env::var_os(VAR) } else { None }
}

/// The same as `env_os`, as a `String` result.
pub fn env_var() -> Result<String, std::env::VarError> {
    if allowed() { std::env::var(VAR) } else { Err(std::env::VarError::NotPresent) }
}

/// The extracted game folder. A heavy test that was not asked for gets a folder that does not exist, so it skips
/// the way a test with no game does. A test on the main thread has no name and always runs.
pub fn path() -> PB {
    if !allowed() {
        return PB::from("skipped: heavy test group is off, set OOTRR_TESTS=all");
    }
    if let Some(p) = std::env::var_os(VAR) {
        return PB::from(p);
    }
    KNOWN.iter().map(PB::from).find(|p| p.join("Pack").join("ZsDic.pack.zs").is_file()).unwrap_or_else(|| PB::from(KNOWN[0]))
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn heavy_groups_run_only_when_asked_for() {
        assert!(wanted("slice::tests::x", None, false));
        assert!(!wanted("difficulty::tests::x", None, false));
        assert!(wanted("difficulty::tests::x", Some("all"), false));
        assert!(wanted("difficulty::tests::x", Some("giver_test, difficulty"), false));
        assert!(!wanted("sfx::tests::x", Some("giver_test,difficulty"), false));
        assert!(wanted("flow_extra::matrix::tests::x", None, true));
        assert!(!wanted("flow_extra::apply::tests::x", None, false));
    }
}
