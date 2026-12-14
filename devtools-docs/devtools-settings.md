# Settings Tab

Central configuration panel for the active session, separated into four cards:

- **Game:** Configure all 5 runtime paths without restarting the server: base game `romfs_dir` (or `.nup`/`.nx` package), optional v1.1.1 update folder/package, optional `--mod` overlay folder(s), optional Enemy Rando `modkit_dir`, and explicit Logic Editor `ootrr_data_dir`. Each field displays its purpose, the exact files/folders expected, folder/file Browse buttons, and live validation (`POST /api/settings/validate`) showing detailed per-field errors or a green checkmark (`✓`) next to the input. Remembers paths in browser `localStorage` and supports saving `modkit_dir` + `ootrr_data_dir` without reloading maps (`POST /api/settings/paths`).
- **Running game:** Shows live connection status to a running game process (PID, active map, Link's position/heading, collected check count) and toggles **Follow Link**. Disabled when started with `--no-live`.
- **Settings and seed:** Load a preset, paste a settings string, upload a `.ootrr`/`.json` seed file, or load a seed directly from a compared `--mod` folder. Includes an interactive **What can be reached** item picker that highlights shuffled and reachable checks on the 3D **Map** and updates the **Logic** Dependency Tree.
- **Source:** Displays the `ootrr` git commit that the embedded check names and logic rules were built from.
