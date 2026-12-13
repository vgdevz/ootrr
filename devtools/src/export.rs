use std::path::{Path as P, PathBuf as PB};
use std::sync::{Arc, Mutex};
use std::time::Duration as Dur;

use ootrr_core::json::{self, Json};
use ootrr_web::error::{Fail, Hr};

const PYTHON: &str = "python";
const LIMIT: Dur = Dur::from_secs(240);
const SOURCE_FILE: &str = "data/enemy-tables-source.json";
const EXPORTER: &str = "tools/data/enemy_data.py";
const CHECKER: &str = "tools/check_enemy_data.py";

pub struct Plan {
    pub target: PB,
    pub export: Vec<String>,
    pub check: Vec<String>,
}

fn text(p: &P) -> String {
    p.to_string_lossy().into_owned()
}

pub fn default_target(modkit: &P) -> Hr<PB> {
    let f: PB = modkit.join(SOURCE_FILE);
    let raw: String = std::fs::read_to_string(&f).map_err(|e| Fail::new(409, &format!("{} can't be read ({e}): it names the worktree the export goes to, or start with --export-to", text(&f))))?;
    let j: Json = json::parse(&raw).map_err(|_| Fail::new(409, &format!("{} is not JSON", text(&f))))?;
    let w: &str = j.get("worktree").and_then(Json::as_str).ok_or_else(|| Fail::new(409, &format!("{} has no \"worktree\"", text(&f))))?;
    let ok: bool = w.split('/').count() == 2 && !w.contains("..") && w.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c));
    if !ok {
        return Err(Fail::new(409, &format!("{}: \"worktree\" must be <repo>/<name>", text(&f))));
    }
    let root: &P = modkit.parent().ok_or_else(|| Fail::new(409, "the modkit folder has no parent"))?;
    if w.starts_with("repos/") {
        Ok(root.join(w))
    } else {
        Ok(root.join("wt").join(w))
    }
}

pub fn plan(modkit: Option<&P>, to: Option<&P>, check_only: bool) -> Hr<Plan> {
    let mk: &P = modkit.ok_or_else(|| Fail::new(409, "this program was started without --longshot-mod, so it has no source data to export"))?;
    let target: PB = match to {
        Some(t) => t.to_path_buf(),
        None => default_target(mk)?,
    };
    if !target.join("data").is_dir() {
        return Err(Fail::new(409, &format!("the export target {} has no data folder", text(&target))));
    }
    let checker: PB = target.join(CHECKER);
    if !checker.is_file() {
        return Err(Fail::new(409, &format!("the export target has no {CHECKER}")));
    }
    let tool: PB = mk.join(EXPORTER);
    if !tool.is_file() {
        return Err(Fail::new(409, &format!("{} not found", text(&tool))));
    }
    let mut export: Vec<String> = vec![PYTHON.into(), "-I".into(), text(&tool), "export".into(), "--source".into(), text(&mk.join("data")), "--to".into(), text(&target.join("data"))];
    if check_only {
        export.push("--check".into());
    }
    let check: Vec<String> = vec![PYTHON.into(), "-I".into(), text(&checker), "--data".into(), text(&target.join("data"))];
    Ok(Plan { target, export, check })
}

fn step(argv: &[String]) -> Json {
    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink: Arc<Mutex<Vec<String>>> = Arc::clone(&lines);
    let code: Result<Option<i32>, String> = crate::warp::run(argv, LIMIT, Arc::new(move |l: &str| sink.lock().unwrap_or_else(|e| e.into_inner()).push(l.to_string())));
    let mut out: Vec<String> = lines.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (c, note): (Json, Option<String>) = match code {
        Ok(Some(c)) => (Json::Int(i64::from(c)), None),
        Ok(None) => (Json::Null, Some(format!("stopped: no answer in {} seconds", LIMIT.as_secs()))),
        Err(e) => (Json::Null, Some(e)),
    };
    out.extend(note);
    Json::obj().with("code", c).with("lines", Json::Arr(out.iter().map(|l| Json::from(l.as_str())).collect()))
}

pub fn run(p: &Plan) -> Json {
    let export: Json = step(&p.export);
    let check: Json = step(&p.check);
    Json::obj().with("target", text(&p.target).as_str().into()).with("export", export).with("check", check)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn folder(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-export-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_default_target_is_the_worktree_the_source_file_names() {
        let d: PB = folder("default");
        let mk: PB = d.join("modkit");
        fs::create_dir_all(mk.join("data")).unwrap();
        assert!(default_target(&mk).is_err());
        fs::write(mk.join(SOURCE_FILE), "{\"worktree\": \"ootrr/em\"}").unwrap();
        assert_eq!(default_target(&mk).unwrap(), d.join("wt").join("ootrr/em"));
        for bad in ["../x", "a/b/c", "a", "a/.."] {
            fs::write(mk.join(SOURCE_FILE), format!("{{\"worktree\": \"{bad}\"}}")).unwrap();
            assert!(default_target(&mk).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_plan_exports_into_the_target_and_checks_it_there() {
        let d: PB = folder("plan");
        let mk: PB = d.join("modkit");
        let t: PB = d.join("target");
        fs::create_dir_all(mk.join("tools/data")).unwrap();
        fs::create_dir_all(t.join("data")).unwrap();
        fs::create_dir_all(t.join("tools")).unwrap();
        assert!(plan(None, Some(&t), false).is_err());
        assert!(plan(Some(&mk), Some(&t), false).is_err());
        fs::write(t.join(CHECKER), "").unwrap();
        assert!(plan(Some(&mk), Some(&t), false).is_err());
        fs::write(mk.join(EXPORTER), "").unwrap();
        let p: Plan = plan(Some(&mk), Some(&t), false).unwrap();
        assert_eq!(p.target, t);
        assert_eq!(&p.export[..2], ["python", "-I"]);
        assert!(p.export.iter().any(|a| a == "export") && !p.export.iter().any(|a| a == "--check"));
        assert!(p.export.contains(&text(&t.join("data"))) && p.check.contains(&text(&t.join("data"))));
        assert!(plan(Some(&mk), Some(&t), true).unwrap().export.iter().any(|a| a == "--check"));
    }
}
