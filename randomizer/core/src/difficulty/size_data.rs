use std::collections::BTreeMap as Tree;
use std::sync::OnceLock as Once;

use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};

pub const JSON: &str = include_str!("../../../../data/enemy_sizes.json");
pub const FILE: &str = "data/enemy_sizes.json";
pub const VERSION: i64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Xs,
    S,
    M,
    L,
    Xl,
}

impl Tier {
    pub const ALL: [Tier; 5] = [Tier::Xs, Tier::S, Tier::M, Tier::L, Tier::Xl];

    pub fn key(self) -> &'static str {
        match self {
            Tier::Xs => "XS",
            Tier::S => "S",
            Tier::M => "M",
            Tier::L => "L",
            Tier::Xl => "XL",
        }
    }

    pub fn of(k: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.key() == k)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overrides {
    pub color_frame: Option<f64>,
    pub hp: Option<i64>,
    pub damage: Option<i64>,
    pub pins: Vec<(String, J)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SizeSpec {
    pub actor: String,
    pub scale: f64,
    pub hp_mult: f64,
    pub damage_mult: f64,
    pub speed_mult: f64,
    pub turn_speed_mult: f64,
    pub attack_interval_mult: f64,
    pub sight_mult: f64,
    pub hand_tuned: bool,
    pub overrides: Overrides,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SizeTable {
    pub version: i64,
    pub weights: Tree<Tier, u32>,
    pub kinds: Tree<String, Tree<Tier, SizeSpec>>,
}

impl SizeTable {
    pub fn spec(&self, kind: &str, tier: Tier) -> Option<&SizeSpec> {
        self.kinds.get(kind)?.get(&tier)
    }

    pub fn tiers(&self, kind: &str) -> Vec<Tier> {
        let own: Option<&Tree<Tier, SizeSpec>> = self.kinds.get(kind);
        Tier::ALL.into_iter().filter(|t| *t == Tier::M || own.is_some_and(|o| o.contains_key(t))).collect()
    }
}

pub fn sized_actor_name(base: &str, tier: Tier) -> String {
    let rest: &str = base.strip_prefix("Enemy_").unwrap_or(base);
    let stem: &str = rest.strip_prefix("C_").unwrap_or(rest);
    format!("Enemy_C_{}_{stem}", tier.key())
}

pub fn base_kind_of<'a>(actor: &str, table: &'a SizeTable) -> Option<&'a str> {
    table.kinds.iter().find(|(_, tiers)| tiers.values().any(|s| s.actor == actor)).map(|(k, _)| k.as_str())
}

pub fn is_sized_of(actor: &str, base: &str) -> bool {
    Tier::ALL.into_iter().filter(|t| *t != Tier::M).any(|t| sized_actor_name(base, t) == actor)
}

pub fn sized_names(base: &str) -> Vec<String> {
    Tier::ALL.into_iter().filter(|t| *t != Tier::M).map(|t| sized_actor_name(base, t)).collect()
}

pub fn sources() -> Vec<String> {
    match table() {
        Ok(t) => t.kinds.keys().filter(|k| !k.starts_with("Enemy_C_")).map(|k| format!("Pack/Actor/{k}.pack.zs")).collect(),
        Err(_) => Vec::new(),
    }
}

fn bad(what: &str) -> E {
    E::Msg(format!("enemy sizes: {FILE}: {what}"))
}

fn obj<'a>(j: &'a J, what: &str) -> Res<&'a [(String, J)]> {
    j.as_obj().ok_or_else(|| bad(&format!("{what} is not an object")))
}

fn mult(j: &J, k: &str, at: &str) -> Res<f64> {
    let v: f64 = j.get(k).and_then(J::as_f64).ok_or_else(|| bad(&format!("{at}: field {k} is not a number")))?;
    if !v.is_finite() || v <= 0.0 {
        return Err(bad(&format!("{at}: field {k} must be above zero")));
    }
    Ok(v)
}

fn maybe<T>(j: &J, k: &str, at: &str, f: fn(&J) -> Option<T>) -> Res<Option<T>> {
    match j.get(k) {
        None => Err(bad(&format!("{at}: field {k} is missing"))),
        Some(J::Null) => Ok(None),
        Some(v) => f(v).map(Some).ok_or_else(|| bad(&format!("{at}: field {k} has the wrong type"))),
    }
}

