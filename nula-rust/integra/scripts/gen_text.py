# Gera texto pseudo-aleatório determinístico (seed fixa) de ~N MB, linhas de palavras com distribuição tipo Zipf.
import random, sys
out, mb = sys.argv[1], int(sys.argv[2])
rnd = random.Random(42)
letters = "abcdefghijklmnopqrstuvwxyzáéíóãçõ"
vocab = ["".join(rnd.choice(letters) for _ in range(rnd.randint(2, 11))) for _ in range(20000)]
weights = [1.0 / (i + 1) for i in range(len(vocab))]
target = mb * 1024 * 1024
written = 0
with open(out, "w", encoding="utf-8") as f:
    while written < target:
        words = rnd.choices(vocab, weights=weights, k=4000)
        buf = []
        i = 0
        while i < len(words):
            n = rnd.randint(3, 14)
            buf.append(f"{rnd.randint(0, 999999):06d} " + " ".join(words[i:i+n]))
            i += n
        s = "\n".join(buf) + "\n"
        f.write(s)
        written += len(s.encode("utf-8"))
