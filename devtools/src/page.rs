const FILES: [(&str, &str, &str); 35] = [
    ("/", "text/html; charset=utf-8", include_str!("../page/index.html")),
    ("/kinds.js", "text/javascript; charset=utf-8", include_str!("../page/kinds.js")),
    ("/app.js", "text/javascript; charset=utf-8", include_str!("../page/app.js")),
    ("/api.js", "text/javascript; charset=utf-8", include_str!("../page/api.js")),
    ("/panel.js", "text/javascript; charset=utf-8", include_str!("../page/panel.js")),
    ("/start.js", "text/javascript; charset=utf-8", include_str!("../page/start.js")),
    ("/live.js", "text/javascript; charset=utf-8", include_str!("../page/live.js")),
    ("/deps.js", "text/javascript; charset=utf-8", include_str!("../page/deps.js")),
    ("/side.js", "text/javascript; charset=utf-8", include_str!("../page/side.js")),
    ("/difficulty.js", "text/javascript; charset=utf-8", include_str!("../page/difficulty.js")),
    ("/data.js", "text/javascript; charset=utf-8", include_str!("../page/data.js")),
    ("/groups.js", "text/javascript; charset=utf-8", include_str!("../page/groups.js")),
    ("/flags.js", "text/javascript; charset=utf-8", include_str!("../page/flags.js")),
    ("/editor.js", "text/javascript; charset=utf-8", include_str!("../page/editor.js")),
    ("/editor_modes.js", "text/javascript; charset=utf-8", include_str!("../page/editor_modes.js")),
    ("/shell.js", "text/javascript; charset=utf-8", include_str!("../page/shell.js")),
    ("/enemies.js", "text/javascript; charset=utf-8", include_str!("../page/enemies.js")),
    ("/gate-edit.js", "text/javascript; charset=utf-8", include_str!("../page/gate-edit.js")),
    ("/undo.js", "text/javascript; charset=utf-8", include_str!("../page/undo.js")),
    ("/move.js", "text/javascript; charset=utf-8", include_str!("../page/move.js")),
    ("/copy.js", "text/javascript; charset=utf-8", include_str!("../page/copy.js")),
    ("/gs.js", "text/javascript; charset=utf-8", include_str!("../page/gs.js")),
    ("/logic-win.js", "text/javascript; charset=utf-8", include_str!("../page/logic-win.js")),
    ("/silver.js", "text/javascript; charset=utf-8", include_str!("../page/silver.js")),
    ("/recolor.js", "text/javascript; charset=utf-8", include_str!("../page/recolor.js")),
    ("/scale.js", "text/javascript; charset=utf-8", include_str!("../page/scale.js")),
    ("/score_weights.js", "text/javascript; charset=utf-8", include_str!("../page/score_weights.js")),
    ("/graph/logic-graphs.html", "text/html; charset=utf-8", include_str!("../page/graph/logic-graphs.html")),
    ("/graph/logic-graphs.js", "text/javascript; charset=utf-8", include_str!("../page/graph/logic-graphs.js")),
    ("/graph/node-graph.js", "text/javascript; charset=utf-8", include_str!("../page/graph/node-graph.js")),
    ("/graph/node-graph.css", "text/css; charset=utf-8", include_str!("../page/graph/node-graph.css")),
    ("/graph/packview.js", "text/javascript; charset=utf-8", include_str!("../page/graph/packview.js")),
    ("/graph/palette.js", "text/javascript; charset=utf-8", include_str!("../page/graph/palette.js")),
    ("/graph/palette.css", "text/css; charset=utf-8", include_str!("../page/graph/palette.css")),
    ("/graph/shell.css", "text/css; charset=utf-8", include_str!("../page/graph/shell.css")),
];

pub fn get(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let path: &str = if path == "/index.html" { "/" } else { path };
    FILES.iter().find(|f| f.0 == path).map(|f| (f.1, f.2.as_bytes().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap as BM;

    #[test]
    fn no_two_of_the_page_s_scripts_name_a_function_alike() {
        let mut seen: BM<&str, &str> = BM::new();
        for (f, _, s) in FILES.iter().skip(1) {
            for l in s.lines() {
                let Some(r): Option<&str> = l.strip_prefix("function ").or_else(|| l.strip_prefix("async function ")) else {
                    continue;
                };
                let n: &str = r.split('(').next().unwrap();
                let first: Option<&str> = seen.insert(n, f);
                assert_eq!(first, None, "{n} again in {f}");
            }
        }
        assert!(seen.contains_key("poll"));
    }

    #[test]
    fn the_page_holds_every_file_it_names() {
        let html: &str = FILES[0].2;
        let mut n: usize = 0;
        for s in html.split("src=\"").skip(1) {
            let f: &str = s.split('"').next().unwrap();
            assert!(get(&format!("/{f}")).is_some(), "{f}");
            n += 1;
        }
        assert_eq!(n, 26);
        assert!(get("/graph/logic-graphs.html").is_some());
        assert!(get("/../Cargo.toml").is_none());
        assert!(get("/index.html").is_some());
    }
}
