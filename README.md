# Ocarina of Time Remake Randomizer (OOTRR)

[![Discord](https://img.shields.io/badge/Discord-Join%20the%20OOTRR%20server-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/jJ5V3NA2GM)

- **Play in your browser:** [OOTRR Web](https://ootrando.github.io/ootrr/) · [OOTRR Web Nightly](https://ootrando.github.io/ootrr/nightly/)
- **Download the app:** [Releases](https://github.com/ootrando/ootrr/releases)
- **Talk, report bugs, share seeds:** [OOTRR Discord](https://discord.gg/jJ5V3NA2GM)

A Ocarina of Time 2026 Randomizer, in early development. It shuffles items, opens up the world, adds quality of life options and supports Archipelago multiworld. Everything runs on your own computer: nothing is uploaded, and OOTRR contains no game files.

## How to play

1. Open OOTRR Web, or start the app.
2. Pick your own extracted copy of the game (version 1.1.1), or the game as a `.nup` or `.nx`.
3. Choose your settings. Each one explains itself in the app.
4. Press **Generate**. The mod downloads as a zip.
5. Add it to your mods folder and enjoy!

## Archipelago

OOTRR works with [Archipelago](https://archipelago.gg/) 0.6.7 or newer. You need the **desktop app** for it: the web version cannot connect to the game. Everything below is on the app's **Archipelago** page.

**Players**
1. Close Archipelago, pick your Archipelago folder and click **Set up Archipelago for OOTRR**.
2. Choose your settings, enter your player name and **Save my player file**. Send that YAML to the host.

**Host**
1. If you set up Archipelago above, the OOTRR world is already installed. If not, **Save the OOTRR world for the host** and put the `.apworld` in `custom_worlds`.
2. Generate with everyone's YAMLs as usual, and host the room.
3. Send each player their `.apootrr` file from the output.

**Play**
1. **Open my .apootrr file and build**, then unzip the mod into your mods folder.
2. In the Archipelago Launcher, open **OOTRR Client** and connect.

Starting with fewer or more than three hearts adds or removes heart items in the shuffled pool. Choose pieces, containers, or a seeded random mix; pieces change in groups of four and a preferred type falls back to the other if necessary. Generation reports an error if too few heart or rupee checks are shuffled to make the adjustment. Some checks cannot yet be shuffled, so high starting-heart counts may require different settings or may not be possible.

The Treasure Chest Game, frog bug game, and Death Mountain Crater scrub contribute their heart pieces to that pool only when their respective shuffle options are enabled. The Hyrule Field scrub and the Song of Storms frog reward follow Story and NPC rewards. Supported freestanding heart pieces are shuffled even when Freestanding items is Off; other unshuffled checks keep their vanilla rewards.

New here? Follow the [full tutorial with screenshots](https://docs.google.com/document/d/19bxnx9MBVK9WNcX4B0JpQdvWd249YmhNvEfIP1zRMug/edit?usp=sharing), from installing to playing in Lichii.

## Install the app

Download the file for your system from the [releases page](https://github.com/ootrando/ootrr/releases) and check it against `SHA256SUMS.txt`.

| System | File |
|---|---|
| Windows | `OOTRR-<version>-windows-x64-setup.exe`, or the portable `.zip` |
| macOS | `OOTRR-<version>-macos-universal.pkg` |
| Linux | `OOTRR-<version>-linux-amd64.deb`, or the `.tar.gz` with `./install.sh` |

The files are not code-signed yet, so Windows and macOS warn you the first time. Each one is built by GitHub Actions from the tagged source and can be checked with `gh attestation verify <file> --repo ootrando/ootrr`.

## Troubleshooting

- **"the game folder has no ..."**: the game is not version 1.1.1. Use a copy with the 1.1.1 update applied.
- **Text shows "MsgNotFound", or a model mod stops working**: another mod replaced a file the seed changes. Pick your mods folder on the Mods page and build the seed again, and keep the seed loading last (Longshot 4.0 and newer do this for you. On an older Longshot, drag it to the bottom of the Mods tab list).

Anything else: ask on the [Discord](https://discord.gg/jJ5V3NA2GM).

## For developers

```
cargo build --profile ci          # a fast multi-threaded build
target/ci/ootrr serve             # the app's web page
cargo test                        # the randomizer tests
ootrr help                        # every command-line tool
```

Read `CONTRIBUTING.md` before you change settings. Releases are built by `.github/workflows/release.yml` when a version tag is pushed, and the web builds by `.github/workflows/pages.yml`.

## DevTools for developers

`cargo run --release -p ootrr-devtools -- <your game folder>` opens the unified OOTRR DevTools studio in the browser (**Map**, **Graph**, **Data**, **Logic**, and **Settings**). It is not included in player release packages and is tested separately with `cargo test -p ootrr-devtools`. See [devtools/README.md](devtools/README.md).

## License

GNU General Public License, version 3 or later (`LICENSE`). Releases up to 0.4.0 were under the MIT License (`LICENSE-MIT`). Credits for the ported OoT Randomizer logic and the fonts are in `NOTICE`.
