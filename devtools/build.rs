use std::process::{Command, Output};

fn git(args: &[&str]) -> Option<String> {
    let o: Output = Command::new("git").args(args).output().ok()?;
    let t: String = String::from_utf8(o.stdout).ok()?.trim().to_string();
    (o.status.success() && !t.is_empty()).then_some(t)
}

fn main() {
    let at: String = git(&["log", "-1", "--format=%h %cs"]).unwrap_or_default();
    println!("cargo::rustc-env=OOTRR_DEVTOOLS_COMMIT={at}");
    println!("cargo::rerun-if-changed=build.rs");
    for p in ["HEAD", "logs/HEAD"] {
        if let Some(f) = git(&["rev-parse", "--git-path", p]) {
            println!("cargo::rerun-if-changed={f}");
        }
    }
}
