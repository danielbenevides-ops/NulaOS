import zlib, hashlib, sys
print("ZLIB_RUNTIME_VERSION", zlib.ZLIB_RUNTIME_VERSION)
orig = open(sys.argv[1], "rb").read()
h = hashlib.sha256(orig).hexdigest()
ok = True
for zf in sys.argv[2:]:
    d = zlib.decompress(open(zf, "rb").read())
    r = hashlib.sha256(d).hexdigest() == h
    ok &= r
    print("decompress", zf.rsplit("/",1)[-1], "OK" if r else "FALHOU")
c = zlib.compress(orig[:20_000_000], 6)
r = zlib.decompress(c) == orig[:20_000_000]
ok &= r
print("compress+decompress 20MB nivel 6:", len(c), "OK" if r else "FALHOU")
co = zlib.compressobj(9, zlib.DEFLATED, 31)  # gzip wrapper
g = co.compress(orig[:5_000_000]) + co.flush()
import gzip
r = gzip.decompress(g) == orig[:5_000_000]
ok &= r
print("gzip wrapper (wbits=31) via zlib + modulo gzip:", "OK" if r else "FALHOU")
sys.exit(0 if ok else 1)