fn overrides(j: &J, at: &str) -> Res<Overrides> {
    let o: &J = j.get("overrides").ok_or_else(|| bad(&format!("{at}: field overrides is missing")))?;
    let pins: Vec<(String, J)> = obj(o.get("pins").ok_or_else(|| bad(&format!("{at}: field pins is missing")))?, &format!("{at} pins"))?.to_vec();
    let hp: Option<i64> = maybe(o, "hp", at, J::as_i64)?;
    let damage: Option<i64> = maybe(o, "damage", at, J::as_i64)?;
    if hp.is_some_and(|v| v < 1) || damage.is_some_and(|v| v < 1) {
        return Err(bad(&format!("{at}: an exact hp or damage must be at least 1")));
    }
    Ok(Overrides { color_frame: maybe(o, "color_frame", at, J::as_f64)?, hp, damage, pins })
}

fn spec(kind: &str, tier: Tier, j: &J) -> Res<SizeSpec> {
    let at: String = format!("{kind} {}", tier.key());
    let actor: String = j.get("actor").and_then(J::as_str).ok_or_else(|| bad(&format!("{at}: field actor is not text")))?.to_string();
    let want: String = sized_actor_name(kind, tier);
    if actor != want {
        return Err(bad(&format!("{at}: actor {actor} should be {want}")));
    }
    let hand_tuned: bool = match j.get("hand_tuned") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(&format!("{at}: field hand_tuned is not true or false")))?,
    };
    Ok(SizeSpec {
        actor,
        scale: mult(j, "scale", &at)?,
        hp_mult: mult(j, "hp_mult", &at)?,
        damage_mult: mult(j, "damage_mult", &at)?,
        speed_mult: mult(j, "speed_mult", &at)?,
        turn_speed_mult: mult(j, "turn_speed_mult", &at)?,
        attack_interval_mult: mult(j, "attack_interval_mult", &at)?,
        sight_mult: mult(j, "sight_mult", &at)?,
        hand_tuned,
        overrides: overrides(j, &at)?,
    })
}

pub fn parse(t: &str) -> Res<SizeTable> {
    let j: J = js::parse(t).map_err(|e| bad(&e.to_string()))?;
    let version: i64 = j.get("version").and_then(J::as_i64).ok_or_else(|| bad("field version is not a whole number"))?;
    if version != VERSION {
        return Err(bad(&format!("version {version} is not {VERSION}")));
    }
    let mut weights: Tree<Tier, u32> = Tree::new();
    for (k, v) in obj(j.get("weights").ok_or_else(|| bad("field weights is missing"))?, "weights")? {
        let tier: Tier = Tier::of(k).ok_or_else(|| bad(&format!("weights: {k} is not a size tier")))?;
        let w: u32 = v.as_i64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(&format!("weights: {k} is not a whole number from 0")))?;
        weights.insert(tier, w);
    }
    if weights.len() != Tier::ALL.len() || weights.values().sum::<u32>() == 0 {
        return Err(bad("weights must give every tier from XS to XL and not all be zero"));
    }
    let mut kinds: Tree<String, Tree<Tier, SizeSpec>> = Tree::new();
    let mut seen: Tree<String, String> = Tree::new();
    for (kind, tiers) in obj(j.get("kinds").ok_or_else(|| bad("field kinds is missing"))?, "kinds")? {
        if !kind.starts_with("Enemy_") {
            return Err(bad(&format!("{kind} is not an enemy kind")));
        }
        let mut own: Tree<Tier, SizeSpec> = Tree::new();
        for (k, v) in obj(tiers, kind)? {
            let tier: Tier = Tier::of(k).filter(|t| *t != Tier::M).ok_or_else(|| bad(&format!("{kind}: {k} is not a sized tier")))?;
            let s: SizeSpec = spec(kind, tier, v)?;
            if let Some(other) = seen.insert(s.actor.clone(), kind.clone()) {
                return Err(bad(&format!("{} is the clone of both {other} and {kind}", s.actor)));
            }
            own.insert(tier, s);
        }
        if own.is_empty() || kinds.insert(kind.clone(), own).is_some() {
            return Err(bad(&format!("{kind} is empty or listed twice")));
        }
    }
    Ok(SizeTable { version, weights, kinds })
}

