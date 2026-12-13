use crate::npc_hints::SHEIK_FILE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmmoMode {
    Named,
    Vague,
    Flow(&'static [&'static str]),
}

#[derive(Clone, Copy)]
pub struct LineSpec {
    pub key: &'static str,
    pub phase: Phase,
    pub text: &'static str,
    pub hidden: Option<&'static str>,
}

#[derive(Clone, Copy)]
pub struct Entry {
    pub file: &'static str,
    pub locs: &'static [&'static str],
    pub ammo: AmmoMode,
    pub lines: &'static [LineSpec],
}

const fn before(key: &'static str, text: &'static str) -> LineSpec {
    LineSpec { key, phase: Phase::Before, text, hidden: None }
}

const fn before_hidden(key: &'static str, text: &'static str, hidden: &'static str) -> LineSpec {
    LineSpec { key, phase: Phase::Before, text, hidden: Some(hidden) }
}

const fn after(key: &'static str, text: &'static str) -> LineSpec {
    LineSpec { key, phase: Phase::After, text, hidden: None }
}

pub const TALON: &str = "EventFlowMsg/Npc_Hylia_Talon_Child.msbt";
pub const DAMPE: &str = "EventFlowMsg/Npc_Hylia_Dampe_002.msbt";
pub const BOWL: &str = "EventFlowMsg/Npc_Hylia_067_Shop_Child.msbt";
pub const GALLERY: &str = "EventFlowMsg/Npc_Hylia_019_Shop_Child.msbt";
pub const KAK_GALLERY: &str = "EventFlowMsg/Npc_Hylia_019_Shop_Adult.msbt";
pub const CHESTS: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child.msbt";
pub const ARCHERY: &str = "EventFlowMsg/Npc_Gerudo_008.msbt";
pub const FISHING: &str = "EventFlowMsg/MiniGame_Fishing.msbt";
pub const FROGS: &str = "EventFlowMsg/MiniGame_FrogTenors.msbt";
pub const DIVING: &str = "EventFlowMsg/MiniGame_Diving.msbt";
pub const POES: &str = "EventFlowMsg/Npc_Hylia_048_BottleShop.msbt";
pub const ANJU: &str = "EventFlowMsg/Npc_Hylia_049_Child.msbt";
pub const GORON: &str = "EventFlowMsg/Npc_Goron_006_Child.msbt";
pub const FIRE_SAGE: &str = "EventFlowMsg/SageOfFire.msbt";
pub const DARUNIA_SON: &str = "EventFlowMsg/Npc_Goron_DaruniaJr_Adult.msbt";
pub const TOUR: &str = "EventFlowMsg/Npc_Hylia_Dampe_001.msbt";
pub const SKULL_1: &str = "EventFlowMsg/Npc_Hylia_029.msbt";
pub const SKULL_2: &str = "EventFlowMsg/Npc_Hylia_028.msbt";
pub const SKULL_3: &str = "EventFlowMsg/Npc_Hylia_027.msbt";
pub const SKULL_4: &str = "EventFlowMsg/Npc_Hylia_026.msbt";
pub const TRAINING: &str = "EventFlowMsg/Npc_Gerudo_009.msbt";
pub const GATE_GUARD: &str = "EventFlowMsg/Npc_Gerudo_004.msbt";
pub const POT_GORON: &str = "EventFlowMsg/Npc_Goron_004_Child.msbt";
pub const ELDER: &str = "EventFlowMsg/SubEvent_ForestStage.msbt";
pub const KOKIRI: &str = "EventFlowMsg/Npc_Kokiri_006_Child.msbt";
pub const SIGNS: &str = "EventFlowMsg/SignboardWood.msbt";
pub const SCRUB: &str = "EventFlowMsg/Enemy_Event.msbt";
pub const DARUNIA: &str = "EventFlowMsg/Get_StoneOfFire.msbt";
pub const MEDIGORON: &str = "EventFlowMsg/Npc_Goron_Medigoron_Adult.msbt";
pub const POTION: &str = "EventFlowMsg/Npc_Hylia_020_Shop_Child.msbt";
pub const FAIRY_DIN: &str = "EventFlowMsg/Dm_FairyFountain_Din.msbt";
pub const FAIRY_POWER: &str = "EventFlowMsg/Dm_FairyFountain_Power.msbt";
pub const FAIRY_FRORE: &str = "EventFlowMsg/Dm_FairyFountain_Frore.msbt";
pub const FAIRY_WISDOM: &str = "EventFlowMsg/Dm_FairyFountain_Wisdom.msbt";
pub const FAIRY_NAYRU: &str = "EventFlowMsg/Dm_FairyFountain_Nayru.msbt";
pub const FAIRY_COURAGE: &str = "EventFlowMsg/Dm_FairyFountain_Courage.msbt";
pub const WATER_SAGE: &str = "EventFlowMsg/SageOfWater.msbt";
pub const GRANNY: &str = "EventFlowMsg/Npc_Hylia_053_Adult.msbt";
pub const BIGGORON: &str = "EventFlowMsg/Npc_Goron_Biggoron_Adult.msbt";
pub const SHEIK: &str = SHEIK_FILE;

