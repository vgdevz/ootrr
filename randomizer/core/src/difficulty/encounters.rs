use std::f32::consts::{FRAC_PI_2, PI};

use crate::byml::Node;
use crate::difficulty::ambush::{actor, euler, fresh, Frame};
use crate::difficulty::wake;

pub const HAND: &str = "Enemy_DeadHand";
pub const FINGERS: &str = "Enemy_DeadHand_Hand";
pub const KNIGHT: &str = "Enemy_IronKnuckle_Silver";
pub const LEAF: &str = "Enemy_Scrub_Mad_Leaf";
pub const FIRST_ADULT: &str = "HavePlayedEvent.Dm_TimeTemple_0065";
pub const LAKE_FULL: &str = "HavePlayedEvent.Dm_LakeHrl_0020";
pub const ADULT: &str = "HyruleField_Adult";
pub const SEED: &str = "ootrr special encounters";
pub const GROUPS: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const RING: f32 = 3.0;
pub const APPEAR: f32 = 3.5;
pub const NOTE: &str = "Special encounters: Dead Hand waits in the Hyrule Field and Death Mountain holes, an Iron Knuckle patrols Hyrule Field, Like Likes and Octoroks guard Lake Hylia, Guays flock over child Hyrule Field, Mad Scrubs hide near Lon Lon Ranch, and long-sight Beamos line the adult Temple of Time.";

fn next(raws: &[&[u8]], taken: &mut Vec<u64>, seed: &str) -> u64 {
    let mut n: u32 = 0;
    loop {
        let h: u64 = fresh(raws, &format!("{seed} {n}"));
        if !taken.contains(&h) {
            taken.push(h);
            return h;
        }
        n += 1;
    }
}

fn reference(src: u64, dst: u64) -> Node {
    let mut l: Node = Node::Map(Vec::new());
    l.set("Dst", Node::U64(dst));
    l.set("Gyaml", Node::Str("Reference".to_string()));
    l.set("Name", Node::Str("Reference".to_string()));
    l.set("Src", Node::U64(src));
    l
}

pub fn dead_hand_nodes(at: [f32; 3], turn: f32, raws: &[&[u8]], seed: &str) -> (Node, Vec<Node>) {
    let mut taken: Vec<u64> = Vec::new();
    let body: u64 = next(raws, &mut taken, &format!("{seed} body"));
    let ring: Frame = Frame { at, yaw: turn };
    let spots: [([f32; 3], f32, Option<(&str, Node)>); 4] = [
        ([0.0, 0.0, -RING], 0.0, Some(("DeadHandHand_IsEnableAppearDelay", Node::Bool(false)))),
        ([0.0, 0.0, RING], PI, Some(("DeadHandHand_AppearOrderNum", Node::I32(2)))),
        ([-RING, 0.0, 0.0], FRAC_PI_2, Some(("DeadHandHand_AppearOrderNum", Node::I32(3)))),
        ([RING, 0.0, 0.0], -FRAC_PI_2, Some(("DeadHandHand_AppearOrderNum", Node::I32(3)))),
    ];
    let mut hands: Vec<Node> = Vec::new();
    let mut ids: Vec<u64> = Vec::new();
    for (i, (off, face, dynamic)) in spots.iter().enumerate() {
        let id: u64 = next(raws, &mut taken, &format!("{seed} hand {i}"));
        let mut h: Node = actor(FINGERS, id, ring.point(*off), euler(0.0, ring.turn(*face)));
        if let Some((k, v)) = dynamic {
            h.set("Dynamic", Node::Map(vec![(k.to_string(), v.clone())]));
        }
        hands.push(h);
        ids.push(id);
    }
    let mut b: Node = actor(HAND, body, at, [0.0; 3]);
    b.set(
        "Dynamic",
        Node::Map(vec![
            ("DeadHand_HoldActorCancelSleepFrame".to_string(), Node::F32(1800.0)),
            ("DeadHand_IsManageHandNumByLife".to_string(), Node::Bool(true)),
            ("DeadHand_RangeOfAppearArea".to_string(), Node::F32(APPEAR)),
            ("Drop__DropTable".to_string(), Node::Str("None".to_string())),
        ]),
    );
    b.set("Links", Node::Arr(ids.iter().map(|i| reference(body, *i)).collect()));
    b.set("Name", Node::Str("DeadHand".to_string()));
    (b, hands)
}

pub fn knight_node(at: [f32; 3], turn: f32, raws: &[&[u8]], seed: &str) -> Node {
    let mut taken: Vec<u64> = Vec::new();
    let id: u64 = next(raws, &mut taken, seed);
    let mut k: Node = actor(KNIGHT, id, at, euler(0.0, turn));
    k.set("Dynamic", Node::Map(vec![("Drop__DropTable".to_string(), Node::Str("None".to_string())), (wake::KEY.to_string(), Node::Bool(true))]));
    k
}
