#!/usr/bin/env python3
"""Huit PNG déterministes sans bibliothèque graphique, aucune image privée."""
from pathlib import Path
import zlib, struct, random, sys
def chunk(tag,b):
    return struct.pack('>I',len(b))+tag+b+struct.pack('>I',zlib.crc32(tag+b))
def save(name,w,h,depth,color,pixel,extra=b''):
    rows=b''.join(b'\0'+b''.join(pixel(x,y) for x in range(w)) for y in range(h))
    h=struct.pack('>IIBBBBB',w,h,depth,color,0,0,0)
    png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',h)+extra+chunk(b'tEXt',b'Note\0PixMinima lab')+chunk(b'IDAT',zlib.compress(rows,6))+chunk(b'IEND',b'')
    with (out/(name+'.png')).open('xb') as f: f.write(png)
if __name__=='__main__':
    out=Path(sys.argv[1])
    out.mkdir(exist_ok=False,parents=True)
    rnd=random.Random(9687907)
    save('A-rampa16',257,101,16,0,lambda x,y:struct.pack('>H',(x*101+y*19+x*y)%65536))
    save('B-alpha',131,151,8,6,lambda x,y:bytes((x,y,(x*y)%256,0 if (x+y)%11<6 else 255)))
    save('C-bandes',512,47,8,2,lambda x,y:bytes(((x//4+y//5)%127,7*(x//20),y*4)))
    save('D-palette',211,139,8,3,lambda x,y:bytes([((x//9)^(y//7))%19]),
         chunk(b'PLTE',bytes((i*71)%256 for i in range(19*3)))+chunk(b'tRNS',bytes(i*11 for i in range(19))))
    save('E-bruit',155,119,8,2,lambda x,y:rnd.randbytes(3))
    save('F-aplats',302,151,8,0,lambda x,y:bytes([255 if (x<18 or y%21!=4) else 10]))
    save('G-tuile',72,384,8,0,lambda x,y:bytes([((x%24)*7^(y%23)*5)%256]))
    save('H-mixte',207,168,8,2,lambda x,y:rnd.randbytes(3) if y>119 else bytes((x,y%16,240)))
