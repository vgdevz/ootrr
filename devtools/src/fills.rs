use std::collections::HashMap as Map;
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime as Time;

use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::zs::Zs;
use ootrr_web::error::{Fail, Hr};

pub const COUNT: usize = 10;
const AGES: [&str; 3] = ["child", "adult", "both"];

pub struct Fills {
    cache: Mutex<Map<usize, (Option<Time>, Arc<Vec<Json>>)>>,
}

fn extras_dir(base_dir: Option<&P>) -> Hr<PB> {
    let root: &P = base_dir.ok_or_else(|| Fail::new(409, "the viewer was not started with --longshot-mod, so it has no enemy_extras fills"))?;
    Ok(root.join("data").join("enemy_extras"))
}

fn parse_f64(s: &str, where_: &str, field: &str) -> Res<f64> {
    let v: f64 = s.parse::<f64>().map_err(|_| Error::Msg(format!("enemy_extras/{where_}: {field} is not a number")))?;
    if !v.is_finite() {
        return Err(Error::Msg(format!("enemy_extras/{where_}: {field} is not finite")));
    }
    Ok(v)
}

pub fn parse_tsv(text: &str, index: usize) -> Res<Vec<Json>> {
    let mut out: Vec<Json> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let where_: String = format!("{index}.tsv line {}", i + 1);
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() != 11 {
            return Err(Error::Msg(format!("enemy_extras/{where_}: expected 11 columns, got {}", c.len())));
        }
        let room: Json = if c[2].is_empty() {
            Json::Null
        } else {
            let n: i64 = c[2].parse::<i64>().map_err(|_| Error::Msg(format!("enemy_extras/{where_}: room is not a whole number")))?;
            Json::Int(n)
        };
        if !AGES.contains(&c[3]) {
            return Err(Error::Msg(format!("enemy_extras/{where_}: unknown age {}", c[3])));
        }
        let x: f64 = parse_f64(c[5], &where_, "x")?;
        let y: f64 = parse_f64(c[6], &where_, "y")?;
        let z: f64 = parse_f64(c[7], &where_, "z")?;
        let rot_y: f64 = parse_f64(c[8], &where_, "rot_y")?;
        let pos: Vec<Json> = vec![Json::Num(x), Json::Num(y), Json::Num(z)];
        let id: String = format!("fill{index}:{}", c[0]);
        let row: Json = Json::obj()
            .with("id", id.as_str().into())
            .with("origin", "fill".into())
            .with("map", c[1].into())
            .with("room", room)
            .with("age", c[3].into())
            .with("kind", c[4].into())
            .with("pos", Json::Arr(pos))
            .with("rot_y", Json::Num(rot_y))
            .with("scope", "enemy".into())
            .with("fill", Json::Int(index as i64));
        out.push(row);
    }
    Ok(out)
}

impl Fills {
    pub fn new() -> Fills {
        Fills { cache: Mutex::new(Map::new()) }
    }

    pub fn summary(&self, base_dir: Option<&P>) -> Hr<Json> {
        let dir: PB = extras_dir(base_dir)?;
        let mut list: Vec<Json> = Vec::new();
        for i in 0..COUNT {
            let file: PB = dir.join(format!("{i}.tsv.zs"));
            if !file.is_file() {
                continue;
            }
            let rows: Arc<Vec<Json>> = self.load_file(&file, i)?;
            let item: Json = Json::obj()
                .with("index", Json::Int(i as i64))
                .with("count", Json::Int(rows.len() as i64));
            list.push(item);
        }
        Ok(Json::obj().with("fills", Json::Arr(list)))
    }

    pub fn map_rows(&self, base_dir: Option<&P>, raw_index: &str, map_name: &str) -> Hr<Json> {
        let index: usize = raw_index.trim().parse::<usize>().ok().filter(|&n| n < COUNT).ok_or_else(|| Fail::bad(&format!("index must be 0..{}", COUNT - 1)))?;
        let dir: PB = extras_dir(base_dir)?;
        let file: PB = dir.join(format!("{index}.tsv.zs"));
        if !file.is_file() {
            return Err(Fail::new(404, &format!("enemy_extras/{index}.tsv.zs is not in {}", dir.display())));
        }
        let rows: Arc<Vec<Json>> = self.load_file(&file, index)?;
        let base: &str = crate::place::base_of(map_name);
        let filtered: Vec<Json> = rows.iter().filter(|r| r.get("map").and_then(Json::as_str) == Some(base)).cloned().collect();
        Ok(Json::obj().with("index", Json::Int(index as i64)).with("map", base.into()).with("rows", Json::Arr(filtered)))
    }

