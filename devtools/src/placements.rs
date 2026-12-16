use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::Json;
use ootrr_web::error::Hr;

use crate::records::{self as rs, Kind};

pub const FILE: &str = "data/enemy_placements.json";
const KIND: Kind = Kind { noun: "placement", plural: "placements", keyed: false, custom: "", fresh: "extra/hand/" };

pub fn path(modkit: &P) -> PB {
    modkit.join(FILE)
}

pub fn list(p: &P, map: Option<&str>) -> Hr<Json> {
    rs::list(p, KIND, map)
}

pub fn edit(p: &P, j: &Json) -> Hr<Json> {
    rs::edit(p, KIND, j)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ootrr_core::json;
    use ootrr_web::error::Fail;

    use super::*;
    use crate::records::{num, record_text, rev, SHORT};

    const A: &str = " {\r\n  \"id\": \"a1\",\r\n  \"map\": \"M\",\r\n  \"pos\": [\r\n   0.02,\r\n   103.616,\r\n   -0.0\r\n  ],\r\n  \"rot_y\": 0.0,\r\n  \"setting\": null,\r\n  \"attachments\": [],\r\n  \"drop\": {},\r\n  \"notes\": {\r\n   \"source\": \"rays \\\"q\\\" caf\u{e9} \\u0001 tab\\t\",\r\n   \"tiny\": 1e-05,\r\n   \"huge\": 1.5e+16,\r\n   \"round\": 1000000000000000.0\r\n  }\r\n }";
    const B: &str = " {\r\n  \"id\": \"b2\",\r\n  \"map\": \"M\",\r\n  \"room\": 3,\r\n  \"pos\": [\r\n   1.5,\r\n   2.0,\r\n   3.25\r\n  ],\r\n  \"always\": false\r\n }";
    const C: &str = " {\r\n  \"id\": \"c3\",\r\n  \"map\": \"N\",\r\n  \"pos\": [\r\n   9.0,\r\n   8.0,\r\n   7.0\r\n  ],\r\n  \"notes\": {\r\n   \"why\": \"kept\"\r\n  }\r\n }";

    fn file(recs: &[&str]) -> String {
        if recs.is_empty() {
            return "[]\r\n".to_string();
        }
        format!("[\r\n{}\r\n]\r\n", recs.join(",\r\n"))
    }

    fn dir(n: &str, text: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-placements-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(path(&d), text).unwrap();
        d
    }

    fn version(p: &P) -> String {
        list(p, None).unwrap().get("version").and_then(Json::as_str).unwrap().to_string()
    }

    fn ask(p: &P, req: &str) -> Hr<Json> {
        edit(p, &json::parse(req).unwrap())
    }

    fn on_disk(p: &P) -> String {
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn a_record_written_back_is_the_python_writer_s_bytes() {
        for r in [A, B, C] {
            let rec: Json = json::parse(r).unwrap();
            assert_eq!(format!(" {}", record_text(&rec, "\r\n")), r);
            assert_eq!(format!(" {}", record_text(&rec, "\n")), r.replace("\r\n", "\n"));
        }
        for (f, s) in [(0.0, "0.0"), (-0.0, "-0.0"), (12.0, "12.0"), (0.0001, "0.0001"), (0.00001, "1e-05"), (1e16, "1e+16"), (1.5e-7, "1.5e-07"), (123456789.125, "123456789.125"), (1e300, "1e+300")] {
            assert_eq!(num(f), s);
        }
    }

    #[test]
    fn an_update_changes_only_the_touched_record_and_replies_the_record_as_saved() {
        let t: String = file(&[A, B, C]);
        let d: PB = dir("update", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"record\":{{\"pos\":[4,5.5,6],\"origin\":\"hand\"}}}}")).unwrap();
        let after: String = on_disk(&p);
        let (pre, post): (usize, usize) = (t.find(B).unwrap(), t.len() - t.find(B).unwrap() - B.len());
        assert_eq!(after[..pre], t[..pre]);
        assert_eq!(after[after.len() - post..], t[t.len() - post..]);
        assert!(after.contains(A) && after.contains(C));
        assert!(after.contains("  \"pos\": [\r\n   4.0,\r\n   5.5,\r\n   6.0\r\n  ],\r\n  \"always\": false,\r\n  \"origin\": \"hand\"\r\n }"), "{after}");
        let rec: &Json = out.get("record").unwrap();
        assert_eq!(rec.get("pos"), Some(&Json::Arr(vec![Json::Num(4.0), Json::Num(5.5), Json::Num(6.0)])));
        assert_eq!(rec.get("room"), Some(&Json::Int(3)));
        assert_eq!(out.get("rev").and_then(Json::as_str), Some(rev(rec).as_str()));
        assert_eq!(out.get("version").and_then(Json::as_str), Some(version(&p).as_str()));
        assert_eq!(out.get("reapplied"), Some(&Json::Bool(false)));
        assert!(!p.with_extension("json.tmp").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn notes_are_kept_and_an_unset_field_goes_and_id_cannot_change() {
        let d: PB = dir("notes", &file(&[A, B, C]));
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"c3\",\"version\":\"{v}\",\"record\":{{\"map\":\"N_Child\"}}}}")).unwrap();
        assert_eq!(out.get("record").and_then(|r| r.get("notes")), json::parse(C).unwrap().get("notes"));
        assert!(on_disk(&p).contains("  \"notes\": {\r\n   \"why\": \"kept\"\r\n  }\r\n }\r\n]\r\n"));
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"unset\":[\"always\",\"room\"]}}")).unwrap();
        let rec: &Json = out.get("record").unwrap();
        assert!(rec.get("always").is_none() && rec.get("room").is_none() && rec.get("pos").is_some());
        let v: String = version(&p);
        for b in [format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"record\":{{\"id\":\"zz\"}}}}"), format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"unset\":[\"id\"]}}")] {
            assert_eq!(ask(&p, &b).unwrap_err().status, 400, "{b}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_update_that_changes_nothing_leaves_the_file_byte_identical() {
        let t: String = file(&[A, B, C]);
        let d: PB = dir("same", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"a1\",\"version\":\"{v}\",\"record\":{}}}", json::parse(A).unwrap())).unwrap();
        assert_eq!(out.get("changed"), Some(&Json::Bool(false)));
        assert_eq!(on_disk(&p), t);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_delete_names_its_index_and_an_add_at_that_index_restores_the_file_byte_for_byte() {
        let t: String = file(&[A, B, C]);
        for (id, idx) in [("a1", 0), ("b2", 1), ("c3", 2)] {
            let d: PB = dir(&format!("idx-{id}"), &t);
            let p: PB = path(&d);
            let v: String = version(&p);
            let out: Json = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"{id}\",\"version\":\"{v}\"}}")).unwrap();
            assert_eq!(out.get("index"), Some(&Json::Int(idx)));
            let raw: Json = out.get("text").unwrap().clone();
            let v2: String = version(&p);
            let back: Json = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v2}\",\"index\":{idx},\"raw\":{raw}}}")).unwrap();
            assert_eq!(back.get("changed"), Some(&Json::Bool(true)));
            assert_eq!(on_disk(&p), t, "{id}");
            fs::remove_dir_all(&d).unwrap();
        }
        let d: PB = dir("idx-multi", &t);
        let p: PB = path(&d);
        let mut recs: Vec<(String, i64, Json)> = Vec::new();
        for (id, r) in [("a1", A), ("c3", C)] {
            let v: String = version(&p);
            let out: Json = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"{id}\",\"version\":\"{v}\"}}")).unwrap();
            let Json::Int(i) = out.get("index").unwrap().clone() else { panic!() };
            recs.push((id.to_string(), i, json::parse(r).unwrap()));
        }
        for (_, i, rec) in recs.iter().rev() {
            let v: String = version(&p);
            ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"index\":{i},\"record\":{rec}}}")).unwrap();
        }
        assert_eq!(on_disk(&p), t);
        let v: String = version(&p);
        ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"b2\",\"version\":\"{v}\"}}")).unwrap();
        let v: String = version(&p);
        ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"{v}\"}}")).unwrap();
        let v: String = version(&p);
        ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"c3\",\"version\":\"{v}\"}}")).unwrap();
        assert_eq!(on_disk(&p), file(&[]));
        let v: String = version(&p);
        ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"index\":5,\"record\":{}}}", json::parse(B).unwrap())).unwrap();
        assert_eq!(on_disk(&p), file(&[B]));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn add_appends_one_record_and_names_it_when_the_caller_gave_no_id() {
        let t: String = file(&[A, B]);
        let d: PB = dir("add", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"id\":\"n1\",\"map\":\"M\",\"pos\":[1.5,2.5,3.5]}}}}")).unwrap();
        assert_eq!(on_disk(&p), file(&[A, B, " {\r\n  \"id\": \"n1\",\r\n  \"map\": \"M\",\r\n  \"pos\": [\r\n   1.5,\r\n   2.5,\r\n   3.5\r\n  ]\r\n }"]));
        assert_eq!(out.get("record").and_then(|r| r.get("id")).and_then(Json::as_str), Some("n1"));
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"map\":\"M\"}}}}")).unwrap();
        let id: &str = out.get("id").and_then(Json::as_str).unwrap();
        let tail: &str = id.strip_prefix("extra/hand/").unwrap_or_else(|| panic!("a made id starts extra/hand/ (repo schema: extra rows need extra/...): {id}"));
        assert_eq!(tail.len(), SHORT);
        assert!(tail.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
        assert_eq!(out.get("record").and_then(|r| r.as_obj()).map(|m| m[0].0.as_str()), Some("id"));
        let v: String = version(&p);
        let dup: Fail = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"id\":\"n1\"}}}}")).unwrap_err();
        assert!(dup.status == 409 && dup.msg.contains("exists"), "{dup:?}");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn add_to_an_empty_list_and_delete_first_middle_last_and_only() {
        let d: PB = dir("delete", &file(&[]));
        let p: PB = path(&d);
        let v: String = version(&p);
        ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{}}}", json::parse(A).unwrap())).unwrap();
        assert_eq!(on_disk(&p), file(&[A]));
        let del = |id: &str| {
            let v: String = version(&p);
            ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"{id}\",\"version\":\"{v}\"}}")).unwrap()
        };
        let out: Json = del("a1");
        assert_eq!(out.get("record"), Some(&Json::Null));
        assert_eq!(on_disk(&p), file(&[]));
        for (id, left) in [("a1", [B, C]), ("b2", [A, C]), ("c3", [A, B])] {
            fs::write(&p, file(&[A, B, C])).unwrap();
            del(id);
            assert_eq!(on_disk(&p), file(&left), "{id}");
        }
        let v: String = version(&p);
        assert_eq!(ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"zz\",\"version\":\"{v}\"}}")).unwrap_err().status, 404);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_changed_on_disk_is_reapplied_when_the_record_is_unchanged_and_refused_when_it_changed() {
        let d: PB = dir("stale", &file(&[A, B, C]));
        let p: PB = path(&d);
        let seen: Json = list(&p, Some("M")).unwrap();
        let v: String = seen.get("version").and_then(Json::as_str).unwrap().to_string();
        let rv = |id: &str| seen.get("revs").and_then(|r| r.get(id)).and_then(Json::as_str).unwrap().to_string();
        assert_eq!(seen.get("placements").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        let other: String = C.replace("9.0", "9.5");
        fs::write(&p, file(&[A, B, &other])).unwrap();
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"rev\":\"{}\",\"record\":{{\"room\":4}}}}", rv("b2"))).unwrap();
        assert_eq!(out.get("reapplied"), Some(&Json::Bool(true)));
        assert!(on_disk(&p).contains(&other) && on_disk(&p).contains("\"room\": 4"));
        let moved: Fail = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"rev\":\"{}\",\"record\":{{\"room\":5}}}}", rv("b2"))).unwrap_err();
        assert!(moved.status == 409 && moved.msg.contains("placement b2 changed on disk since you read it"), "{moved:?}");
        let norev: Fail = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"{v}\"}}")).unwrap_err();
        assert!(norev.status == 409 && norev.msg.contains("no rev"), "{norev:?}");
        let before: String = on_disk(&p);
        fs::write(&p, file(&[B, C])).unwrap();
        let gone: Fail = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"{v}\",\"rev\":\"{}\"}}", rv("a1"))).unwrap_err();
        assert!(gone.status == 409 && gone.msg.contains("deleted on disk"), "{gone:?}");
        fs::write(&p, before).unwrap();
        let out: Json = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"{v}\",\"rev\":\"{}\"}}", rv("a1"))).unwrap();
        assert_eq!(out.get("reapplied"), Some(&Json::Bool(true)));
        let raced: Fail = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"id\":\"c3\"}}}}")).unwrap_err();
        assert!(raced.status == 409 && raced.msg.contains("added on disk"), "{raced:?}");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_failed_save_leaves_the_file_as_it_was() {
        let t: String = file(&[A, B]);
        let d: PB = dir("fail", &t);
        let p: PB = path(&d);
        fs::create_dir_all(p.with_extension("json.tmp").join("x")).unwrap();
        let v: String = version(&p);
        let f: Fail = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"b2\",\"version\":\"{v}\",\"record\":{{\"room\":9}}}}")).unwrap_err();
        assert_eq!(f.status, 500);
        assert_eq!(on_disk(&p), t);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_broken_file_or_request_is_refused_without_writing() {
        let d: PB = dir("broken", "{\"not\":\"a list\"}");
        let p: PB = path(&d);
        assert_eq!(ask(&p, "{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"x\"}").unwrap_err().status, 422);
        fs::write(&p, file(&[A, A])).unwrap();
        assert!(ask(&p, "{\"op\":\"delete\",\"id\":\"a1\",\"version\":\"x\"}").unwrap_err().msg.contains("twice"));
        fs::write(&p, file(&[A])).unwrap();
        for b in ["{\"op\":\"move\",\"version\":\"x\"}", "{\"op\":\"add\",\"version\":\"x\",\"record\":[]}", "{\"op\":\"add\",\"record\":{}}", "{\"op\":\"add\",\"version\":\"x\",\"record\":{\"id\":3}}"] {
            assert_eq!(ask(&p, b).unwrap_err().status, 400, "{b}");
        }
        assert_eq!(on_disk(&p), file(&[A]));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_edit_and_a_batch_wait_for_the_data_lock() {
        let d: PB = dir("lock", &file(&[A, B, C]));
        let (p1, p2): (PB, PB) = (path(&d), path(&d));
        let v: String = version(&p1);
        let gone: Fail = crate::data_lock::waits(move || ask(&p1, "{\"op\":\"delete\",\"id\":\"zz\",\"version\":\"x\"}")).unwrap_err();
        assert_eq!(gone.status, 409);
        let out: Json = crate::data_lock::waits(move || ask(&p2, &format!("{{\"op\":\"batch\",\"version\":\"{v}\",\"ops\":[]}}"))).unwrap();
        assert_eq!(out.get("changed"), Some(&Json::Bool(false)));
        fs::remove_dir_all(&d).unwrap();
    }
}
