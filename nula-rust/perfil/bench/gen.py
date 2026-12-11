import random, sys
seed, mb, out = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
r = random.Random(seed)
words = ["".join(r.choice("abcdefghijklmnopqrstuvwxyz") for _ in range(r.randint(3,10))) for _ in range(5000)]
with open(out, "w") as f:
    n = 0
    while n < mb*1024*1024:
        line = f"{r.choice(words)} {r.randint(0,10**7)} {r.choice(words)} {r.random():.6f}\n"
        f.write(line); n += len(line)
