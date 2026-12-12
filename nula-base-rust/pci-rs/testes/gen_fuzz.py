import random, sys
seed = int(sys.argv[1]); random.seed(seed)
out = []
for dev in range(8):
    cfg = bytearray(random.getrandbits(8) for _ in range(4096))
    cfg[6] |= 0x10                      # tem lista de capabilities
    cfg[0x0e] = random.choice([0, 1, 2, 0x80, 0x81, 5])
    cfg[0x34] = random.choice([0x40, 0x50, 0x60, 0x80, 0xa0, 0xc0])
    p = cfg[0x34]
    ids = [1,2,3,4,5,6,7,8,9,0xa,0xb,0xc,0xd,0xe,0xf,0x10,0x11,0x12,0x13,0x14,0]
    for k in range(random.randint(1, 6)):
        if p + 0x30 > 0x100: break
        cfg[p] = random.choice(ids)
        nxt = p + random.choice([0x10, 0x14, 0x20, 0x30]) if k < 5 else 0
        nxt = nxt if nxt < 0xf0 else 0
        cfg[p+1] = nxt & 0xfc
        if cfg[p] == 0x10:  # express: tipo aleatório
            cfg[p+2] = random.choice([0x02, 0x12, 0x42, 0x52, 0x62, 0x72, 0x82, 0x92, 0xa2])
        p = nxt
        if not p: break
    # cadeia estendida
    q = 0x100
    eids = list(range(0, 0x35))
    for k in range(random.randint(1, 10)):
        nxt = q + random.choice([0x40, 0x80, 0xc0, 0x100]) if k < 9 else 0
        if nxt >= 0xf00: nxt = 0
        h = random.choice(eids) | (random.randint(0, 3) << 16) | (nxt << 20)
        cfg[q:q+4] = h.to_bytes(4, 'little')
        q = nxt
        if not q: break
    out.append('%02x:%02x.%d Fuzz device\n' % (seed % 256, dev, 0))
    for o in range(0, 4096, 16):
        out.append('%03x: ' % o + ' '.join('%02x' % b for b in cfg[o:o+16]) + '\n')
    out.append('\n')
sys.stdout.write(''.join(out))
