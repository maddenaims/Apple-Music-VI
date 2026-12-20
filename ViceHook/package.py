from pathlib import Path as P
from zipfile import ZipFile,ZIP_DEFLATED
import tomllib
base=P(__file__).resolve().parent
root=base.parent
archive=root/'AppleMusicVI-ViceHook-Spatial.zip'
with ZipFile(archive,'w',ZIP_DEFLATED,strict_timestamps=False) as z:
 z.write(base/'README.md','README.md')
 z.write(base/'LibraryReader.exe','mods/AppleMusicVI/LibraryReader.exe')
 z.write(root/'target/release/apple_music_vi.dll','mods/AppleMusicVI.asi')
 z.write(root/'vi_radio/asi/target/release/vi_radio.dll','mods/AppleMusicVI/AppleRadio.dll')
 z.write(root/'scripts/apple_phone/icon.png','mods/scripts/spotify_phone/icon.png')
 z.write(base/'assets/PhoneDisplay.dll','mods/AppleMusicVI/PhoneDisplay.dll')
 z.writestr('mods/AppleMusicVI/vi_radio.toml','auto_update = off\npause_on_start = true\ngame_audio_only = true\nalbum_art = true\ncontroller_skip = false\napple_music_lufs = -16\napple_music_trim_db = -8\n')
 z.write(root/'LICENSE','licenses/LimPack.txt')
 z.write(root/'vi_radio/LICENSE','licenses/c4k3ss.txt')
 with ZipFile(root/'build-inputs/vh.zip') as v:
  for n in v.namelist():
   if len(n.split('/'))==2 and n.split('/')[-1].startswith('LICENSE'): z.writestr('licenses/ViceHook.txt',v.read(n))
 origin=next((root/'build-inputs/source').glob('*/licenses'))
 z.write(origin/'Luau.txt','licenses/Luau.txt')
 crates=set()
 for lock in [base/'Cargo.lock',root/'vi_radio/asi/Cargo.lock']:
  for item in tomllib.loads(lock.read_text())['package']:
   if 'source' in item:crates.add(item['name']+'-'+item['version'])
 for crate in sorted(crates):
  src=origin/'rust'/crate
  if not src.exists():src=next((P.home()/'.cargo/registry/src').glob('*/'+crate),src)
  for f in src.glob('*'):
   if f.is_file() and f.name.upper().startswith(('LICENSE','COPYING','NOTICE')):z.write(f,'licenses/rust/'+crate+'/'+f.name)
 with ZipFile(root/'AppleMusicVI-Windows.zip') as old:
  for name in old.namelist():
   if name.startswith('mod-files/licenses/') and not name.endswith('/') and name[10:] not in z.namelist():
    z.writestr(name[10:],old.read(name))
with ZipFile(archive) as z:
 assert len(z.namelist())==len(set(z.namelist()))
 assert z.testzip() is None
 print([s for s in z.namelist() if s.startswith('mods/')])
 assert not any(s.lower().endswith(('vicehook.dll','xinput1_4.dll','kerosene.asi','vise_core.dll')) for s in z.namelist())
 print(archive,archive.stat().st_size)