pub const DAMPE_RACE_LOC: &str = "Graveyard Dampe Race Hookshot Chest";
pub const FISH_CHILD_LOC: &str = "LH Child Fishing";
pub const FISH_ADULT_LOC: &str = "LH Adult Fishing";
pub const MIDO_LOCS: [&str; 4] = [
    "KF Midos Top Left Chest",
    "KF Midos Top Right Chest",
    "KF Midos Bottom Left Chest",
    "KF Midos Bottom Right Chest",
];
pub const MIDO_SIGN: &str = "KokiriForest_021";

const CHUS_PITCH: &str = "This time, the prize for winning will be...{5.1} %1!";
const CALL: &str = "You wanna play after all, do ya?{5.1} It's the call of %1, isn't it?";
const CALL_HIDDEN: &str = "You wanna play after all, do ya?{5.1} Can't resist a mystery prize, can ya?";
const BACK: &str = "I can't believe you're back so soon after all that. You've got your eye on %1, huh?";
const PROMISE: &str = "I'll give you %1!";
const PIQUE: &str = "The promise of a prize pique your interest?{5.1} Oooh, %1...";
const TELL: &str = "Dad gave you %1, right?{5.1} Want me to tell you about it?";
const NAME: &str = "It's %1!{5.1} Put it to good use!";
const FAIRY_DONE: &str = "I have granted you %1!|Use it well on your journey.";

pub const DAMPE_SECOND: [(&str, &str); 2] = [
    ("Talk_42", "Come on, let's race,{5.0} buddy boy!{5.1} If you can reach the goal {0.3:0000}within one minute{0.3:ffff}, you'll get a prize!|I think I still had {0.3:0000}some rupees{0.3:ffff} layin' around..."),
    ("Talk_49", "This time I ain't holdin' back,{5.1} but I'll give you a prize if you can keep up until the end.|If you can reach the goal {0.3:0000}within one minute{0.3:ffff}, I'll give ya somethin' good.|I think I still had {0.3:0000}some rupees{0.3:ffff} layin' around..."),
];

pub const SHEIK_LINES: [(&str, &str); 4] = [
    ("Talk_00", "A sage awaits the time of awakening at the Forest Temple.{5.1} But you are not yet ready to enter the temple.|To start, {5.0}you will need a certain {0.3:0000}tool{0.3:ffff}.|It was guarded by the Sheikah for generations, but where it lies {0.3:0000}hidden{0.3:ffff} now, I cannot say.|Once you acquire it, you should be able to enter the Forest Temple."),
    ("Talk_01", "Somewhere in this land lies the {0.3:0000}tool{0.3:ffff} that was once guarded by the Sheikah.|Once you have {0.3:0000}it{0.3:ffff}, you should be able to enter the {0.3:0000}Forest Temple{0.3:ffff}.{5.1} I'm counting on you."),
    ("Talk_02", "To help the Sage of the Forest, you must first set out across Hyrule.|Wherever you go, seek the {0.3:0000}tool{0.3:ffff} that will aid you on your journey."),
    ("Talk_03", "Staying put won't solve anything, Link.|The {0.3:0000}tool{0.3:ffff} guarded by the Sheikah will be of help to you.|You must search all of Hyrule to find it."),
];

