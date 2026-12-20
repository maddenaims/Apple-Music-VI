from pathlib import Path as P
import struct
class PE:
 def __init__(self,p):
  self.b=P(p).read_bytes()
  pe=self.u(60)
  assert self.u(pe)==0x4550 and self.h(pe+4)==0x8664
  self.data=pe+24+112
  sec=pe+24+self.h(pe+20)
  self.sections=[struct.unpack_from('<4I',self.b,sec+i*40+8) for i in range(self.h(pe+6))]
 def h(self,i):return struct.unpack_from('<H',self.b,i)[0]
 def u(self,i):return struct.unpack_from('<I',self.b,i)[0]
 def off(self,r):
  return next(ptr+r-va for n,va,sz,ptr in self.sections if va<=r<va+max(n,sz))
 def string(self,r):return self.b[self.off(r):].split(b'\0',1)[0].decode()
 def exports(self):
  base=self.off(self.u(self.data))
  table=self.off(self.u(base+32))
  return {self.string(self.u(table+i*4)) for i in range(self.u(base+24))}
 def imports(self):
  base=self.off(self.u(self.data+8))
  while self.u(base+12):
   name=self.string(self.u(base+12)).lower()
   a=self.off(self.u(base) or self.u(base+16)); names=set()
   while self.u(a):
    if not self.u(a+4)&0x80000000:names.add(self.string(self.u(a)+2))
    a+=8
   yield name,names
   base+=20
if __name__=='__main__':
 import sys
 v=P(__file__).resolve().parent.parent
 dll=PE(sys.argv[1]) # the runner's mods/ViceHook.dll
 plug=PE(v/'target/release/apple_music_vi.dll')
 radio=PE(v.parent/'vi_radio/asi/target/release/vi_radio.dll')
 imports=dict(plug.imports())
 print(sorted(imports))
 needed=imports['vicehook.dll']
 print('ViceHook imports',len(needed),'missing',needed-dll.exports())
 assert len(needed)>=16 and not needed-dll.exports()
 assert 'vi_apple_routed' in radio.exports()
 for name in list(imports)+list(dict(radio.imports())):
  assert not any(x in name for x in ['vise','spotify'])
 print('Radio export and dependencies OK')
