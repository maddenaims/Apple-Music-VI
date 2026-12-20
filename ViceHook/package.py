"""Makes dist/AppleMusicVI.zip from the last build. Needs nothing from outside the repository but the Rust crates cargo
downloaded, whose license texts are added to licenses/ when a new one turns up."""
from pathlib import Path as P
from zipfile import ZipFile, ZIP_DEFLATED
import tomllib

base = P(__file__).resolve().parent
root = base.parent
licenses = root / 'licenses'

crates = set()
for lock in [base / 'Cargo.lock', root / 'vi_radio/asi/Cargo.lock']:
    for item in tomllib.loads(lock.read_text(encoding='utf-8'))['package']:
        if 'source' in item:
            crates.add(item['name'] + '-' + item['version'])
missing = []
for crate in sorted(crates):
    to = licenses / 'rust' / crate
    if to.is_dir():
        continue
    src = next((P.home() / '.cargo/registry/src').glob('*/' + crate), None)
    texts = [f for f in src.iterdir() if f.is_file() and f.name.upper().startswith(('LICENSE', 'COPYING', 'NOTICE'))] if src else []
    if not texts:
        missing.append(crate)
        continue
    to.mkdir(parents=True)
    for f in texts:
        (to / f.name).write_bytes(f.read_bytes())

files = {
    'README.md': root / 'README.md',
    'mods/AppleMusicVI.asi': base / 'target/release/apple_music_vi.dll',
    'mods/AppleMusicVI/AppleRadio.dll': root / 'vi_radio/asi/target/release/vi_radio.dll',
    'mods/AppleMusicVI/LibraryReader.exe': base / 'LibraryReader.exe',
    'mods/AppleMusicVI/PhoneDisplay.dll': base / 'assets/PhoneDisplay.dll',
    'mods/AppleMusicVI/vi_radio.toml': base / 'assets/vi_radio.toml',
    'mods/scripts/spotify_phone/icon.png': base / 'assets/icon.png',
}
for f in sorted(licenses.rglob('*')):
    if f.is_file():
        files['licenses/' + f.relative_to(licenses).as_posix()] = f

out = root / 'dist/AppleMusicVI.zip'
out.parent.mkdir(exist_ok=True)
with ZipFile(out, 'w', ZIP_DEFLATED, strict_timestamps=False) as z:
    for name, f in files.items():
        z.write(f, name)
with ZipFile(out) as z:
    assert z.testzip() is None
    assert z.read('mods/AppleMusicVI.asi').startswith(b'MZ')
    assert b'vi_apple_routed' in z.read('mods/AppleMusicVI/AppleRadio.dll')
print(out, out.stat().st_size)
if missing:
    print('No license text in the crate itself:', ', '.join(missing))