pub const ENTRIES: &[Entry] = &[
    Entry {
        file: TALON,
        locs: &["LLR Talons Chickens"],
        ammo: AmmoMode::Flow(&["Minigame_FindOutCucco"]),
        lines: &[
            before("Talk_29", "Find 'em all, and I'll give you the best prize I've got! It's %1!|After your first win, it's Lon Lon milk!"),
            before("Talk_28", "That's the best prize I've got.{5.0} Come on back for another game anytime!"),
            before("Talk_30", "I'm so confident in the quality of this prize,{5.0} I'm handing over %1 to every first-time winner!"),
            after("Talk_09_2", "It's %1!{5.1} Cheers."),
        ],
    },
    Entry {
        file: DAMPE,
        locs: &[DAMPE_RACE_LOC],
        ammo: AmmoMode::Flow(&["MiniGame_DampeRace"]),
        lines: &[
            before("Talk_14", "It's a real beauty..."),
            before("Talk_15", "one of a kind..."),
            before("Talk_16", "and WHOOSH! What a find!"),
            before("Talk_17", "It's %1.|I dug it up around here, so it's mine now.|It's Ol' Dampé's finest treasure!|So? You up for the challenge?"),
            before("Talk_22", "What, you really don't want my treasure?|I dug it up around here myself, yanno!|Come on back if ya change your mind."),
            before("Talk_58", "The exit's at the end of this room.|If ya got a Hookshot, there's a target up there ya can grab.|Aim there and shoot!"),
            before("Talk_55", "I don't really have much use for it, so have at it.|Bein' a ghost an' all, what would I do with it?"),
            after("Talk_03", "You did it, bucko!|Keepin' up with me is no small feat.|Heh heh heh! As promised, I'll be givin' ya my pride and joy.|It's %1!"),
            after("Talk_10", "Somethin' the matter?|That treasure chest holds %1.|Never mind me. Just take it and go."),
        ],
    },
    Entry {
        file: BOWL,
        locs: &["Market Bombchu Bowling Bombchus"],
        ammo: AmmoMode::Flow(&["MiniGame_BombchuBowling"]),
        lines: &[
            before("Talk_37", CHUS_PITCH),
            before_hidden("Talk_36", CALL, CALL_HIDDEN),
            before("Talk_73", BACK),
        ],
    },
    Entry {
        file: BOWL,
        locs: &["Market Bombchu Bowling First Prize"],
        ammo: AmmoMode::Flow(&["MiniGame_BombchuBowling"]),
        lines: &[
            before("Talk_06", CHUS_PITCH),
            before("Talk_22", CHUS_PITCH),
            before_hidden("Talk_31", CALL, CALL_HIDDEN),
            before("Talk_74", BACK),
        ],
    },
    Entry {
        file: BOWL,
        locs: &["Market Bombchu Bowling Second Prize"],
        ammo: AmmoMode::Flow(&["MiniGame_BombchuBowling"]),
        lines: &[
            before("Talk_05", CHUS_PITCH),
            before_hidden("Talk_30", CALL, CALL_HIDDEN),
            before("Talk_72", BACK),
        ],
    },
    Entry {
        file: GALLERY,
        locs: &["Market Shooting Gallery Reward"],
        ammo: AmmoMode::Flow(&["MiniGame_HitTarget"]),
        lines: &[before("Talk_04", PROMISE), before("Talk_23", PIQUE)],
    },
    Entry {
        file: KAK_GALLERY,
        locs: &["Kak Shooting Gallery Reward"],
        ammo: AmmoMode::Flow(&["MiniGame_HitTarget"]),
        lines: &[before("Talk_04", PROMISE), before("Talk_05", PIQUE)],
    },
    Entry {
        file: CHESTS,
        locs: &["Market Treasure Chest Game Reward"],
        ammo: AmmoMode::Flow(&["MiniGame_SequentialChoiceTreasure"]),
        lines: &[before("Talk_04", "If you win {0.3:0000}five times in a row{0.3:ffff}...|I'll give you a one-time prize: %1!|If you guess wrong though, you're done.{5.1} It's all down to you and your luck!")],
    },
    Entry {
        file: ARCHERY,
        locs: &["GF HBA 1000 Points", "GF HBA 1500 Points"],
        ammo: AmmoMode::Flow(&["Minigame_HorsebackArchery"]),
        lines: &[before_hidden(
            "Talk_16",
            "And we've got prizes, of course!{5.1} Earn {0.3:0000}750 points{0.3:ffff} for %1!|Earn {0.3:0000}1,400 points{0.3:ffff}, and I'll give you %2!",
            "And we've got prizes, of course!{5.1} Earn {0.3:0000}750 points{0.3:ffff} for %1!|Earn {0.3:0000}1,400 points{0.3:ffff}, and I'll give you another!",
        )],
    },
    Entry {
        file: ARCHERY,
        locs: &["GF HBA 1500 Points"],
        ammo: AmmoMode::Flow(&["Minigame_HorsebackArchery"]),
        lines: &[
            before("Talk_17", "Earn {0.3:0000}1,400 points{0.3:ffff} or more, and I'll give you %1!"),
            before("Talk_07_3", "If you manage an even better record, I'll provide you with %1.|With your skills, you'll have it in no time. Come back and try again, yeah?"),
        ],
    },
    Entry {
        file: FISHING,
        locs: &[FISH_CHILD_LOC],
        ammo: AmmoMode::Flow(&["MiniGame_Fishing"]),
        lines: &[before("Talk_153", "If ya bring me a fish that's bigger than {0.3:0000}50 cm{0.3:ffff}, I'll give ya %1!")],
    },
    Entry {
        file: FISHING,
        locs: &[FISH_ADULT_LOC],
        ammo: AmmoMode::Flow(&["MiniGame_Fishing"]),
        lines: &[before("Talk_154", "If you bring me a fish that's bigger than {0.3:0000}60 cm{0.3:ffff}, I'll give ya %1!")],
    },
    Entry {
        file: FROGS,
        locs: &["ZR Frogs Bug Game"],
        ammo: AmmoMode::Flow(&["MiniGame_FrogTenors"]),
        lines: &[before("Talk_19", "Play your ocarina, and we'll hop to the tune!|{0.3:0000}Make us jump at the right time{0.3:ffff} so we can catch insects to fill our bellies.|Once we're full, we'll give you %1!")],
    },
    Entry {
        file: DIVING,
        locs: &["ZD Diving Minigame"],
        ammo: AmmoMode::Flow(&["MiniGame_Diving"]),
        lines: &[
            after("Talk_67", "This is %1.|Use it well, and enjoy your adventures in the aquatic world that we call home."),
            after("Talk_08", "Truly a magnificent dive!|Come here, and you shall have %1, just as promised."),
            before("Talk_14", "I was awaiting your return!|The world beneath the water is dangerous, and it is not to be taken lightly.|If you wish to earn %1, then show me what you're made of!"),
            before("Talk_57", "But I should be quite able to reward you with %1!"),
            before("Talk_16", "I was waiting for you!|Yes, last time it had to be canceled due to unavoidable circumstances...|But I was hoping I'd see you again!|If you wish to earn %1, then show me what you can do!"),
            before("Talk_18", "What?!|It's true that danger should be avoided when it is unsafe to engage.|Still, if you do wish to earn %1, I'll be here!"),
            before("Talk_21", "Understood. I'll be here whenever you feel prepared to try once more.|When you return, you may try again to earn %1!"),
            before("Talk_64", "Oh? Are you ready at last? Good!|Working to earn %1 is a stellar way to broaden one's horizons!|Are you prepared to take on my challenge?"),
            before("Talk_39", "Fail as many times as you need, and try as many as you want! Failing is the only way one learns to succeed!|You're sure to accomplish the feat!"),
            before("Talk_49", "Most impressive!|You wish to reach for greater depths, eh? Fantastic!|Allow me to plan some special training for you!"),
            before("Talk_69", "I knew you would return!|Anyone with my experience as a teacher would be able to see the thirst for knowledge that only I am able to quench.|I have prepared a new training regimen already!"),
        ],
    },
    Entry {
        file: POES,
        locs: &["Market 5 Big Poes"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_048_BottleShop"]),
        lines: &[before("Talk_63", "Sell me enough big poes, and I'll give you %1!{5.1} Hehehe!")],
    },
    Entry {
        file: ANJU,
        locs: &["Kak Anju as Child"],
        ammo: AmmoMode::Flow(&["Minigame_CatchCucco"]),
        lines: &[
            before("Talk_07", "Is there no one out there willing to help?{5.0} I wish I could offer more than %1 as payment..."),
            before("Talk_12", "Due to certain...{5.0}circumstances, I can't carry the cuccos back here myself.|Would you be willing to help me?{5.0} Please?|If you can return them all to me, I'd be happy to reward you with %1!"),
            before("Talk_21", "Really?{5.0} Thank you!{5.0} I need all the help I can get!|If you find and return all {0.3:0000}seven{0.3:ffff} cuccos for me, I'll reward you with %1!|I truly hope you can find my darling birds!"),
        ],
    },
    Entry {
        file: GORON,
        locs: &["GC Rolling Goron as Child"],
        ammo: AmmoMode::Flow(&["Npc_Goron_006_Child"]),
        lines: &[after("Talk_06", "Aha! It's you! The kid who stopped me in the perfect spot.|I gave ya %1, didn't I?{5.1} I sure hope it's useful. That'd make me happy.")],
    },
    Entry {
        file: FIRE_SAGE,
        locs: &["GC Rolling Goron as Adult"],
        ammo: AmmoMode::Flow(&["SageOfFire"]),
        lines: &[after("Talk_0028_2", "I'll give you %1, so please go save my dad and the others!")],
    },
    Entry {
        file: DARUNIA_SON,
        locs: &["GC Rolling Goron as Adult"],
        ammo: AmmoMode::Flow(&["Npc_Goron_DaruniaJr_Adult"]),
        lines: &[
            after("Talk_0003", "Just be ready for the heat, then go get the evil dragon and rescue everyone!"),
            after("Talk_0027", "Don't forget %1 I gave you, and go get the evil dragon!"),
            after("Talk_0028", "The dragon is deep in the Fire Temple, so be ready for the heat and go get it!"),
            after("Talk_0029", "Go deep into the Fire Temple and get the evil dragon!"),
            after("Talk_0030", "Ya just gotta head for the Fire Temple!"),
            after("Talk_0031", "Ya just gotta go face the evil dragon!"),
            after("Talk_0032", "Just make sure ya can stand the heat in there!"),
        ],
    },
    Entry {
        file: TOUR,
        locs: &["Graveyard Dampe Gravedigging Tour"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_Dampe_001", "Npc_Hylia_Dampe_001.110"]),
        lines: &[after("Talk_26", "Hoo-whee!{5.1} We got ourselves a {0.3:0000}big win{0.3:ffff}!|My most prized treasure...{5.1}%1!|I dug it up, but it's all yours.{5.1} Take it before someone else tries to nab it from ya!")],
    },
    Entry {
        file: SKULL_1,
        locs: &["Kak 10 Gold Skulltula Reward"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_029"]),
        lines: &[
            after("Talk_12", TELL),
            after("Talk_13", NAME),
            after("Talk_17", "Something wonderful, I'm sure!"),
            after("Talk_18", "More adventures for you!"),
            after("Talk_19", "You'll put it to good use!"),
        ],
    },
    Entry {
        file: SKULL_1,
        locs: &["Kak 30 Gold Skulltula Reward"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_029"]),
        lines: &[after("Talk_15", NAME), after("Talk_16", TELL)],
    },
    Entry {
        file: SKULL_2,
        locs: &["Kak 20 Gold Skulltula Reward"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_028"]),
        lines: &[
            after("Talk_02", "It's %1!{5.1} A fine reward, if you ask me."),
            after("Talk_01", "But you've already gathered all of the tokens."),
            after("Talk_03", "To save him, we'll probably need {0.3:0000}100{0.3:ffff} tokens, so put %1 to good use!"),
            after("Talk_10", "Now you're all set!"),
            after("Talk_08", "I'm sure you'll put it to good use!"),
            after("Talk_09", "Now go and save the rest of my family!"),
            after("Talk_11", "Oh, nice! You got %1!{5.1} Want me to tell you about it?"),
            after("Talk_14", "He gave you %1, right?{5.1} I was going to tell you about it..."),
        ],
    },
    Entry {
        file: SKULL_3,
        locs: &["Kak 30 Gold Skulltula Reward"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_027"]),
        lines: &[
            after("Talk_05", "With %1 in hand, remember...|A heavy bag of rupees might make you feel jolly,{5.1} but sooner or later, it will lead to your folly!|It means...{5.1}money makes the world go 'round, so never be afraid to spend it!"),
            after("Talk_06", "Pop gave you %1, right?{5.1} Then allow me to teach you a little something about finance!"),
            after("Talk_14", "Now that Pop's given you %1, want to learn a little something about finance?"),
        ],
    },
    Entry {
        file: SKULL_4,
        locs: &["Kak 40 Gold Skulltula Reward"],
        ammo: AmmoMode::Flow(&["Npc_Hylia_026"]),
        lines: &[
            after("Talk_05", "Alrighty, then!{5.1} I'm sure you'll get the hang of it!"),
            after("Talk_06", "It's %1!{5.1} I'm sure you'll make good use of it."),
            after("Talk_09", "Oh, nice!{5.1} Dad gave you %1!{5.1} Do you know how to use it?"),
            after("Talk_14", "As a thank-you, would you like me to tell you about %1?"),
        ],
    },
    Entry {
        file: GATE_GUARD,
        locs: &["Gerudo Training Ground Maze Path Final Chest"],
        ammo: AmmoMode::Flow(&["Npc_Gerudo_004"]),
        lines: &[
            after("Talk_15", "By that look in your eyes, I take it you still have business here.|Since you have claimed %1, you're free to use the proving grounds as you please."),
            after("Talk_22", "Enjoy the privilege of those who've claimed %1!{5.1} You may now use the grounds as you please!"),
            after("Talk_24", "You actually did it!|Even among the Gerudo, only a select few have EVER obtained %1!|And now a Hylian's gone and done it!|I guess the captain was right about you, after all.|You've proven yourself to be a warrior any Gerudo would be proud to fight beside!|You may now use the grounds as you please. Feel free to enter at any time!"),
        ],
    },
    Entry {
        file: TRAINING,
        locs: &["Gerudo Training Ground Maze Path Final Chest"],
        ammo: AmmoMode::Flow(&["Npc_Gerudo_009"]),
        lines: &[
            after("Talk_09", "What do you want now?{5.1} Come to flaunt %1 in my face?|N-nice try, but I already have my own ice arrows!|I'll have you know that I hold the second-best time in Gerudo history!{5.1} Ha...ha..."),
            after("Talk_10", "Huh?!{5.1} You actually beat the proving grounds?!|And...{5.0}you were rewarded with %1?"),
            after("Talk_12", "There's...{5.0}there's no way!{5.1} How could this scrawny little Hylian do something that took ME over 1,000 tries?!|I'd treat a prize like that as a family heirloom...{5.1} But I bet this guy will just toss it around!"),
        ],
    },
    Entry {
        file: POT_GORON,
        locs: &["GC Near Bed Pot 2"],
        ammo: AmmoMode::Named,
        lines: &[
            before("Talk_04", "And I've got %1 hidden around here...{5.0} You never know when that'll come in handy."),
            after("Talk_52", "That's where I hid %1."),
            before("Near_03", "My secret hidin' place..."),
        ],
    },
    Entry {
        file: ELDER,
        locs: &["Deku Theater Skull Mask"],
        ammo: AmmoMode::Flow(&["LostWood_ScrubForestStageElder_SkullMaskFirst"]),
        lines: &[after("Talk_01", "According to the youngsters...{5.1}your face is truly divine.|Please accept this as an offering:{5.0} %1.")],
    },
    Entry {
        file: ELDER,
        locs: &["Deku Theater Mask of Truth"],
        ammo: AmmoMode::Flow(&["LostWood_ScrubForestStageElder_TrueMaskFirst"]),
        lines: &[after("Talk_02", "According to the youngsters...{5.1}you have a truly frightening face.|I've got %1 for you,{5.0} so, please, spare me!")],
    },
    Entry {
        file: KOKIRI,
        locs: &["KF Kokiri Sword Chest"],
        ammo: AmmoMode::Flow(&["Npc_Kokiri_006_Child"]),
        lines: &[
            before("Talk_21", "You've heard that something's {0.3:0000}hidden{0.3:ffff} somewhere in Kokiri Forest,{5.0} right?|Well, the thing is..."),
            before("Talk_21_2", "I think %1 might be {0.3:0000}hidden on the other side of this passage{0.3:ffff}!"),
            before("Talk_23", "Is that what I think it is?{5.1} Could it be the sword you found?!|Excellent work!{5.1} I'm not surprised, given you're MY apprentice.|Now I can show you a {0.3:0000}special move {0.3:ffff}to use with your sword!"),
            before("Talk_24", "What's going on, Link? {5.1}It can't be...{5.0} No way!|On your back, that must be...{5.1}the sword you found!|{3.0:000000}If you're here with a sword, it can only mean one thing."),
            before("Talk_75", "If you find a sword, I'll be able to teach you the {0.3:0000}special move{0.3:ffff}!"),
        ],
    },
    Entry {
        file: SIGNS,
        locs: &["KF Kokiri Sword Chest"],
        ammo: AmmoMode::Vague,
        lines: &[before("KokiriForest_014", "Kokiri Trial|To obtain %1, overcome the big rock with wisdom and courage!")],
    },
    Entry {
        file: SCRUB,
        locs: &["HF Paradox Deku Scrub Grotto"],
        ammo: AmmoMode::Vague,
        lines: &[
            after("Enemy_Scrub_Business_Secret_07", "Or...{5.0}take a look at what I don't got.{5.1} I'm completely out of things to sell.|I had %1 that I just couldn't sell, but a little fairy bought me out recently.|That was the last of my stock. {5.0}Sorry to disappoint you."),
            after("Enemy_Scrub_Business_Secret_10", "I couldn't sell %1 for ages, but a little fairy finally bought me out.|So I don't have anything else to sell you..."),
            after("Enemy_Scrub_Business_Secret_11", "Hey...{5.0}I know your face. You're the customer from before.|You can bug me as much as you want, but it won't change a thing.|I was stuck with %1 until a fairy bought me out, so I don't have anything left for ya."),
        ],
    },
    Entry {
        file: DARUNIA,
        locs: &["GC Darunias Joy"],
        ammo: AmmoMode::Flow(&["Get_StoneOfFire"]),
        lines: &[after("DodongoCavernOpne_Talk_01", "Make good use of %1!|Come back after you've dealt with the beast in {0.3:0000}Dodongo Cavern{0.3:ffff}!")],
    },
    Entry {
        file: MEDIGORON,
        locs: &["GC Medigoron"],
        ammo: AmmoMode::Vague,
        lines: &[
            before("Talk_01", "Interested in %1?{5.1} Take a good look, goro!"),
            before("Talk_09", "How about %1?{5.1} Take a good look, goro!"),
            before("Talk_02", "Wanna buy from me?{5.0} You can have %1 for {0.3:0000}{2.12:100053696d706c6553686f705f5072696365ffff} rupees{0.3:ffff}."),
            before("Talk_03", "Knife broke?{5.1} Guess it really was brittle...|I've got no more o' those,{5.0} but there's %1, sooo..."),
            after("Talk_06", "Let the world witness your purchase!"),
            after("Talk_07", "Thanks for buyin' from me, goro!|That was all I had to sell."),
            before("Talk_17", "This is Medigoron Masterworks.{5.1} If you're lookin' for %1,{5.0} you're in the right place."),
            before("Talk_18", "Hey, I can't mend that broken knife, but I can sell you %1!"),
        ],
    },
    Entry {
        file: POTION,
        locs: &[crate::flow_extra::potion::BOTTLE],
        ammo: AmmoMode::Flow(&["Npc_Hylia_020_Shop_Child"]),
        lines: &[
            before("Talk_110", "Good sir!{5.1} You've come at just the right time!|I beg you, help me catch that fugitive {0.3:0000}bug{0.3:ffff}, and you can have %1!"),
            before("Talk_113", "I beg you, noble sir!{5.1} Help me catch the {0.3:0000}bug{0.3:ffff} escapee, and you can have %1!"),
            after("Talk_103", "There you are, %1!|Now use an {0.3:0000}empty bottle{0.3:ffff} to scoop up the bug in one magnificent swing!"),
            after("Talk_106", "Good sir! Please use an {0.3:0000}empty bottle{0.3:ffff} to recapture the {0.3:0000}bug{0.3:ffff}!"),
            after("Talk_115", "If you're looking for the bug, it's...{5.1} Right over there!{5.1} Use an {0.3:0000}empty bottle{0.3:ffff} to capture it in one illustrious swing."),
        ],
    },
    Entry {
        file: POTION,
        locs: &[crate::flow_extra::potion::POTION],
        ammo: AmmoMode::Flow(&["Npc_Hylia_020_Shop_Child"]),
        lines: &[
            after("Talk_118", "As a token of gratitude for your legendary capture, I give you %1!"),
            after("Talk_109", "Pop by again anytime.{5.1} I'll be happy to sell you more from our lineup of splendid products."),
        ],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["DMT Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Din"]),
        lines: &[after("Dm_FairyFountain_Din_0006_01", FAIRY_DONE)],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["HC Great Fairy Reward"],
        ammo: AmmoMode::Vague,
        lines: &[before("Dm_FairyFountain_Din_0008", "Find my sister {0.3:0000}near Hyrule Castle{0.3:ffff},{5.0} and she will grant you %1.")],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["ZF Great Fairy Reward"],
        ammo: AmmoMode::Vague,
        lines: &[before("Dm_FairyFountain_Din_0009", "Find my sister {0.3:0000}at Zora Fountain{0.3:ffff},{5.0} and she will grant you %1.")],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["DMC Great Fairy Reward"],
        ammo: AmmoMode::Vague,
        lines: &[before("Dm_FairyFountain_Din_0010", "Find my sister {0.3:0000}within the Death Mountain Crater{0.3:ffff},{5.0} and she will grant you %1.")],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["Colossus Great Fairy Reward"],
        ammo: AmmoMode::Vague,
        lines: &[before("Dm_FairyFountain_Din_0011", "Find my sister {0.3:0000}near the Evil Desert Colossus{0.3:ffff},{5.0} and she will grant you %1.")],
    },
    Entry {
        file: FAIRY_DIN,
        locs: &["OGC Great Fairy Reward"],
        ammo: AmmoMode::Vague,
        lines: &[
            before("Dm_FairyFountain_Din_0012", "Find my sister {0.3:0000}near Ganondorf's Castle{0.3:ffff},{5.0} and she will grant you %1."),
            before("Dm_FairyFountain_Din_0019", "Find my sister,{5.0} and she will grant you %1...|You will find her near {0.3:0000}Ganondorf's Castle{0.3:ffff}.|But, well...{5.0}it seems {0.3:0000}no such place exists at this point in time{0.3:ffff}."),
        ],
    },
    Entry {
        file: FAIRY_POWER,
        locs: &["HC Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Power"]),
        lines: &[after("Dm_FairyFountain_Power_0004", FAIRY_DONE)],
    },
    Entry {
        file: FAIRY_FRORE,
        locs: &["ZF Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Frore"]),
        lines: &[after("Dm_FairyFountain_Frore_0004_01", FAIRY_DONE)],
    },
    Entry {
        file: FAIRY_WISDOM,
        locs: &["DMC Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Wisdom"]),
        lines: &[after("Dm_FairyFountain_Wisdom_0004", FAIRY_DONE)],
    },
    Entry {
        file: FAIRY_NAYRU,
        locs: &["Colossus Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Nayru"]),
        lines: &[after("Dm_FairyFountain_Nayru_0004", FAIRY_DONE)],
    },
    Entry {
        file: FAIRY_COURAGE,
        locs: &["OGC Great Fairy Reward"],
        ammo: AmmoMode::Flow(&["Dm_FairyFountain_Courage"]),
        lines: &[after("Dm_fairyFountain_Courage_0004", FAIRY_DONE)],
    },
    Entry {
        file: WATER_SAGE,
        locs: &["ZD King Zora Thawed"],
        ammo: AmmoMode::Flow(&["SageOfWater"]),
        lines: &[
            after("KingZora_Talk_37", "Water might separate you from Ruto.|Please take %1 with you on your quest to help her!"),
            after("KingZora_Talk_55", "Please take %1 with you as you go to help Ruto!"),
        ],
    },
    Entry {
        file: GRANNY,
        locs: &["Kak Granny Buy Blue Potion"],
        ammo: AmmoMode::Vague,
        lines: &[
            before("Talk_100", "Heh heh heh...{5.0} Thanks to the odd mushroom you brought, I have something special ready."),
            before("Talk_101", "Interested in %1? Surely you want it. I'll sell it to you for {0.3:0000}100 rupees{0.3:ffff}."),
        ],
    },
    Entry {
        file: BIGGORON,
        locs: &["DMT Biggoron"],
        ammo: AmmoMode::Vague,
        lines: &[
            after("Talk_11", "Here you go, %1,{5.0} gorrro!"),
            before("Talk_300", "I'm still workin' on %1.{5.1} You can't rush greatnessss!"),
            before("Talk_304", "I told youuu...{5.1} %1 isn't readyyy.{5.1} You're a grown-up, so be patiennnt...{5.1} I waaas."),
        ],
    },
];
