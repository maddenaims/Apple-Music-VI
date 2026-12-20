"""Runs the phone app against a stand-in for the game (host.rs). It drives the real Apple Music app.
TEST_PAD=1, TEST_NATIVE=1 or nothing: short checks. SCRIPT=<file> with SHOTS=<folder>: a script of key presses."""
import ctypes as c, os, pathlib, shutil, subprocess
p = pathlib.Path(__file__).resolve().parent
v = p.parent
host = p / 'ViceHook.dll'
if not host.exists() or host.stat().st_mtime < (p / 'host.rs').stat().st_mtime:
    subprocess.run(['rustc', '--edition', '2021', '-O', '--crate-type', 'cdylib', '-A', 'warnings', 'host.rs', '-o', 'ViceHook.dll'], cwd=p, check=True)
for src, to in [(v / 'LibraryReader.exe', 'AppleMusicVI/LibraryReader.exe'), (v / 'assets/PhoneDisplay.dll', 'AppleMusicVI/PhoneDisplay.dll'),
                (v / 'assets/vi_radio.toml', 'AppleMusicVI/vi_radio.toml'), (v / 'assets/icon.png', 'scripts/spotify_phone/icon.png'),
                (v.parent / 'vi_radio/asi/target/release/vi_radio.dll', 'AppleMusicVI/AppleRadio.dll')]:
    (p / to).parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, p / to)
os.environ['LOCALAPPDATA'] = str(p / 'dummy')
h = c.CDLL(str(host))
plugin = c.CDLL(str(v / 'target/release/apple_music_vi.dll'))
h.simulate()
