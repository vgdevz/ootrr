use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::rsizetable::Rst;
use crate::sarc::Entry;

pub const SHAPE_DIR: &str = "Phive/ShapeParam/";
pub const SHAPE_EXT: &str = ".phive__ShapeParam.bgyml";
pub const SET_DIR: &str = "Phive/ControllerSetParam/";
pub const SET_EXT: &str = ".phive__ControllerSetParam.bgyml";
pub const PHYSICS_DIR: &str = "Component/Physics/";
pub const PHYSICS_EXT: &str = ".engine__component__PhysicsParam.bgyml";
pub const SHAPE_KINDS: &[&str] = &["AutoCalc", "Box", "Capsule", "Cone", "Cylinder", "Polytope", "InstancingCompound", "Prism", "Sphere"];
pub const LENGTHS: &[&str] = &["Radius", "HeightHead", "HeightShoulder", "HalfExtents", "Center", "CenterA", "CenterB", "Min", "Max", "OffsetTranslation", "Vertices", "Top", "Bottom", "ConvexRadius"];
pub const MAX_PARENTS: usize = 4;

pub fn physics_file(class: &str) -> String {
    format!("{PHYSICS_DIR}{class}{PHYSICS_EXT}")
}

pub fn set_file(class: &str) -> String {
    format!("{SET_DIR}{class}{SET_EXT}")
}

pub fn work(p: &str) -> String {
    match p.strip_suffix(".bgyml") {
        Some(s) => format!("Work/{s}.gyml"),
        None => format!("Work/{p}"),
    }
}

pub fn unwork(p: &str) -> Option<String> {
    let s: &str = p.strip_prefix("Work/")?.strip_suffix(".gyml")?;
    Some(format!("{s}.bgyml"))
}

fn entry<'a>(es: &'a [Entry], p: &str) -> Option<&'a Entry> {
    es.iter().find(|e| e.name == p)
}

fn named(p: &str, raw: &[u8]) -> Res<Byml> {
    Byml::parse(raw).map_err(|x| E::Msg(format!("enemy sizes: {p}: {x}")))
}

fn parent_path(n: &Node) -> Option<String> {
    n.get("$parent").and_then(|v| v.as_str()).and_then(unwork)
}

fn length(n: &mut Node, s: f32) {
    match n {
        Node::F32(v) => *v *= s,
        Node::Map(m) => m.iter_mut().for_each(|(_, v)| length(v, s)),
        Node::Arr(a) => a.iter_mut().for_each(|v| length(v, s)),
        _ => {}
    }
}

fn walk(n: &mut Node, s: f32) {
    match n {
        Node::Map(m) => {
            for (k, v) in m.iter_mut() {
                match k.as_str() {
                    "Volume" => length(v, s * s * s),
                    "Tensor" => length(v, s * s),
                    "HeightStep" => {
                        if let Node::F32(h) = v {
                            if *h > 0.0 {
                                *h *= s;
                            }
                        }
                    }
                    l if LENGTHS.contains(&l) => length(v, s),
                    _ => walk(v, s),
                }
            }
        }
        Node::Arr(a) => a.iter_mut().for_each(|v| walk(v, s)),
        _ => {}
    }
}

pub fn flat_shape(es: &[Entry], raw: &[u8]) -> Res<Byml> {
    let mut y: Byml = Byml::parse(raw)?;
    for _ in 0..MAX_PARENTS {
        let Some(up) = parent_path(&y.root) else {
            return Ok(y);
        };
        let mut parent: Byml = named(&up, &entry(es, &up).ok_or_else(|| E::Msg(format!("enemy sizes: the parent shape {up} is not in the pack")))?.data)?;
        if let Node::Map(m) = &y.root {
            for (k, v) in m.iter().filter(|(k, _)| k != "$parent") {
                parent.root.set(k, v.clone());
            }
        }
        y = parent;
    }
    if y.root.get("$parent").is_some() {
        return Err(E::Msg("enemy sizes: a collision shape has too many parents".to_string()));
    }
    Ok(y)
}

