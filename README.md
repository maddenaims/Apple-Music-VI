# Apple Music VI

In-game 3D phone Apple Music app and spatial in-car radio for single-player **GTA VI (Xbox Series build 1.0.2.1)** on PC under **LarpMoreBetter**, **VODKA**, or other compatible runners with **ViceHook (0.13.0+)** or **VISE (v0.9.1+)**.

## Features

- **3D In-Game Phone App:** Opens directly on the in-game phone screen from its home screen icon (or hold **D-pad Up** and press **R3** on the controller; **L1 + R1 + D-pad Up** works too). Automatically switches between light (day) and dark (night) themes with the in-game clock.
- **3D Spatial In-Car & Earbud Radio:** Routes Apple Music for Windows (`AMPLibraryAgent.exe` / `AppleMusic.exe`) cleanly through the game's radio audio with exterior low-pass filtering when you step out of the car.
- **In-Game Volume Control:** Adjust live radio volume directly from the Now Playing screen (**Down** from Play/Pause → **Left / Right**, or **+** / **-** on keyboard) with automatic persistence to `vi_radio.toml`.
- **Working Shuffle & Repeat:** Full **Shuffle On/Off** and **Repeat Off / Repeat All / Repeat Song** controls synced with Apple Music for Windows.
- **Three-Dots (`...`) Menu & Create Station:** Press **Up** to the `...` button on Now Playing—or press **Space / Y** on any song in your Library, Playlists, or Search results—to start **Create Station ("Go to \<Song\> Radio")**.
- **Add to Library and Favorite:** The `...` menu adds a song to your library or removes it, and the star on Now Playing makes it a favorite.
- **Sorting:** In Songs and playlists press **Square** (**Tab** on a keyboard) to sort by title, artist, album or date added. For the date, Apple Music must show its **Date Added** column: in Apple Music, right-click a column title in Songs and tick it.
- **Go to Album / Go to Artist:** The `...` menu also opens the song's album with all its songs, or the artist's page with their top songs and albums, ready to play.
- **iPhone-Style Search:** Filter catalog results by **Top**, **Songs**, **Albums**, and **Artists** (**Left / Right** while browsing results), and open any Album or Artist to browse and play tracks inside the app.

## Install (ViceHook)

1. Close the game and runner. Make sure you have **ViceHook 0.13.0 or newer** (recommended: latest [ViceHook](https://github.com/0x000NULL/vicehook/releases/latest)) installed, and disable any other Spotify or `vi_radio` mod.
2. Download the newest **`AppleMusicVI-….zip`** from the [latest release](../../releases/latest).
3. Extract the `mods` folder into your runner folder (e.g., `LarpMoreBetter\mods` or `VODKA\mods`) so the files sit at:
   - `mods\AppleMusicVI.asi`
   - `mods\AppleMusicVI\AppleRadio.dll`
   - `mods\AppleMusicVI\PhoneDisplay.dll`
   - `mods\AppleMusicVI\LibraryReader.exe`
   - `mods\AppleMusicVI\vi_radio.toml`
   - `mods\scripts\spotify_phone\icon.png`
4. Open **Apple Music** on Windows (in English, with its sidebar expanded) and launch the game.
   - **Note:** Occasionally, the Apple Music desktop window may briefly appear or flash in front of the game while the mod reads your library/playlists, starts a station, or toggles Shuffle/Repeat—this is normal, and focus automatically returns to the game right afterward.
5. Open your in-game phone and select the Apple Music icon (white with a black note) (or hold **D-pad Up** and press **R3**). Tune a car radio or earbuds to the **Apple Music** station to hear playback through the game.

## Install (VISE)

1. Close the game and runner. Make sure you have **VISE v0.9.1 or newer** (recommended: latest [VISE](https://github.com/letilav0/VISE/releases/latest)) installed, and disable any other Spotify or `vi_radio` mod. Do **not** install a separate `mods\ViceHook.dll` alongside VISE—VISE ships its own built-in ViceHook compatibility bridge.
2. Download **`AppleMusicVI-VISE.zip`** (or the VISE archive from the [latest release](../../releases/latest)).
3. Extract the `plugins` folder into your runner folder (next to `vise_core.dll` and `xinput1_4.dll`) so the files sit at:
   - `plugins\AppleMusicVI.asi`
   - `plugins\AppleMusicVI\AppleRadio.dll`
   - `plugins\AppleMusicVI\PhoneDisplay.dll`
   - `plugins\AppleMusicVI\LibraryReader.exe`
   - `plugins\AppleMusicVI\vi_radio.toml`
   - `plugins\scripts\spotify_phone\icon.png`
4. Open **Apple Music** on Windows (in English, with its sidebar expanded) and launch the game.
5. Open your in-game phone and select the Apple Music icon (or hold **D-pad Up** and press **R3**), and tune a car radio or earbuds to the **Apple Music** station.

## Update

1. Close the game and download the ZIP for your loader (**ViceHook** or **VISE**) from the [latest release](../../releases/latest).
2. Extract its `mods` (ViceHook) or `plugins` (VISE) folder over the one in your runner folder and replace the files. To keep your volume and settings, skip `vi_radio.toml`.
3. Start the game. The first time you open Songs, the app reads your library again, which can take a minute.

## Controls

- **Now Playing:** D-pad / Arrows to navigate, **Cross / Enter** to select, **Up** to `...` (More Options / Create Station), **Down** from Play/Pause to the **Volume** slider (**Left / Right** to adjust, **Cross / Enter** to mute/unmute).
- **Radio wheel:** With the Apple Music station on, hold **D-pad Left** and push the **right stick** right for louder or left for quieter. Pressing the stick (R3) does nothing here or in the app.
- **Back:** **Circle / Esc** goes one step back (returning to the songlist at the same position if you opened a song from a list; **D-pad Left** past the left edge on Now Playing does the same) and ends on the **Library**, the main page. From there it leaves to the phone's home screen. **Hold Circle** on any page to leave the app and put the phone away.
- **Tabs:** **L1 / R1** switches between **Now Playing**, **Library**, and **Search**.
- **Search:** Type to search, **Up** from the top keyboard row to enter results, **Left / Right** to switch between **Top / Songs / Albums / Artists**, **Cross / Enter** to play a song or open an album/artist, **Space / Y** for Create Station.

## Building from Source

Requires Windows, Rust (MSVC toolchain), Python 3.11 or newer and .NET Framework 4:

```powershell
.\sync.ps1 -Build      # builds and tests everything, makes dist\AppleMusicVI.zip
.\sync.ps1 -Install    # the same, then installs it into the runner beside this folder
```

`AGENTS.md` explains the folders and the rules for working on the mod. Problems in the game: [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Credits & Licenses

Derived from LimPack's MIT Spotify App Mod and c4k3ss' `vi_radio`, built for 0x000NULL's ViceHook SDK. See `LICENSE` and `THIRD-PARTY-NOTICES.md` for full notices. Apple Music is a trademark of Apple Inc.
