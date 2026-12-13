"use strict";
const KIND_GROUPS = ["Interesting", "Land", "Markers and triggers", "Effects and walls", "Props and other"];
const KINDS = [
  { id: "enemy", label: "Enemies", group: "Interesting" },
  { id: "npc", label: "NPCs and animals", group: "Interesting" },
  { id: "item", label: "Items, chests and pickups", group: "Interesting" },
  { id: "door", label: "Doors, switches and moving parts", group: "Interesting" },
  { id: "landprop", label: "Land props", group: "Land" },
  { id: "landground", label: "Land cliffs, ground and floors", group: "Land" },
  { id: "landrock", label: "Land rocks, rubble and bones", group: "Land" },
  { id: "landplant", label: "Land trees, plants and webs", group: "Land" },
  { id: "landlamp", label: "Land lamps, candles and banners", group: "Land" },
  { id: "landwall", label: "Land walls, buildings and rooms", group: "Land" },
  { id: "landother", label: "Land other", group: "Land" },
  { id: "marker", label: "Markers, anchors and events", group: "Markers and triggers" },
  { id: "trigger", label: "Triggers and areas", group: "Markers and triggers" },
  { id: "effect", label: "Effects, sound and light", group: "Effects and walls" },
  { id: "airwall", label: "Invisible walls", group: "Effects and walls" },
  { id: "prop", label: "Props", group: "Props and other" },
  { id: "other", label: "Other", group: "Props and other" },
];
const kindTag = id => "k_" + id;
const isKindTag = t => t.startsWith("k_");
const KIND_BY_TAG = Object.fromEntries(KINDS.map(k => [kindTag(k.id), k]));
const kindLabel = id => (KINDS.find(k => k.id === id) || { label: id }).label;
const startsAny = (n, list) => list.some(p => n.startsWith(p));
const hasAny = (n, list) => list.some(p => n.includes(p));
const LAND_KINDS = [
  ["landprop", ["Prop"]],
  ["landground", ["Cliff", "Ground", "Floor", "Mountain", "Soil", "Stairs", "DragMarks", "WaterPlane", "FlagStone"]],
  ["landrock", ["Rock", "Debris", "Pebble", "Bone", "Pothole"]],
  ["landplant", ["Tree", "Plant", "Ivy", "Mushroom", "Vine", "Leaves", "Web", "Root", "Grass"]],
  ["landlamp", ["Lamp", "Candle", "Banner", "Flag", "Torch"]],
  ["landwall", ["Room", "Wall", "Wainscot", "Pillar", "Fence", "Building", "House", "Interior", "Gate", "Ladder", "Shutter", "Frame", "Stone", "Set"]],
];
function kindOf(name) {
  const n = String(name);
  if (n.startsWith("Enemy_")) return "enemy";
  if (startsAny(n, ["FldObj_AirWall", "AirWall", "PushAirWall"])) return "airwall";
  if (!n.startsWith("Obj_Shop_TargetPrize") && startsAny(n, ["Npc_", "Animal_", "EnvironmentalAnimal_", "Diary_", "MiniGame", "Shop_", "Obj_Shop_", "Obj_Spirit_", "FairySpirit"])) return "npc";
  if (startsAny(n, ["Obj_Rupee", "Obj_Heart", "Obj_TBox", "Obj_Fairy", "Obj_Pot", "Obj_LiftRock", "HeartPieceAnchor", "Obj_Shop_TargetPrize"])) return "item";
  if (n.startsWith("Obj_") && hasAny(n, ["Door", "Switch", "Shutter", "Elevator", "MovableBox", "MoveFloor", "Falling", "WarpPoint", "Stopper", "WaterGate"])) return "door";
  if (startsAny(n, ["EftLoc_", "Sound", "BGM", "LocationalLight", "VolumeFogArea", "CmnTex_"])) return "effect";
  if (/Area(Box|Cylinder)?$/.test(n) || startsAny(n, ["Area", "Forbid", "DropKeepAway", "NavMeshCut", "CameraChange", "PlayerAbility", "AbilityChange", "LocationArea"])) return "trigger";
  if (n.includes("Anchor") || startsAny(n, ["EventRequestActor", "EventProxy", "StartPos", "GroundControl", "LookAttention", "InterestSpot", "ShowToCamera", "Dm_Locator", "NaviAreaHint", "OcarinaPoint", "HrlField_Note", "SupplyItemReset", "WallCrack", "DungeonRoom"])) return "marker";
  if (n.startsWith("Land_")) { for (const [id, words] of LAND_KINDS) if (hasAny(n, words)) return id; return "landother"; }
  if (n.startsWith("Obj_")) return "prop";
  return "other";
}