fn checked(scale: f32) -> Res<f32> {
    if scale.is_finite() && scale > 0.0 {
        Ok(scale)
    } else {
        Err(E::Msg(format!("enemy sizes: {scale} is not a usable size scale")))
    }
}

pub fn scaled_shape(es: &[Entry], raw: &[u8], scale: f32) -> Res<Vec<u8>> {
    let s: f32 = checked(scale)?;
    let mut y: Byml = flat_shape(es, raw)?;
    let Node::Map(m) = &y.root else {
        return Err(E::Msg("enemy sizes: a collision shape is not a map".to_string()));
    };
    if let Some((k, _)) = m.iter().find(|(k, _)| !SHAPE_KINDS.contains(&k.as_str())) {
        return Err(E::Msg(format!("enemy sizes: a collision shape holds the unknown part {k}")));
    }
    if let Some(Node::Map(c)) = y.root.get("InstancingCompound") {
        if c.iter().any(|(_, v)| !matches!(v, Node::Arr(a) if a.is_empty())) {
            return Err(E::Msg("enemy sizes: a collision shape holds instanced parts".to_string()));
        }
    }
    walk(&mut y.root, s);
    y.write()
}

pub fn shape_name(class: &str, base: &str, path: &str) -> Option<String> {
    let stem: &str = path.strip_prefix(SHAPE_DIR)?.strip_suffix(SHAPE_EXT)?;
    let tail: &str = stem.strip_prefix(base).unwrap_or(stem).trim_start_matches('_');
    Some(format!("{SHAPE_DIR}{class}_{tail}{SHAPE_EXT}"))
}

fn inherited(es: &[Entry], set: &Node, base: &str) -> Res<Node> {
    let none = || E::Msg(format!("enemy sizes: the controller set of {base} lists no shapes"));
    let mut at: Node = set.clone();
    for _ in 0..MAX_PARENTS {
        let up: String = parent_path(&at).ok_or_else(none)?;
        at = Byml::view(&entry(es, &up).ok_or_else(|| E::Msg(format!("enemy sizes: a parent controller set of {base} is not in its pack")))?.data)?;
        if let Some(n) = at.get("ShapeNamePathAry") {
            return Ok(n.clone());
        }
    }
    Err(none())
}

fn holds_null(n: &Node) -> bool {
    match n {
        Node::Null => true,
        Node::Map(m) => m.iter().any(|(_, v)| holds_null(v)),
        Node::Arr(a) => a.iter().any(holds_null),
        _ => false,
    }
}

pub fn controller_set(es: &[Entry], base: &str, path: &str) -> Res<Byml> {
    let raw: &[u8] = &entry(es, path).ok_or_else(|| E::Msg(format!("enemy sizes: the controller set of {base} is not in its pack")))?.data;
    let mut set: Byml = match Byml::parse(raw) {
        Ok(y) => y,
        Err(_) => {
            let v: Node = Byml::view(raw)?;
            let own: Vec<(String, Node)> = v.get("ShapeNamePathAry").map(|n| vec![("ShapeNamePathAry".to_string(), n.clone())]).unwrap_or_default();
            let mut root: Vec<(String, Node)> = vec![("$parent".to_string(), Node::Str(work(path)))];
            root.extend(own);
            Byml { root: Node::Map(root), version: 7, big: false }
        }
    };
    if set.root.get("ShapeNamePathAry").is_none() {
        let list: Node = inherited(es, &set.root, base)?;
        set.root.set("ShapeNamePathAry", list);
    }
    if set.root.get("ShapeNamePathAry").is_some_and(holds_null) {
        return Err(E::Msg(format!("enemy sizes: the shape list of {path} holds a hash map the writer cannot keep")));
    }
    Ok(set)
}

