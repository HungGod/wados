#!/usr/bin/env python3
"""What of a filesystem's image has to be written to the phone.

    pack.py map IMAGE DUMPE2FS OUT    OUT/zeros.map, and per part OUT/N.map and N.sha256
    pack.py part IMAGE OUT/N.map      that part's bytes, on stdout

In MiB. A MiB with a block in use is written, as nothing if there's nothing in
it: what Android left there would else be read as ours. The rest stays as it
is. DUMPE2FS is what `dumpe2fs IMAGE` says.
"""
import hashlib, os, re, sys

MIB = 1 << 20
PART = 384  # MiB: it waits in the phone's memory


def used(text, size):
    """The MiB with a block in use, from the lists of free ones."""
    block = int(re.search(r"^Block size: +(\d+)$", text, re.M)[1])
    count = int(re.search(r"^Block count: +(\d+)$", text, re.M)[1])
    assert count * block == size // block * block, "the filesystem isn't as large as its image"
    free = []
    for line in re.findall(r"^  Free blocks: (.*)$", text, re.M):
        for r in filter(None, line.split(", ")):
            a, _, b = r.partition("-")
            free.append((int(a), int(b or a) + 1))
    assert free, "no free block in the whole image?"
    units, at = set(), 0
    for a, b in sorted(free) + [(count, count)]:
        assert a >= at, "free blocks overlap"
        if a > at:
            units.update(range(at * block // MIB, (a * block - 1) // MIB + 1))
        at = b
    return sorted(units)


def runs(units):
    """[1, 2, 3, 7] is 1 for 3, 7 for 1."""
    out = []
    for u in units:
        if out and out[-1][0] + out[-1][1] == u:
            out[-1][1] += 1
        else:
            out.append([u, 1])
    return out


def save(path, units):
    with open(path, "w") as f:
        f.writelines(f"{u} {n}\n" for u, n in runs(units))


def read(fd, u):
    return os.pread(fd, MIB, u * MIB)


def main():
    if sys.argv[1:2] == ["part"]:
        fd = os.open(sys.argv[2], os.O_RDONLY)
        for line in open(sys.argv[3]):
            u, n = map(int, line.split())
            for i in range(u, u + n):
                sys.stdout.buffer.write(read(fd, i))
        return
    _, image, said, out = sys.argv[1:]
    fd = os.open(image, os.O_RDONLY)
    size = os.fstat(fd).st_size
    last = (size - 1) // MIB
    zeros, data = [], []
    for u in used(open(said, errors="replace").read(), size):
        try:
            hole = os.lseek(fd, u * MIB, os.SEEK_DATA) >= (u + 1) * MIB
        except OSError:
            hole = True
        # The last one may be less than a whole MiB: always as data, and last.
        (zeros if u != last and (hole or not any(read(fd, u))) else data).append(u)
    save(f"{out}/zeros.map", zeros)
    parts = [data[i : i + PART] for i in range(0, len(data), PART)]
    for i, p in enumerate(parts):
        save(f"{out}/{i}.map", p)
        h = hashlib.sha256()
        for u in p:
            h.update(read(fd, u))
        open(f"{out}/{i}.sha256", "w").write(h.hexdigest() + "\n")
    h, nothing = hashlib.sha256(), bytes(MIB)
    for _ in zeros:
        h.update(nothing)
    open(f"{out}/zeros.sha256", "w").write(h.hexdigest() + "\n")
    print(f"{len(data)} MiB in {len(parts)} parts, {len(zeros)} MiB cleared, of {last + 1}")


if __name__ == "__main__":
    main()
