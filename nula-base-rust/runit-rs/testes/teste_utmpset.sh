#!/bin/bash
# uso: teste_utmpset.sh <utmpset> <saida>   (roda em mount namespace próprio)
U=$1; OUT=$2; T=$(mktemp -d)
python3 - $T <<'P'
import struct,sys
t=sys.argv[1]
def rec(typ,pid,line,ident,user,host,sec):
    b=bytearray(384); struct.pack_into('<hxxi',b,0,typ,pid); b[8:8+len(line)]=line; b[40:40+len(ident)]=ident; b[44:44+len(user)]=user; b[76:76+len(host)]=host; struct.pack_into('<ii',b,340,sec,0); return bytes(b)
open(t+'/utmp','wb').write(rec(2,0,b'~',b'~~',b'reboot',b'6.1',100)+rec(7,123,b'tty9',b'tty9',b'dani',b'casa',200)+rec(7,124,b'tty2',b'tty2',b'outro',b'',300))
open(t+'/wtmp','wb').write(b'')
P
unshare -m bash -c "mount --bind $T/utmp /run/utmp && mount --bind $T/wtmp /var/log/wtmp && $U -w tty9; echo rc=\$?; $U tty7; echo rc=\$?; $U; echo rc=\$?; $U -x a; echo rc=\$?" > $OUT 2>&1
python3 - $T >> $OUT <<'P'
import struct,sys
t=sys.argv[1]
for f in ('utmp','wtmp'):
    d=open(t+'/'+f,'rb').read(); print(f,len(d))
    for i in range(0,len(d),384):
        r=d[i:i+384]; typ,pid=struct.unpack_from('<hxxi',r,0)
        print(' ',typ,pid,r[8:40].rstrip(b'\0'),r[40:44].rstrip(b'\0'),r[44:76].rstrip(b'\0'),r[76:332].rstrip(b'\0'), 'tv>200' if struct.unpack_from('<i',r,340)[0]>1000 else struct.unpack_from('<i',r,340)[0])
P
rm -rf $T
