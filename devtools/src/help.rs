pub struct Cmd {
    pub name: &'static str,
    pub words: (usize, usize),
    pub shape: &'static str,
    pub what: &'static str,
    pub opts: &'static [&'static str],
}

const ANY: usize = 99;
const BODY: [&str; 6] = ["--for", "--radius", "--height", "--slope", "--moving", "--any-floor"];
const SPOT: [&str; 8] = ["--for", "--radius", "--height", "--slope", "--moving", "--any-floor", "--drop", "--file"];

pub const CMDS: [Cmd; 23] = [
    Cmd { name: "maps", words: (0, 1), shape: "[text]", what: "the maps, or those whose name holds the text", opts: &[] },
    Cmd { name: "find", words: (1, ANY), shape: "<text>", what: "checks and actors of every map by name, kind or hash", opts: &["--count"] },
    Cmd { name: "actors", words: (1, ANY), shape: "<map> [target]", what: "the actors the files place on a map: hash, place, facing, checks", opts: &["--count", "--all"] },
    Cmd { name: "near", words: (1, ANY), shape: "<target>", what: "where Link stands to use one thing, and where he looks", opts: &["--map", "--any-side", "--any-floor", "--blind", "--radius", "--height", "--slope", "--moving"] },
    Cmd {
        name: "place",
        words: (1, 1),
        shape: "<map>",
        what: "random places on the ground where Link, or an enemy named with --for, fits",
        opts: &["--for", "--radius", "--height", "--slope", "--moving", "--any-floor", "--count", "--seed", "--near", "--within", "--apart"],
    },
    Cmd {
        name: "wall",
        words: (1, 1),
        shape: "<map>",
        what: "random places on a wall for a Skulltula, and where Link stands to see each",
        opts: &["--for", "--radius", "--low", "--high", "--moving", "--any-floor", "--count", "--seed", "--near", "--within", "--apart"],
    },
    Cmd {
        name: "tour",
        words: (2, ANY),
        shape: "<map> <target>",
        what: "a stop for Link at every actor the target names, in a short order",
        opts: &["--from", "--any-side", "--any-floor", "--blind", "--radius", "--height", "--slope", "--moving"],
    },
    Cmd { name: "spot", words: (4, 4), shape: "<map> <x> <y> <z>", what: "whether Link, or an enemy, fits at a place you give, and why not", opts: &SPOT },
    Cmd { name: "floor", words: (4, 4), shape: "<map> <x> <y> <z>", what: "every floor and ceiling above and below a place", opts: &["--reach"] },
    Cmd { name: "judge", words: (1, ANY), shape: "<map> [target]", what: "the rules run on every actor's own place: what they refuse and why", opts: &BODY },
    Cmd {
        name: "audit",
        words: (0, 1),
        shape: "<map> | --all",
        what: "one row per check and actor, and per start position: floor, floor above, buried, walled in, outside, walk mesh, nearest place for Link, whether it stands on a floor, other checks at its spot. --all also lists the checks no actor is known for",
        opts: &["--all", "--seed-file"],
    },
    Cmd {
        name: "show",
        words: (1, ANY),
        shape: "<check>",
        what: "one check: its audit rows, its page link, and where to warp Link to see it. --cut draws the collision round it",
        opts: &["--map", "--cut"],
    },
    Cmd { name: "cut", words: (4, 4), shape: "<map> <x> <y> <z>", what: "a drawing of the collision round any place, from above and cut along +z. --cut names the file", opts: &["--cut", "--radius", "--height", "--slope", "--moving", "--any-floor"] },
    Cmd { name: "ray", words: (4, 4), shape: "<map> <x> <y> <z>", what: "the first collision that stops Link on a line from a place, to a second place or along a direction", opts: &["--to", "--dir", "--length", "--file"] },
    Cmd { name: "count", words: (1, 1), shape: "<map>", what: "how many actors of each kind a map has", opts: &[] },
    Cmd { name: "datacount", words: (0, 0), shape: "", what: "what each filter marks over every map", opts: &["--limit"] },
    Cmd {
        name: "movers",
        words: (0, 1),
        shape: "[map]",
        what: "the floors and boxes of collision that moves or is switched, per map, for gen-extra-enemies. With --placements, how many generated placements stand on or in them, per map",
        opts: &["--placements"],
    },
    Cmd {
        name: "reshuffle",
        words: (0, 1),
        shape: "<map> | --all",
        what: "replace one map and age's generated enemies in the --placements file with fresh random ones, as the Reshuffle random button does, and say what changed. --all does every map and age at its default target, in one write",
        opts: &["--placements", "--target", "--seed", "--all"],
    },
    Cmd { name: "check-actor", words: (1, 1), shape: "<kind>", what: "validate an actor pack's components, BFRES skeleton/materials/shapes, anims, bone refs, and RSDB rows", opts: &[] },
    Cmd {
        name: "water",
        words: (1, 4),
        shape: "<map> [<x> <y> <z>]",
        what: "the water actors of a map (place, turn, scale, model, footprint), or whether a place is under a water surface: surface_y, depth, the actor",
        opts: &["--file"],
    },
    Cmd {
        name: "save-build",
        words: (0, 0),
        shape: "--recipe <file.json> --base <progress.sav> --out <progress.sav>",
        what: "apply a recipe JSON to a base progress.sav without a game dump",
        opts: &["--recipe", "--base", "--out"],
    },
    Cmd {
        name: "verify-placements",
        words: (0, 0),
        shape: "[--placements <enemy_placements.json>] [--gates] [--fireballs] [--map <map>]",
        what: "check extra enemy placements, gate barriers/guards, and fireball anchors/slugs against real Phive collision",
        opts: &["--placements", "--gates", "--fireballs", "--map"],
    },
    Cmd { name: "help", words: (0, 1), shape: "[command]", what: "this text", opts: &[] },
];