pub fn physics_entries(es: &[Entry], base: &str, class: &str, physics: &str, scale: f32) -> Res<Vec<Entry>> {
    let s: f32 = checked(scale)?;
    let phys_bytes: &Entry = entry(es, physics).ok_or_else(|| E::Msg(format!("enemy sizes: {base} has no physics file in its pack")))?;
    let mut phys: Byml = named(physics, &phys_bytes.data)?;
    let set_path: String = phys.root.get("ControllerSetPath").and_then(|v| v.as_str()).and_then(unwork).ok_or_else(|| E::Msg(format!("enemy sizes: {base} has no controller set path")))?;
    let mut set: Byml = controller_set(es, base, &set_path)?;
    let mut out: Vec<Entry> = Vec::new();
    let Some(Node::Arr(shapes)) = set.root.get_mut("ShapeNamePathAry") else {
        return Err(E::Msg(format!("enemy sizes: the controller set of {base} lists no shapes")));
    };
    for sh in shapes.iter_mut() {
        let at: String = sh.get("FilePath").and_then(|v| v.as_str()).and_then(unwork).ok_or_else(|| E::Msg(format!("enemy sizes: a shape path of {base} is not a file path")))?;
        let to: String = shape_name(class, base, &at).ok_or_else(|| E::Msg(format!("enemy sizes: {at} is not a shape file")))?;
        if !out.iter().any(|e| e.name == to) {
            let src: &Entry = entry(es, &at).ok_or_else(|| E::Msg(format!("enemy sizes: the shape {at} of {base} is not in its pack")))?;
            let data: Vec<u8> = scaled_shape(es, &src.data, s).map_err(|x| E::Msg(format!("enemy sizes: {at}: {x}")))?;
            out.push(Entry { name: to.clone(), data });
        }
        sh.set("FilePath", Node::Str(work(&to)));
    }
    let set_name: String = set_file(class);
    phys.root.set("ControllerSetPath", Node::Str(work(&set_name)));
    out.push(Entry { name: set_name, data: set.write()? });
    out.push(Entry { name: physics_file(class), data: phys.write()? });
    Ok(out)
}