    fn load_file(&self, file: &P, index: usize) -> Res<Arc<Vec<Json>>> {
        let mtime: Option<Time> = fs::metadata(file).and_then(|m| m.modified()).ok();
        {
            let guard: MutexGuard<Map<usize, (Option<Time>, Arc<Vec<Json>>)>> = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((cached_mtime, rows)) = guard.get(&index)
                && *cached_mtime == mtime
            {
                return Ok(Arc::clone(rows));
            }
        }
        let bytes: Vec<u8> = fs::read(file)?;
        let raw: Vec<u8> = Zs::new().decompress(&bytes)?;
        let text: String = String::from_utf8(raw).map_err(|e| Error::Msg(format!("enemy_extras/{index}.tsv.zs: invalid utf-8: {e}")))?;
        let parsed: Arc<Vec<Json>> = Arc::new(parse_tsv(&text, index)?);
        let mut guard: MutexGuard<Map<usize, (Option<Time>, Arc<Vec<Json>>)>> = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(index, (mtime, Arc::clone(&parsed)));
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::zs::compress_raw;

    fn temp_modkit(name: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fills-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data").join("enemy_extras")).unwrap();
        d
    }

    fn write_fill_zs(modkit: &P, index: usize, tsv: &str) {
        let comp: Vec<u8> = compress_raw(tsv.as_bytes(), None).unwrap();
        fs::write(modkit.join("data").join("enemy_extras").join(format!("{index}.tsv.zs")), comp).unwrap();
    }

    #[test]
    fn parse_tsv_parses_columns_and_rejects_bad_rows() {
        let line: &str = "extra/horde/BottomOfTheWell/0001\tBottomOfTheWell\t9\tboth\tEnemy_Dekubaba\t9.28\t87.318\t3.631\t1.157\t0.0\tfloor,2.202,12.0\n";
        let rows: Vec<Json> = parse_tsv(line, 3).unwrap();
        assert_eq!(rows.len(), 1);
        let r: &Json = &rows[0];
        assert_eq!(r.get("id").and_then(Json::as_str), Some("fill3:extra/horde/BottomOfTheWell/0001"));
        assert_eq!(r.get("origin").and_then(Json::as_str), Some("fill"));
        assert_eq!(r.get("fill").and_then(Json::as_i64), Some(3));
        assert_eq!(r.get("room").and_then(Json::as_i64), Some(9));
        assert_eq!(r.get("kind").and_then(Json::as_str), Some("Enemy_Dekubaba"));
        assert!(parse_tsv("only\ttwo\n", 0).is_err());
        assert!(parse_tsv("a\tb\t1\tbadage\tk\t0\t0\t0\t0\t0\toffer\n", 0).is_err());
        let bad_num: String = parse_tsv("a\tb\t1\tboth\tk\tabc\t0\t0\t0\t0\toffer\n", 0).unwrap_err().to_string();
        assert!(bad_num.contains("0.tsv line 1") && bad_num.contains("x"), "{bad_num}");
        assert!(parse_tsv("a\tb\t1\tboth\tk\tNaN\t0\t0\t0\t0\toffer\n", 0).is_err());
        assert!(parse_tsv("a\tb\t1\tboth\tk\t0\tinf\t0\t0\t0\toffer\n", 0).is_err());
    }

    #[test]
    fn fills_reads_fixture_reloads_on_mtime_change_and_reports_errors() {
        let d: PB = temp_modkit("cache");
        write_fill_zs(&d, 0, "extra/horde/KokiriForest/0001\tKokiriForest\t\tchild\tEnemy_Keese\t1.0\t2.0\t3.0\t0.0\t0.0\tair,2.0,6.0\nextra/horde/DodongoCavern/0001\tDodongoCavern\t1\tadult\tEnemy_Dodongo\t4.0\t5.0\t6.0\t1.0\t0.0\tfloor,3.0,8.0\n");
        let fills: Fills = Fills::new();
        let sum: Json = fills.summary(Some(&d)).unwrap();
        let arr: &[Json] = sum.get("fills").and_then(Json::as_arr).unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].get("count").and_then(Json::as_i64), Some(2));
        let kokiri: Json = fills.map_rows(Some(&d), "0", "KokiriForest_Child").unwrap();
        assert_eq!(kokiri.get("map").and_then(Json::as_str), Some("KokiriForest"));
        assert_eq!(kokiri.get("rows").and_then(Json::as_arr).map(<[_]>::len), Some(1));
        assert_eq!(fills.map_rows(Some(&d), "1", "KokiriForest").unwrap_err().status, 404);
        assert_eq!(fills.map_rows(Some(&d), "10", "KokiriForest").unwrap_err().status, 400);
        assert_eq!(fills.map_rows(None, "0", "KokiriForest").unwrap_err().status, 409);

        std::thread::sleep(std::time::Duration::from_millis(50));
        write_fill_zs(&d, 0, "extra/horde/KokiriForest/0001\tKokiriForest\t\tchild\tEnemy_Keese\t1.0\t2.0\t3.0\t0.0\t0.0\tair,2.0,6.0\nextra/horde/KokiriForest/0002\tKokiriForest\t\tadult\tEnemy_Wolfos\t2.0\t2.0\t3.0\t0.0\t0.0\tfloor,2.0,6.0\n");
        let reloaded: Json = fills.map_rows(Some(&d), "0", "KokiriForest_Child").unwrap();
        assert_eq!(reloaded.get("rows").and_then(Json::as_arr).map(<[_]>::len), Some(2));

        fs::write(d.join("data").join("enemy_extras").join("2.tsv.zs"), b"not-zstd").unwrap();
        let corrupt: Fail = fills.map_rows(Some(&d), "2", "KokiriForest").unwrap_err();
        assert_eq!(corrupt.status, 422);
        let _ = fs::remove_dir_all(&d);
    }
}
