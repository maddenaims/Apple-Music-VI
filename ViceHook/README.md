# Apple Music VI for ViceHook 0.13.0 — 3D phone and DualSense edition

Unofficial Windows x64 beta for single-player GTA VI build 1.0.2.1 under LarpMoreBetter or VODKA. This edition uses ViceHook directly. It uses the bundled display component from the supplied Spotify App Mod and needs no VISE loader, Spotify account, Apple developer token or game archive edits.

## Install

1. Close the game and runner. Keep your working runner backed up. Use your existing ViceHook installation. Do not install the older AppleMusicVI-Windows package alongside this edition. Disable any other vi_radio or music station mod first.
2. Extract this ZIP. Copy the three entries inside its mods folder into the mods folder beside the runner you launch (LarpMoreBetter/mods or VODKA/mods). They are AppleMusicVI.asi, AppleMusicVI and scripts. Merge the folders. The only required file in scripts is spotify_phone/icon.png. Keep PhoneDisplay.dll in AppleMusicVI. Leave Kerosene.asi, ViceHook.dll and xinput1_4.dll alone. The included AppleRadio.dll belongs in mods/AppleMusicVI, never at the top level.
3. Start a song in Apple Music for Windows. Launch the game normally. Press F8 to open the player. Music is only heard through the game: put a car radio or the earbuds on the Apple Music station. With the station off, a song you pick waits and starts when you tune in. While the game runs Apple Music is turned down on the PC, and its volume is put back when the game closes. For PC audio instead, set game_audio_only = false in mods/AppleMusicVI/vi_radio.toml.
4. Open the in-game phone and select the red music note with Cross. The player sends its graphics to the phone texture. If unavailable after 1.5 seconds, a centered fallback panel appears. With the phone closed the shortcut uses a standalone panel.

## The app

Now Playing, Library and Search, laid out like Apple Music on the iPhone.

- D-pad moves, Cross selects, Circle goes back. L1/R1 switch between the three tabs. Hold L1 and R1 and tap D-pad Up (or press F8) to open and close the player anywhere.
- Now Playing: previous, play/pause, next; below them shuffle, the radio, repeat and the library. Play with the radio off puts the car radio or the headphones on the Apple Music station and starts the song. The radio button turns the station on or the radio off. The station's song stops at once in the game's menu, on another station and when the radio goes off.
- Lists: hold the d-pad and they scroll faster and faster. Right goes to the letters at the edge: up and down pick one and the list follows, Cross or Left goes back to the songs. On a keyboard just press the letter. Triangle reads the list again from Apple Music. Square also goes back.
- Songs is the whole library, sorted by title. The first read takes up to a minute and the songs show as they come; the list is kept in %LOCALAPPDATA%\AppleMusicVI\lists and is there at once next time. It is read again when its length changed. Sync Library reads it again now and forgets the kept playlists.
- The screens are white by day in the game (6:00 to 20:00 on its clock) and dark at night.
- Search: the results come while you type, above the keyboard. Up from the top row of keys goes to them, Circle goes back to the keyboard. Square deletes, Triangle searches and goes to the results. Picking a result searches for it inside Apple Music and uses the Play item of the matching song's own menu.
- Covers: search results bring theirs. For library and playlist rows the mod looks up the title and artist of the rows you stop at in Apple's public search (https://performance-partners.apple.com/search-api), once each, and keeps the small cover on disk. The radio wheel shows the current song's cover.

Apple Music needs to be open on the PC, in English, with its sidebar expanded. Its window is made fully transparent for the second it needs to be in front, then the game gets the focus back. No developer account or token is needed; your Apple Music subscription governs playback. For a storefront other than US put a two-letter country code in %LOCALAPPDATA%\AppleMusicVI\storefront.txt. If ViceHook.log says the buttons also reach the game's phone, use L1/R1 and Square instead of the d-pad and Circle.

## Troubleshooting and removal

If updating via GTA Hub use the 3D-DualSense ZIP and disable the original package. After a full restart, look for Phone v3, Tile display count, Apple Music tile focused, Native phone launch received and Player opened in mods/ViceHook.log. If desktop Apple Music covers the game, switch focus back to the game. Check mods/ViceHook.log for AppleMusicVI and mods/AppleMusicVI/vi_radio.log for station status. The station uses process loopback and temporarily lowers Apple Music in Windows' mixer. If the station is silent (including protected audio) or conflicts with another mod, exit the game and rename AppleRadio.dll to AppleRadio.dll.disabled. Restart for desktop audio mode and check the Windows mixer. No audio files are saved. The display component uses mods/scripts/spotify_phone for artwork and local fonts. Look for 3D display answered, First phone frame sent, and the receipt of a live phone texture in the ViceHook log.

Use a full game restart when changing this mod. Hot reload is unsupported. To uninstall, close the game, remove mods/AppleMusicVI.asi and the mods/AppleMusicVI folder. Remove mods/scripts/spotify_phone only if no other mod uses it.

## Verification and credits

Built against the interfaces of ViceHook 0.13.0 commit 48e0e7f. Imports checked against the local DLL. The simulated host tests registration, tile focus and selection, F8, drawing, controller input and search navigation. A real USB DualSense report was received. The original renderer initialized and received draw events in a simulated host. Rendering on the live game phone and focus behavior still need in-game verification. With the real Apple Music app and the simulated host, the Play button, a searched catalog song and a library song all started playing with the radio not tuned, and focus returned to the window that had it. Game audio on the car radio and behavior inside the live game remain unverified.

Derived from LimPack's MIT Spotify App Mod v1.1.1 and c4k3ss' vi_radio. PhoneDisplay.dll is the original spotify_phone.asi from the supplied ZIP. Only its display event interface is connected. The embedded Luau UI is adapted for ViceHook drawing, keyboard and pad events. The radio targets AppleMusic.exe and omits the Spotify updater. Phone events follow the ViceHook SDK example at https://github.com/0x000NULL/vicehook/tree/48e0e7f/examples/phone-app. See licenses for notices. Apple Music is a trademark of Apple Inc.