pub fn chain_size(rst: &Rst, raw: &[u8], own: u32) -> Res<u32> {
    let up: u32 = match parent_path(&Byml::view(raw)?) {
        Some(p) => rst.get(&p).ok_or_else(|| E::Msg(format!("enemy sizes: the parent file {p} has no size table entry")))?,
        None => 0,
    };
    own.checked_add(up).ok_or(E::Format("enemy sizes: a chained file size does not fit in 32 bits"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(s: &str, n: Node) -> (String, Node) {
        (s.to_string(), n)
    }

    fn xyz(x: f32, y: f32, z: f32) -> Node {
        Node::Map(vec![k("X", Node::F32(x)), k("Y", Node::F32(y)), k("Z", Node::F32(z))])
    }

    fn bytes(n: Node) -> Vec<u8> {
        Byml { root: n, version: 7, big: false }.write().unwrap()
    }

    fn one(kind: &str, part: Node) -> Vec<u8> {
        bytes(Node::Map(vec![k(kind, Node::Arr(vec![part]))]))
    }

    fn first(raw: &[u8], kind: &str) -> Node {
        Byml::parse(raw).unwrap().root.get(kind).and_then(|a| a.as_arr()).unwrap()[0].clone()
    }

    fn near(n: Option<&Node>, want: f32) {
        match n {
            Some(Node::F32(v)) => assert!((v - want).abs() < 1e-5, "{v} against {want}"),
            other => panic!("{other:?} against {want}"),
        }
    }

    fn capsule() -> Vec<u8> {
        let part: Node = Node::Map(vec![k("CenterA", xyz(0.6, 0.0, 0.0)), k("CenterB", xyz(0.2, 0.0, 0.0)), k("MaterialPresets", Node::Arr(vec![Node::Str("Material_Undefined".to_string())])), k("Radius", Node::F32(0.5))]);
        let calc: Node = Node::Map(vec![k("Axis", xyz(0.0, 0.0, 0.0)), k("Center", xyz(0.4, 0.0, 0.0)), k("Max", xyz(1.0, 0.5, 0.5)), k("Min", xyz(-0.2, -0.5, -0.5)), k("Tensor", xyz(0.125, 0.5, 0.5)), k("Volume", Node::F32(2.0))]);
        bytes(Node::Map(vec![k("AutoCalc", calc), k("Capsule", Node::Arr(vec![part]))]))
    }

    #[test]
    fn a_capsule_scales_its_lengths_its_volume_by_the_cube_and_its_tensor_by_the_square() {
        let back: Byml = Byml::parse(&scaled_shape(&[], &capsule(), 2.0).unwrap()).unwrap();
        let c: &Node = &back.root.get("Capsule").and_then(|a| a.as_arr()).unwrap()[0];
        near(c.get("Radius"), 1.0);
        near(c.get("CenterA").and_then(|v| v.get("X")), 1.2);
        assert_eq!(c.get("MaterialPresets").and_then(|a| a.as_arr()).map(|a| a.len()), Some(1));
        let a: &Node = back.root.get("AutoCalc").unwrap();
        near(a.get("Volume"), 16.0);
        near(a.get("Tensor").and_then(|v| v.get("Y")), 2.0);
        near(a.get("Min").and_then(|v| v.get("Z")), -1.0);
        near(a.get("Axis").and_then(|v| v.get("X")), 0.0);
    }

    #[test]
    fn a_sphere_scales_its_radius_and_center() {
        let part: Node = Node::Map(vec![k("Center", xyz(0.0, 1.0, 0.0)), k("Radius", Node::F32(0.8))]);
        let s: Node = first(&scaled_shape(&[], &one("Sphere", part), 0.5).unwrap(), "Sphere");
        near(s.get("Radius"), 0.4);
        near(s.get("Center").and_then(|v| v.get("Y")), 0.5);
    }

    #[test]
    fn a_box_scales_its_half_extents_and_offset() {
        let part: Node = Node::Map(vec![k("ConvexRadius", Node::F32(0.05)), k("HalfExtents", xyz(1.0, 2.0, 3.0)), k("OffsetTranslation", xyz(0.0, 2.0, 0.0))]);
        let b: Node = first(&scaled_shape(&[], &one("Box", part), 1.5).unwrap(), "Box");
        near(b.get("HalfExtents").and_then(|v| v.get("Z")), 4.5);
        near(b.get("OffsetTranslation").and_then(|v| v.get("Y")), 3.0);
        near(b.get("ConvexRadius"), 0.075);
    }

    #[test]
    fn a_prism_keeps_a_negative_step_height_and_scales_a_real_one() {
        let part: Node = Node::Map(vec![k("HeightHead", Node::F32(2.0)), k("HeightShoulder", Node::F32(1.5)), k("HeightStep", Node::F32(0.5)), k("Radius", Node::F32(0.4))]);
        let p: Node = first(&scaled_shape(&[], &one("Prism", part), 0.5).unwrap(), "Prism");
        near(p.get("HeightHead"), 1.0);
        near(p.get("HeightShoulder"), 0.75);
        near(p.get("HeightStep"), 0.25);
        near(p.get("Radius"), 0.2);
        let neg: Node = Node::Map(vec![k("HeightStep", Node::F32(-1.0))]);
        let back: Node = first(&scaled_shape(&[], &one("Prism", neg), 2.0).unwrap(), "Prism");
        near(back.get("HeightStep"), -1.0);
    }

    #[test]
    fn a_standing_shape_keeps_its_feet_on_the_actor_origin_at_every_size() {
        let calc: Node = Node::Map(vec![k("Center", xyz(0.0, 1.065, 0.0)), k("Max", xyz(0.373, 2.13, 0.373)), k("Min", xyz(-0.373, 0.0, -0.373))]);
        let prism: Node = Node::Map(vec![k("HeightHead", Node::F32(2.13)), k("HeightShoulder", Node::F32(1.707)), k("HeightStep", Node::F32(0.501)), k("Radius", Node::F32(0.373))]);
        let raw: Vec<u8> = bytes(Node::Map(vec![k("AutoCalc", calc), k("Prism", Node::Arr(vec![prism]))]));
        for s in [0.4_f32, 0.632, 1.581, 2.5] {
            let y: Byml = Byml::parse(&scaled_shape(&[], &raw, s).unwrap()).unwrap();
            let c: &Node = y.root.get("AutoCalc").unwrap();
            near(c.get("Min").and_then(|m| m.get("Y")), 0.0);
            near(c.get("Max").and_then(|m| m.get("Y")), 2.13 * s);
            let p: Node = first(&y.write().unwrap(), "Prism");
            near(p.get("HeightStep"), 0.501 * s);
            near(p.get("HeightHead"), 2.13 * s);
        }
        let low: Node = Node::Map(vec![k("CenterA", xyz(0.0, 1.5, 0.0)), k("CenterB", xyz(0.0, 0.7, 0.0)), k("Radius", Node::F32(1.3))]);
        let c: Node = first(&scaled_shape(&[], &one("Capsule", low), 2.5).unwrap(), "Capsule");
        near(c.get("CenterB").and_then(|m| m.get("Y")), 1.75);
        near(c.get("Radius"), 3.25);
    }

    #[test]
    fn a_polytope_scales_every_vertex() {
        let part: Node = Node::Map(vec![k("Vertices", Node::Arr(vec![xyz(1.0, 0.0, 0.0), xyz(0.0, 2.0, 0.0), xyz(0.0, 0.0, -3.0)]))]);
        let p: Node = first(&scaled_shape(&[], &one("Polytope", part), 2.0).unwrap(), "Polytope");
        let vs: &[Node] = p.get("Vertices").and_then(|a| a.as_arr()).unwrap();
        near(vs[0].get("X"), 2.0);
        near(vs[1].get("Y"), 4.0);
        near(vs[2].get("Z"), -6.0);
    }

    #[test]
    fn a_shape_with_a_parent_is_flattened_before_it_is_scaled() {
        let parent_name: String = format!("{SHAPE_DIR}Enemy_A_Base{SHAPE_EXT}");
        let parent: Vec<u8> = bytes(Node::Map(vec![k("Sphere", Node::Arr(vec![Node::Map(vec![k("Radius", Node::F32(1.0))])])), k("AutoCalc", Node::Map(vec![k("Volume", Node::F32(1.0))]))]));
        let child: Vec<u8> = bytes(Node::Map(vec![k("$parent", Node::Str(work(&parent_name))), k("AutoCalc", Node::Map(vec![k("Volume", Node::F32(3.0))]))]));
        let es: Vec<Entry> = vec![Entry { name: parent_name, data: parent }];
        let back: Byml = Byml::parse(&scaled_shape(&es, &child, 2.0).unwrap()).unwrap();
        assert!(back.root.get("$parent").is_none());
        near(back.root.get("Sphere").and_then(|a| a.as_arr()).unwrap()[0].get("Radius"), 2.0);
        near(back.root.get("AutoCalc").and_then(|a| a.get("Volume")), 24.0);
        assert!(scaled_shape(&[], &child, 2.0).is_err());
        let looped: Vec<Entry> = vec![Entry { name: "Phive/ShapeParam/L.phive__ShapeParam.bgyml".to_string(), data: bytes(Node::Map(vec![k("$parent", Node::Str("Work/Phive/ShapeParam/L.phive__ShapeParam.gyml".to_string()))])) }];
        assert!(scaled_shape(&looped, &looped[0].data, 2.0).is_err());
    }

    #[test]
    fn a_shape_with_an_unknown_part_or_instances_or_a_bad_scale_is_refused() {
        let mesh: Vec<u8> = bytes(Node::Map(vec![k("Mesh", Node::Arr(Vec::new()))]));
        assert!(scaled_shape(&[], &mesh, 1.5).unwrap_err().to_string().contains("Mesh"));
        let inst: Vec<u8> = bytes(Node::Map(vec![k("InstancingCompound", Node::Map(vec![k("Parts", Node::Arr(vec![Node::F32(1.0)]))]))]));
        assert!(scaled_shape(&[], &inst, 1.5).is_err());
        let empty: Vec<u8> = bytes(Node::Map(vec![k("InstancingCompound", Node::Map(vec![k("Parts", Node::Arr(Vec::new()))]))]));
        assert!(scaled_shape(&[], &empty, 1.5).is_ok());
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(scaled_shape(&[], &capsule(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn shape_names_replace_the_kind_with_the_class() {
        let p: &str = "Phive/ShapeParam/Enemy_Stalfos_Tgt_0.phive__ShapeParam.bgyml";
        assert_eq!(shape_name("Enemy_C_XL_Stalfos", "Enemy_Stalfos", p).as_deref(), Some("Phive/ShapeParam/Enemy_C_XL_Stalfos_Tgt_0.phive__ShapeParam.bgyml"));
        assert_eq!(shape_name("X", "Y", "Phive/ShapeParam/Other_A.phive__ShapeParam.bgyml").as_deref(), Some("Phive/ShapeParam/X_Other_A.phive__ShapeParam.bgyml"));
        assert_eq!(shape_name("X", "Y", "Phive/Other/A.bgyml"), None);
    }

    #[test]
    fn the_physics_chain_is_rewritten_to_scaled_copies_inside_the_pack() {
        let shape: String = format!("{SHAPE_DIR}Enemy_A_Tgt_0{SHAPE_EXT}");
        let row: Node = Node::Map(vec![k("FilePath", Node::Str(work(&shape))), k("Name", Node::Str("Tgt".to_string()))]);
        let set: Node = Node::Map(vec![k("ShapeNamePathAry", Node::Arr(vec![row.clone(), row]))]);
        let phys: Node = Node::Map(vec![k("ControllerSetPath", Node::Str(work(&set_file("Enemy_A"))))]);
        let es: Vec<Entry> = vec![Entry { name: shape.clone(), data: capsule() }, Entry { name: set_file("Enemy_A"), data: bytes(set) }, Entry { name: physics_file("Enemy_A"), data: bytes(phys) }];
        let out: Vec<Entry> = physics_entries(&es, "Enemy_A", "Enemy_C_XL_A", &physics_file("Enemy_A"), 2.0).unwrap();
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|e| es.iter().all(|b| b.name != e.name)));
        let s: Byml = Byml::parse(&entry(&out, &set_file("Enemy_C_XL_A")).unwrap().data).unwrap();
        let at: String = s.root.get("ShapeNamePathAry").and_then(|a| a.as_arr()).unwrap()[0].get("FilePath").and_then(|v| v.as_str()).and_then(unwork).unwrap();
        near(first(&entry(&out, &at).unwrap().data, "Capsule").get("Radius"), 1.0);
        let p: Byml = Byml::parse(&entry(&out, &physics_file("Enemy_C_XL_A")).unwrap().data).unwrap();
        assert_eq!(p.root.get("ControllerSetPath").and_then(|v| v.as_str()).and_then(unwork), Some(set_file("Enemy_C_XL_A")));
        assert!(physics_entries(&es[1..], "Enemy_A", "C", &physics_file("Enemy_A"), 2.0).is_err());
    }

    #[test]
    fn a_controller_set_without_shapes_takes_its_parents_list() {
        let shape: String = format!("{SHAPE_DIR}Enemy_A_Body{SHAPE_EXT}");
        let up: Node = Node::Map(vec![k("ShapeNamePathAry", Node::Arr(vec![Node::Map(vec![k("FilePath", Node::Str(work(&shape)))])]))]);
        let set: Node = Node::Map(vec![k("$parent", Node::Str(work(&set_file("Enemy_Base"))))]);
        let phys: Node = Node::Map(vec![k("ControllerSetPath", Node::Str(work(&set_file("Enemy_A"))))]);
        let es: Vec<Entry> = vec![Entry { name: shape, data: capsule() }, Entry { name: set_file("Enemy_Base"), data: bytes(up) }, Entry { name: set_file("Enemy_A"), data: bytes(set) }, Entry { name: physics_file("Enemy_A"), data: bytes(phys) }];
        let out: Vec<Entry> = physics_entries(&es, "Enemy_A", "Enemy_C_S_A", &physics_file("Enemy_A"), 0.5).unwrap();
        assert!(entry(&out, &format!("{SHAPE_DIR}Enemy_C_S_A_Body{SHAPE_EXT}")).is_some());
        assert!(physics_entries(&es[2..], "Enemy_A", "Enemy_C_S_A", &physics_file("Enemy_A"), 0.5).is_err());
    }

    #[test]
    fn a_controller_set_with_a_hash_map_becomes_a_child_that_overrides_only_its_shape_list() {
        let shape: String = format!("{SHAPE_DIR}Enemy_A_Body{SHAPE_EXT}");
        let list: Node = Node::Arr(vec![Node::Map(vec![k("FilePath", Node::Str(work(&shape)))])]);
        let mut raw: Vec<u8> = bytes(Node::Map(vec![k("Bones", Node::U32(7)), k("ShapeNamePathAry", list)]));
        let at: usize = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]) as usize + 4 + 3;
        assert_eq!(raw[at], 0xD3);
        raw[at] = 0x20;
        assert!(Byml::parse(&raw).is_err());
        let phys: Node = Node::Map(vec![k("ControllerSetPath", Node::Str(work(&set_file("Enemy_A"))))]);
        let es: Vec<Entry> = vec![Entry { name: shape, data: capsule() }, Entry { name: set_file("Enemy_A"), data: raw }, Entry { name: physics_file("Enemy_A"), data: bytes(phys) }];
        let out: Vec<Entry> = physics_entries(&es, "Enemy_A", "Enemy_C_L_A", &physics_file("Enemy_A"), 2.0).unwrap();
        let s: Byml = Byml::parse(&entry(&out, &set_file("Enemy_C_L_A")).unwrap().data).unwrap();
        assert_eq!(s.root.get("$parent").and_then(|v| v.as_str()), Some(work(&set_file("Enemy_A")).as_str()));
        assert!(s.root.get("Bones").is_none());
        let row: String = s.root.get("ShapeNamePathAry").and_then(|a| a.as_arr()).unwrap()[0].get("FilePath").and_then(|v| v.as_str()).and_then(unwork).unwrap();
        assert_eq!(row, format!("{SHAPE_DIR}Enemy_C_L_A_Body{SHAPE_EXT}"));
        near(first(&entry(&out, &row).unwrap().data, "Capsule").get("Radius"), 1.0);
    }

    #[test]
    fn a_chained_file_is_sized_at_least_its_parent_plus_its_own_length() {
        let mut rst: Rst = Rst { version: 1, name_len: 160, crc: Vec::new(), names: Vec::new() };
        let parent: String = "Component/Life/Enemy_A.game__component__LifeParam.bgyml".to_string();
        rst.set_size(&parent, 4000).unwrap();
        let child: Vec<u8> = bytes(Node::Map(vec![k("$parent", Node::Str(work(&parent)))]));
        assert_eq!(chain_size(&rst, &child, 300).unwrap(), 4300);
        assert_eq!(chain_size(&rst, &capsule(), 300).unwrap(), 300);
        let orphan: Vec<u8> = bytes(Node::Map(vec![k("$parent", Node::Str("Work/Component/Nope.gyml".to_string()))]));
        assert!(chain_size(&rst, &orphan, 300).is_err());
        assert!(chain_size(&rst, &child, u32::MAX).is_err());
    }
}
