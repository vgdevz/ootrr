# Settings Tab

Central configuration panel for the active session, separated into four cards:

- **Game:** Switch the active `romfs` folder (or `.nup`/`.nx` package), optional v1.1.1 update path, and multiple `--mod` folders at runtime without restarting the server. Remembers paths in browser `localStorage`.
- **Running game:** Shows live connection status to a running game process (PID, active map, Link's position/heading, collected check count) and toggles **Follow Link**. Disabled when started with `--no-live`.
- **Settings and seed:** Load a preset, paste a settings string, upload a `.ootrr`/`.json` seed file, or load a seed directly from a compared `--mod` folder. Includes an interactive **What can be reached** item picker that highlights shuffled and reachable checks on the 3D **Map** and updates the **Logic** Dependency Tree.
- **Source:** Displays the `ootrr` git commit that the embedded check names and logic rules were built from.
