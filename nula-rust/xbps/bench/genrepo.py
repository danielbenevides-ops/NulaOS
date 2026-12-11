import zstandard, tarfile, io, random, sys, hashlib
random.seed(1); N=int(sys.argv[2]); out=sys.argv[1]
words="lib gtk qt python perl rust go font x11 wayland mesa audio net core util devel doc data tools".split()
parts=['<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n']
names=sorted({f"{random.choice(words)}-{random.choice(words)}{i}" for i in range(N)})
for n in names:
    deps=''.join(f'\t\t\t<string>{random.choice(names)}&gt;=1.0_1</string>\n' for _ in range(random.randint(0,8)))
    shl=''.join(f'\t\t\t<string>lib{n}{k}.so.{k}</string>\n' for k in range(random.randint(0,4)))
    parts.append(f"""\t<key>{n}</key>\n\t<dict>\n\t\t<key>architecture</key>\n\t\t<string>x86_64</string>\n\t\t<key>build-date</key>\n\t\t<string>2026-11-0{random.randint(1,9)} 12:00 UTC</string>\n\t\t<key>filename-sha256</key>\n\t\t<string>{hashlib.sha256(n.encode()).hexdigest()}</string>\n\t\t<key>filename-size</key>\n\t\t<integer>{random.randint(1000,9000000)}</integer>\n\t\t<key>homepage</key>\n\t\t<string>https://example.org/{n}</string>\n\t\t<key>installed_size</key>\n\t\t<integer>{random.randint(1000,30000000)}</integer>\n\t\t<key>license</key>\n\t\t<string>MIT</string>\n\t\t<key>maintainer</key>\n\t\t<string>Orphaned &lt;orphan@voidlinux.org&gt;</string>\n\t\t<key>pkgver</key>\n\t\t<string>{n}-1.{random.randint(0,30)}_1</string>\n\t\t<key>run_depends</key>\n\t\t<array>\n{deps}\t\t</array>\n\t\t<key>shlib-provides</key>\n\t\t<array>\n{shl}\t\t</array>\n\t\t<key>short_desc</key>\n\t\t<string>Package {n} for the NulaOS benchmark repository</string>\n\t</dict>\n""")
parts.append('</dict>\n</plist>\n')
idx=''.join(parts).encode()
b=io.BytesIO(); tf=tarfile.open(fileobj=b,mode='w',format=tarfile.USTAR_FORMAT)
for name,data in [('index.plist',idx),('index-meta.plist',b''),('stage.plist',b'')]:
    ti=tarfile.TarInfo(name); ti.size=len(data); ti.mode=0o644; tf.addfile(ti,io.BytesIO(data))
tf.close()
z=zstandard.ZstdCompressor(level=9).compress(b.getvalue())
open(out+'/x86_64-repodata','wb').write(z)
print(len(names),'pacotes; plist',len(idx),'bytes; repodata',len(z),'bytes')
