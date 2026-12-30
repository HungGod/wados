#!/usr/bin/env python3
"""pack.py: every block in use is written, and nothing is left of what was there."""
import os, random, subprocess, sys, tempfile

here = os.path.dirname(os.path.realpath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, here)
import pack

M = pack.MIB
assert pack.runs([1, 2, 3, 7]) == [[1, 3], [7, 1]]
with tempfile.TemporaryDirectory() as t:
    # 20 MiB and a bit; blocks 0-9, one in the 3rd MiB, a run over 5 to 7, and the end.
    size = 20 * M + 8192
    use = [(0, 10), (600, 601), (1300, 1800), (size // 4096 - 1, size // 4096)]
    img, r = bytearray(size), random.Random(1)
    for a, b in use[:2] + use[3:]:
        img[a * 4096 : b * 4096] = r.randbytes((b - a) * 4096)
    free, at = [], 0
    for a, b in use:
        free += [f"{at}-{a - 1}"] if a > at else []
        at = b
    open(f"{t}/img", "wb").write(img)
    open(f"{t}/said", "w").write(
        f"Block count:              {size // 4096}\nBlock size:               4096\n  Free blocks: {', '.join(free[:2])}\n  Free blocks: {', '.join(free[2:])}\n  Free blocks: \n"
    )
    run = lambda *a: subprocess.run([sys.executable, "-I", f"{here}/pack.py", *a], check=True, stdout=subprocess.PIPE).stdout
    run("map", f"{t}/img", f"{t}/said", t)
    dev = bytearray(r.randbytes(size))  # what Android left
    data = run("part", f"{t}/img", f"{t}/0.map")
    for name in ("0", "zeros"):
        i = 0
        for line in open(f"{t}/{name}.map"):
            u, n = map(int, line.split())
            part = data[i : i + n * M] if name == "0" else bytes(n * M)
            dev[u * M : u * M + len(part)] = part
            i += n * M
    assert len(dev) == size
    for a, b in use:
        assert dev[a * 4096 : b * 4096] == img[a * 4096 : b * 4096], (a, b)
    assert open(f"{t}/zeros.map").read() == "5 3\n", open(f"{t}/zeros.map").read()
print("ok: what the install writes")
