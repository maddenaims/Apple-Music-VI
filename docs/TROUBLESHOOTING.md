# Troubleshooting

Restart the game fully after changing the mod; hot reload is not supported.

| What you see | Where to look |
|---|---|
| The app does not appear on the phone | `mods/ViceHook.log`: look for `Phone v3: ... tile=true` and `Player opened` |
| The app opens beside the phone instead of on it | `mods/ViceHook.log`: look for `3D display answered` and `the app is on the 3D phone` |
| The phone moves underneath the app | `mods/ViceHook.log` says `the game's phone no longer sees the app's buttons`. If it says they also reach the phone, use L1/R1 and Square |
| No sound on the station | `mods/AppleMusicVI/vi_radio.log`: look for `feeding on` and `the game plays our station` |
| Play does not switch the station | `mods/AppleMusicVI/vi_radio.log`: lines that start with `tune:` |
| Songs or playlists are missing | Keep Apple Music open, in English, with its sidebar expanded, then use Sync Library |
| A small Apple Music pop-up in the corner | That is Apple Music's own notification. Windows Settings > System > Notifications > Apple Music |

While the game runs, Apple Music is turned down on the PC and heard through the game only. Its volume is put back when the game closes. No audio is saved.

For search results from a store other than the US, put a two-letter country code in `%LOCALAPPDATA%\AppleMusicVI\storefront.txt`.

## Remove it

Close the game, then delete `mods/AppleMusicVI.asi` and the `mods/AppleMusicVI` folder. Delete `mods/scripts/spotify_phone` only if no other mod uses it.
