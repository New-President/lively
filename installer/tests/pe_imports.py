"""Read PE normal/delay imports and CLR header without loading/executing binaries."""
import json, struct, sys
from pathlib import Path

def inspect(path):
    b=Path(path).read_bytes()
    u16=lambda o:struct.unpack_from('<H',b,o)[0]
    u32=lambda o:struct.unpack_from('<I',b,o)[0]
    pe=u32(0x3c); opt=pe+24; magic=u16(opt)
    dd=opt+(112 if magic==0x20b else 96)
    sections=opt+u16(pe+20)
    def offset(rva):
        for i in range(u16(pe+6)):
            o=sections+i*40; size,va,rawsize,raw=struct.unpack_from('<IIII',b,o+8)
            if va<=rva<va+max(size,rawsize): return raw+rva-va
        return rva
    def name(rva):
        o=offset(rva); return b[o:b.index(b'\0',o)].decode('ascii')
    normal=[]; delay=[]
    rva=u32(dd+8)
    if rva:
        o=offset(rva)
        while any(b[o:o+20]):
            normal.append(name(u32(o+12))); o+=20
    rva=u32(dd+13*8)
    if rva:
        o=offset(rva)
        while any(b[o:o+32]):
            if not u32(o)&1: raise ValueError('VA delay imports unsupported')
            delay.append(name(u32(o+4))); o+=32
    return dict(path=str(path),imports=normal,delayImports=delay,clrHeader=bool(u32(dd+14*8)))
if __name__=='__main__':
    print(json.dumps([inspect(p) for p in sys.argv[1:]],indent=2))