pub const ALWAYS: [&str; 5] = ["--open", "--game", "--update", "--mod", "--text"];

const OPTS: [(&str, &str); 39] = [
    ("--gates", "check gate barrier walls and gate guards against real Phive collision"),
    ("--fireballs", "check fireball storm anchors and Torch Slugs against real Phive collision"),
    ("--recipe", "<file.json>: save recipe JSON (recipe_version 1) to apply to --base"),
    ("--base", "<progress.sav>: input save file to read (never overwritten)"),
    ("--out", "<progress.sav>: output save file to write atomically"),
    ("--placements", "<enemy_placements.json>: movers counts the generated rows of this file that stand on or in collision that moves, per map. reshuffle changes this file"),
    ("--target", "<number>: how many enemies the map and age should hold in all (10 x its vanilla enemies in the goal)"),
    ("--to", "<x,y,z>: the line ends here (no spaces). The other end is the place given"),
    ("--dir", "<x,y,z>: the line runs this way from the place with length --length"),
    ("--length", "<units>: how long a line along --dir is (50; 0.1 to 200)"),
    ("--file", "<points.json>: answer for every point of a list of {map, x, y, z} in one answer, in place of the map and the three numbers. The list holds 1 to 500 points, the file at most 1 MB"),
    ("--drop", "<units>: judge where Link lands after falling at most this far from the place, and say how far he fell (0)"),
    ("--all", "every map or every actor, in one answer"),
    ("--cut", "<file.svg>: write the collision round the check, or round the place of cut, as a drawing. It is refused if the file exists, its folder doesn't, or it is inside a git work tree"),
    ("--seed-file", "<file>: a .ootrr seed whose rows get the item it places there (a race seed places none)"),
    ("--open", "doors, boulders and whatever else moves or is switched are left out"),
    ("--game", "<folder or package>: the game, defaulting to the folder that OOTRR_ROMFS names"),
    ("--update", "<folder or package>: the game's update"),
    ("--mod", "<folder>: a built mod, whose actors replace the game's; may be given again"),
    ("--text", "lines to read instead of JSON"),
    ("--count", "<number>: how many to print"),
    ("--map", "<map>: the map to look on"),
    ("--any-side", "any side of the thing, not only its front"),
    ("--for", "<enemy>: the size of that enemy instead of Link's"),
    ("--radius", "<units>: room needed on every side (0.3 to 50)"),
    ("--height", "<units>: room needed overhead (1 to 50)"),
    ("--slope", "<degrees>: the steepest ground"),
    ("--moving", "ground and walls that move or are switched can be stood on and hung on"),
    ("--any-floor", "floors off the walk mesh, or that nothing of the map stands on, count too"),
    ("--blind", "a place from which something is between Link and the thing counts too"),
    ("--seed", "<text>: the same seed gives the same places"),
    ("--near", "<x,y,z>, or a thing on the map: only places round it"),
    ("--within", "<units>: how far from --near (20)"),
    ("--apart", "<units>: how far the places are from each other"),
    ("--low", "<units>: lowest on the wall, from the floor (2)"),
    ("--high", "<units>: highest on the wall, from the floor (6)"),
    ("--from", "<x,y,z>: where the tour starts"),
    ("--reach", "<units>: how far above and below (5)"),
    ("--limit", "<number>: at most this many maps"),
];

