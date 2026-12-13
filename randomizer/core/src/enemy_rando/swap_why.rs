pub const BOSS: &str = "Enemy_DungeonBoss";
pub const MINIBOSS: &str = "Enemy_MiddleBoss";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    FitMedium,
    FitWide,
    FitTall,
    FitRoof,
    FitUnmeasured,
    FitNoSize,
    FitVoid,
    FitAir,
    FitWater,
    FitRail,
    SameKind,
    Percher,
    NoFloor,
    PointRoom,
    PointUnchecked,
    Keep,
    GateGuards,
}

impl Why {
    pub fn key(self) -> &'static str {
        match self {
            Why::FitMedium => "fit_medium",
            Why::FitWide => "fit_too_wide",
            Why::FitTall => "fit_too_tall",
            Why::FitRoof => "fit_no_roof",
            Why::FitUnmeasured => "fit_unmeasured",
            Why::FitNoSize => "fit_no_size",
            Why::FitVoid => "fit_void",
            Why::FitAir => "fit_air",
            Why::FitWater => "fit_water",
            Why::FitRail => "fit_rail",
            Why::SameKind => "same_kind",
            Why::Percher => "percher",
            Why::NoFloor => "no_floor",
            Why::PointRoom => "point_room",
            Why::PointUnchecked => "point_unchecked",
            Why::Keep => "keep_field",
            Why::GateGuards => "gate_guards_cannot_be_swapped",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Why::FitMedium => "the spot offers none of the surfaces the kind stands on (floor, wall, ceiling, air, water surface, underwater, sand)",
            Why::FitWide => "the kind needs more clear radius than anywhere within 3 m of the spot offers",
            Why::FitTall => "the kind needs more headroom than anywhere within 3 m of the spot that is wide enough",
            Why::FitRoof => "a ceiling kind with no ceiling within 10 m above the spot",
            Why::FitUnmeasured => "the spot's collision could not be measured",
            Why::FitNoSize => "the kind has no known space needs",
            Why::FitVoid => "the kind falls or jumps into voids and the spot's surroundings or room hold one",
            Why::FitAir => "the spot hangs in the air and the kind neither flies nor is known to fall to the floor (a rooted kind would float there)",
            Why::FitWater => "the kind falls or jumps into voids and deep water lies within 10 m of the spot (Dark Link was seen stuck underwater)",
            Why::FitRail => "the kind walks a rail of its own and a void lies near the spot or less than 6 m of wall-free floor lies round it, and the rail the kind walks needs 6 m of safe floor",
            Why::SameKind => "the same kind as the enemy already there",
            Why::Percher => "kinds that perch on walls or ledges only trade places with other perchers",
            Why::NoFloor => "no floor right below the spot that this kind could stand on, or a flier that can't come down to walk here",
            Why::PointRoom => "the placed actor nearest the point belongs to another room than this placement, so the point may be outside its room",
            Why::PointUnchecked => "the map has no walk mesh, so nothing checks the floor under the point",
            Why::Keep => "this enemy is kept as it is in every mix",
            Why::GateGuards => "the guards of this kill room are not allowed to change",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet as Set;

    const ALL: &[Why] = &[
        Why::FitMedium,
        Why::FitWide,
        Why::FitTall,
        Why::FitRoof,
        Why::FitUnmeasured,
        Why::FitNoSize,
        Why::FitVoid,
        Why::FitAir,
        Why::FitWater,
        Why::FitRail,
        Why::SameKind,
        Why::Percher,
        Why::NoFloor,
        Why::PointRoom,
        Why::PointUnchecked,
        Why::Keep,
        Why::GateGuards,
    ];

    #[test]
    fn every_reason_has_its_own_key_and_a_text() {
        let keys: Set<&str> = ALL.iter().map(|w| w.key()).collect();
        assert_eq!(keys.len(), ALL.len());
        assert!(ALL.iter().all(|w| !w.text().is_empty()));
    }
}