pub fn table() -> Res<&'static SizeTable> {
    static T: Once<Result<SizeTable, String>> = Once::new();
    T.get_or_init(|| parse(JSON).map_err(|e| e.to_string())).as_ref().map_err(|e| E::Msg(e.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_table_parses_with_all_79_kinds() {
        let t: &SizeTable = table().unwrap();
        assert_eq!(t.version, 1);
        assert_eq!(t.kinds.len(), 79);
        let specs: usize = t.kinds.values().map(|k| k.len()).sum();
        assert_eq!(specs, 78 * 4 + 2);
        assert_eq!(t.tiers("Enemy_Tailpasaran"), vec![Tier::M, Tier::L, Tier::Xl]);
        assert_eq!(t.tiers("Enemy_Stalfos"), Tier::ALL.to_vec());
        assert_eq!(t.tiers("Enemy_Nobody"), vec![Tier::M]);
        println!("SIZES {} kinds, {specs} sized clones", t.kinds.len());
    }

    #[test]
    fn sources_name_every_vanilla_base_pack_and_skip_custom_kinds() {
        let t: &SizeTable = table().unwrap();
        let s: Vec<String> = sources();
        let vanilla: usize = t.kinds.keys().filter(|k| !k.starts_with("Enemy_C_")).count();
        assert_eq!(s.len(), vanilla);
        assert!(s.contains(&"Pack/Actor/Enemy_Stalfos.pack.zs".to_string()));
        assert!(s.iter().all(|p| !p.contains("Enemy_C_")));
    }

    #[test]
    fn the_weights_sum_to_100() {
        let t: &SizeTable = table().unwrap();
        assert_eq!(t.weights.values().sum::<u32>(), 100);
        assert_eq!(t.weights.keys().copied().collect::<Vec<Tier>>(), Tier::ALL.to_vec());
    }

    #[test]
    fn every_clone_name_maps_back_to_its_base_kind() {
        let t: &SizeTable = table().unwrap();
        for (kind, tiers) in &t.kinds {
            for (tier, s) in tiers {
                assert_eq!(sized_actor_name(kind, *tier), s.actor);
                assert_eq!(base_kind_of(&s.actor, t), Some(kind.as_str()), "{}", s.actor);
                assert_eq!(s.scale < 1.0, *tier < Tier::M, "{}", s.actor);
            }
        }
        assert_eq!(base_kind_of("Enemy_Stalfos", t), None);
        assert_eq!(base_kind_of("Enemy_C_M_Stalfos", t), None);
    }

    #[test]
    fn sized_names_cover_the_four_clone_tiers_only() {
        assert_eq!(sized_names("Enemy_C_Leever"), vec!["Enemy_C_XS_Leever", "Enemy_C_S_Leever", "Enemy_C_L_Leever", "Enemy_C_XL_Leever"]);
        assert!(is_sized_of("Enemy_C_XL_Leever", "Enemy_C_Leever"));
        assert!(is_sized_of("Enemy_C_XS_Stalfos", "Enemy_Stalfos"));
        assert!(!is_sized_of("Enemy_C_M_Stalfos", "Enemy_Stalfos"));
        assert!(!is_sized_of("Enemy_Stalfos", "Enemy_Stalfos"));
        assert!(!is_sized_of("Enemy_C_XL_LeeverGiant", "Enemy_C_Leever"));
    }

    #[test]
    fn clone_names_drop_the_enemy_and_custom_prefixes() {
        assert_eq!(sized_actor_name("Enemy_Stalfos", Tier::Xs), "Enemy_C_XS_Stalfos");
        assert_eq!(sized_actor_name("Enemy_C_BeamosLongRange", Tier::Xl), "Enemy_C_XL_BeamosLongRange");
        assert_eq!(sized_actor_name("Enemy_Cucco", Tier::L), "Enemy_C_L_Cucco");
        assert_eq!(sized_actor_name("Odd", Tier::S), "Enemy_C_S_Odd");
        assert_eq!(Tier::ALL.map(|t| Tier::of(t.key())), Tier::ALL.map(Some));
        assert_eq!(Tier::of("xl"), None);
    }

    #[test]
    fn bad_tables_are_refused() {
        let ok: &str = r#"{"version": 1, "weights": {"XS": 1, "S": 1, "M": 1, "L": 1, "XL": 1}, "kinds": {"Enemy_A": {"L": {"actor": "Enemy_C_L_A", "scale": 1.5, "hp_mult": 1.5, "damage_mult": 1.2, "speed_mult": 0.8, "turn_speed_mult": 0.8, "attack_interval_mult": 1.2, "sight_mult": 1.1, "overrides": {"color_frame": null, "hp": 7, "damage": null, "pins": {}}}}}}"#;
        let t: SizeTable = parse(ok).unwrap();
        assert_eq!(t.spec("Enemy_A", Tier::L).unwrap().overrides.hp, Some(7));
        for (from, to) in [
            (r#""version": 1"#, r#""version": 2"#),
            (r#""XL": 1}"#, r#""XL": -1}"#),
            (r#", "XL": 1}"#, "}"),
            ("Enemy_C_L_A", "Enemy_C_L_B"),
            (r#""scale": 1.5"#, r#""scale": 0"#),
            (r#""hp": 7"#, r#""hp": 0"#),
            (r#", "damage": null"#, ""),
            (r#"{"L": {"#, r#"{"M": {"#),
            (r#""pins": {}"#, r#""pins": []"#),
        ] {
            let e: String = parse(&ok.replace(from, to)).unwrap_err().to_string();
            assert!(e.contains(FILE), "{to}: {e}");
        }
    }
}