const TAIL: &str = "\
The answer is one line of JSON on stdout. Nothing is moved or served, and the
only files any command writes are the drawing of show --cut and cut, and the
placements file reshuffle is given.
yaw is in degrees: 0 looks along +z, 90 along +x, 180 along -z, -90 along -x.
Places are computed from the game's files, walked by nobody. Only water asks
about water, and whether a way leads there isn't checked. A refusal names the actor or wall in the way.
Exit code: 0 answered, 1 nothing fits or is found (the reasons are in the JSON),
2 not understood or more than one thing it could be (the choices are in the JSON),
3 audit and show only: answered, but something of the files could not be read.
";

pub fn cmd(name: &str) -> Option<&'static Cmd> {
    CMDS.iter().find(|c| c.name == name)
}

fn opt(name: &str) -> String {
    let what: &str = OPTS.iter().find(|o| o.0 == name).map(|o| o.1).unwrap_or("");
    let gap: &str = if what.starts_with('<') { " " } else { ": " };
    format!("  {name}{gap}{what}\n")
}

pub fn all() -> String {
    let mut out: String = String::from("ootrr-devtools <command>: places on the game's maps, from its files\n\n");
    for c in &CMDS {
        out += &format!("  {:<38}{}\n", format!("{} {}", c.name, c.shape), c.what);
    }
    out += "\nEvery command takes:\n";
    out += &ALWAYS.map(opt).concat();
    out + "ootrr-devtools help <command> has a command's own options.\n\n" + TAIL
}

pub fn one(c: &Cmd) -> String {
    let own: String = c.opts.iter().copied().map(opt).collect::<Vec<String>>().concat();
    format!("ootrr-devtools {} {}\n{}\n\n{own}{}\n{TAIL}", c.name, c.shape, c.what, ALWAYS.map(opt).concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opts::MOST;

    #[test]
    fn every_option_of_every_command_is_told() {
        for c in &CMDS {
            for o in c.opts.iter().chain(&ALWAYS) {
                assert!(OPTS.iter().any(|x| x.0 == *o && !x.1.is_empty()), "{} {o}", c.name);
                assert!(one(c).contains(&opt(o)));
            }
            assert!(all().contains(c.what));
        }
    }

    #[test]
    fn the_help_lists_cut_and_its_file_option() {
        assert!(all().contains("cut <map> <x> <y> <z>"));
        let c: &Cmd = cmd("cut").unwrap();
        assert!(c.opts.contains(&"--cut") && one(c).contains("--cut <file.svg>"));
        assert!(cmd("show").is_some_and(|s| s.opts.contains(&"--cut")));
    }

    #[test]
    fn the_help_lists_ray_and_its_options_and_no_other_command_takes_them() {
        assert!(all().contains("ray <map> <x> <y> <z>"));
        let c: &Cmd = cmd("ray").unwrap();
        for o in ["--to <x,y,z>", "--dir <x,y,z>", "--length <units>"] {
            assert!(one(c).contains(o), "{o}");
        }
        for o in ["--to", "--dir", "--length"] {
            assert_eq!(CMDS.iter().filter(|c| c.opts.contains(&o)).count(), 1, "{o}");
        }
    }

    #[test]
    fn the_help_of_spot_lists_drop_and_no_other_command_takes_it() {
        let c: &Cmd = cmd("spot").unwrap();
        assert!(c.opts.contains(&"--drop") && one(c).contains("--drop <units>"));
        assert!(CMDS.iter().filter(|c| c.opts.contains(&"--drop")).count() == 1);
    }

    #[test]
    fn the_help_of_spot_water_and_ray_lists_file_and_no_other_command_takes_it() {
        for name in ["spot", "water", "ray"] {
            let c: &Cmd = cmd(name).unwrap();
            assert!(c.opts.contains(&"--file") && one(c).contains("--file <points.json>"));
            assert!(one(c).contains(&MOST.to_string()));
        }
        assert!(CMDS.iter().filter(|c| c.opts.contains(&"--file")).count() == 3);
    }
}
