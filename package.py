from pathlib import Path as P
from zipfile import ZipFile, ZIP_DEFLATED
root=P(__file__).resolve().parent
src=P.home()/'Downloads/SpotifyAppMod-v1-1-1.zip'
out=root/'AppleMusicVI-Windows.zip'
with ZipFile(src) as old, ZipFile(out,'w',ZIP_DEFLATED) as new:
    for n in old.namelist():
        if not n.startswith('SpotifyAppMod/mod-files/'): continue
        name=n.split('/',1)[1]
        if name.startswith('mod-files/scripts/spotify_phone') or name.endswith('/vi_radio.asi'): continue
        assert '..' not in P(name).parts
        new.writestr(name,old.read(n))
    for f in ['README.md','Connect Apple Music.py','LICENSE','THIRD-PARTY-NOTICES.md','vi_radio/NOTICE.md','vi_radio/LICENSE']:
        new.write(root/f,f)
    for f in ['scripts/apple_phone.luau','scripts/apple_phone/icon.png']:
        new.write(root/f,'mod-files/'+f)
    for lib,folder in [('apple_phone',''),('vi_radio','vi_radio/asi/')]:
        new.write(root/folder/'target/release'/(lib+'.dll'),'mod-files/plugins/'+lib+'.asi')
with ZipFile(out) as z:
    assert z.testzip() is None
    assert 'mod-files/scripts/spotify_phone.luau' not in z.namelist()
    for lib,symbol in [('apple_phone',b'vise_plugin_init'),('vi_radio',b'vi_apple_routed'),('spotify_phone',b'spotify:screen')]:
        data=z.read('mod-files/plugins/'+lib+'.asi')
        assert data.startswith(b'MZ') and symbol in data
    print(len(z.namelist()),out.stat().st_size)
