# Rules for every AI tool working on this mod

Claude, Gemini, ChatGPT/Codex and others take turns on this folder. GitHub `main` (https://github.com/maddenaims/Apple-Music-VI) is the one true version. The repository is public.

## Every time

1. Start with `.\sync.ps1`. If GitHub is newer, run `.\sync.ps1 -Pull`. If there are changes you did not make, read them before you edit; never reset, overwrite or force-push over them.
2. Change the source here. Never edit the installed files in the runner's `mods` folder by hand.
3. `.\sync.ps1 -Install` builds, tests, packages, backs up the installed version into `archive\` and installs. The game must be closed. It never overwrites the player's `vi_radio.toml`.
4. Finish with `.\sync.ps1 -Push "What changed"`. Do not leave work uncommitted or a merge half-finished.

Do not make new `before-*` folders or differently named ZIPs: git has the history, `archive\` has the installed backups, `dist\AppleMusicVI.zip` is the package.

## What is where

| Path | What it is |
|---|---|
| `ViceHook/src` | The phone app: `AppleMusicVI.asi`. `ui.luau` is the whole interface, `lists.rs` reads whole lists, `library.rs` adds, removes and favorites songs, `padhold.rs` keeps the app's buttons from the game's phone |
| `ViceHook/LibraryReader.cs` | Helper that works the Apple Music window through UI Automation |
| `ViceHook/assets` | Files shipped as they are: `PhoneDisplay.dll` (LimPack's renderer, unchanged), icon, default `vi_radio.toml` |
| `ViceHook/mock` | Stand-in for the game: `python ViceHook/mock/run.py` |
| `vi_radio/asi` | The radio station: `AppleRadio.dll`. `tune.rs` switches the station, `gate.rs` stops the music in menus, `exterior.rs` the sound outside the car |
| `licenses` | License texts that go into the package |
| `legacy` | The first edition (VISE loader, Apple developer token). Not built, not shipped |
| `archive`, `dist` | Local only, not in git |

## Easy to get wrong

- Activating a song row in Apple Music only selects it. Playing needs the row's More menu and its `Play "title"` item. The same menu has Delete from Library: match the exact item.
- The headphones' radio object exists even when they are not worn. `tune.rs` asks the game whether they are (`WORN`); do not go back to asking whether their radio already plays, or Play is refused.
- The volume scale (10..100% = -30..+14 dB) is in three places: `exterior.rs`, `save_volume_toml` in `apple.rs` and the limit in `link.rs`.
- Dates for "Sort: Date Added" come from the Date Added column of Songs in Apple Music. The player has to have it on; the mod cannot turn it on.
- Delete from Library opens a confirmation in Apple Music. The helper must answer it and see it close before it reports success.
- Game addresses in `tune.rs`, `game.rs`, `icon.rs` and `padhold.rs` are for game image `b99f876b74d4a77f` (1.0.2.1) only. Keep the checks that refuse anything else.
- `pause_on_start`, `game_audio_only`: the player wants music through the game's audio only, never from the PC.
- The mock drives the real Apple Music app: it makes sound and takes the focus. Do not run it while the player is in the game.
- `package.py` writes the default settings; the player's own volume is in the installed `vi_radio.toml`.
