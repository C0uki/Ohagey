"""Which of two conversion models is better? (decision 0008)

    compare-models.py measure ENGINE OUT.json ITEMS.json EVAL.tsv
    compare-models.py report OLD.json NEW.json

`measure` starts the engine with an empty profile, converts every item the way
the text service does, and writes down the candidates and the times. The engine
takes the model from where it is installed, so whoever runs this puts the model
there first. Nothing is committed, so nothing is learned.

`report` sets two of those side by side. What counts is not the two totals but
the items on which the models differ: the rest say nothing about which one is
better.

ITEMS.json is AJIMEE-Bench (CC BY-SA 3.0, so it is downloaded and not kept
here), EVAL.tsv is text-service/tools/eval-set.tsv.

.github/workflows/compare-models.yml runs all of it.
"""

import ctypes
import json
import math
import os
import statistics
import struct
import subprocess
import sys
import tempfile
import time


# ── The engine (engine/Sources/OhageyEngineProto/ohagey.proto) ──────────────

def varint(value):
    out = bytearray()
    while value > 0x7F:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(out + bytes([value]))


def field(number, value):
    if isinstance(value, int):
        return varint(number << 3) + varint(value)
    if isinstance(value, str):
        value = value.encode()
    return varint(number << 3 | 2) + varint(len(value)) + value


def fields(data):
    """The (number, value) pairs of a message."""
    at = 0

    def number():
        nonlocal at
        value = shift = 0
        while True:
            byte = data[at]
            at += 1
            value |= (byte & 0x7F) << shift
            if byte < 0x80:
                return value
            shift += 7

    while at < len(data):
        key = number()
        value = number()
        if key & 7 == 2:
            value, at = data[at:at + value], at + value
        elif key & 7 != 0:
            raise ValueError(f"wire type {key & 7}")
        yield key >> 3, value


class Engine:
    def __init__(self, path):
        session = ctypes.c_ulong()
        ctypes.windll.kernel32.ProcessIdToSessionId(os.getpid(), ctypes.byref(session))
        name = rf"\\.\pipe\ohagey_session_{session.value}"
        self.process = None
        if path:
            if os.path.basename(name) in os.listdir(r"\\.\pipe"):
                sys.exit("an engine is already running; close it first")
            profile = dict(os.environ, LOCALAPPDATA=tempfile.mkdtemp(prefix="ohagey-compare-"))
            self.process = subprocess.Popen([path], env=profile)
        deadline = time.monotonic() + 60
        while True:
            try:
                self.pipe = open(name, "r+b", buffering=0)
                return
            except OSError:
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.1)

    def close(self):
        self.pipe.close()
        if self.process:
            self.process.kill()
            self.process.wait()

    def read(self, count):
        data = b""
        while len(data) < count:
            more = self.pipe.read(count - len(data))
            if not more:
                raise EOFError("the engine hung up")
            data += more
        return data

    def convert(self, reading, left):
        """The candidates, best first, and whether the model had a say."""
        request = field(1, reading) + field(3, field(1, left))
        message = field(1, 1) + field(2, request)
        self.pipe.write(struct.pack("<I", len(message)) + message)
        response = list(fields(self.read(struct.unpack("<I", self.read(4))[0])))
        status = dict(fields(dict(response).get(2, b"")))
        if status.get(1, 0) != 0:
            raise RuntimeError(f"the engine says {status}")
        answer = list(fields(dict(response)[3]))
        candidates = [dict(fields(value)).get(1, b"").decode() for number, value in answer if number == 1]
        return candidates, bool(dict(answer).get(2, 0))


# ── Measuring ───────────────────────────────────────────────────────────────

def hiragana(text):
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text)


def load(items_path, eval_path):
    with open(items_path, encoding="utf-8") as file:
        for item in json.load(file):
            left = item["context_text"]
            yield "with context" if left else "without context", left, hiragana(item["input"]), item["expected_output"]
    with open(eval_path, encoding="utf-8") as file:
        for line in file:
            reading, tab, expected = line.rstrip("\n").partition("\t")
            if tab and not line.startswith("#"):
                yield "our own set", "", reading, [expected]


def measure(engine_path, out, items_path, eval_path):
    engine = Engine(engine_path)
    try:
        # Loading the model is not what is being timed.
        time.sleep(5)
        engine.convert("はじめ", "")
        results = []
        for group, left, reading, expected in load(items_path, eval_path):
            started = time.perf_counter()
            candidates, neural = engine.convert(reading, left)
            elapsed = (time.perf_counter() - started) * 1000
            if not neural:
                sys.exit("the model is not in use, so there is nothing to compare")
            results.append(dict(group=group, left=left, reading=reading, expected=expected,
                                candidates=candidates[:10], ms=elapsed))
    finally:
        engine.close()
    with open(out, "w", encoding="utf-8") as file:
        json.dump(results, file, ensure_ascii=False, indent=1)
    print(f"{len(results)} conversions -> {out}")


# ── Comparing ───────────────────────────────────────────────────────────────

def right(result, among=1):
    return any(text in result["expected"] for text in result["candidates"][:among])


def chance(better, worse):
    """How often two equally good models would differ at least this unevenly."""
    count = better + worse
    tail = sum(math.comb(count, k) for k in range(min(better, worse) + 1))
    return min(1.0, 2 * tail / 2 ** count)


def report(old_path, new_path):
    old, new = (json.load(open(path, encoding="utf-8")) for path in (old_path, new_path))
    assert [r["reading"] for r in old] == [r["reading"] for r in new]
    pairs = list(zip(old, new))

    print(f"{'':<18}{'items':>6}{'old':>6}{'new':>6}{'fixed':>7}{'broken':>8}{'old top 10':>12}{'new top 10':>12}")
    benchmark = [pair for pair in pairs if pair[0]["group"] != "our own set"]
    groups = [(name, [p for p in pairs if p[0]["group"] == name])
              for name in ("with context", "without context")]
    groups += [("AJIMEE-Bench", benchmark), ("our own set", [p for p in pairs if p[0]["group"] == "our own set"])]
    for name, group in groups:
        fixed = sum(right(b) and not right(a) for a, b in group)
        broken = sum(right(a) and not right(b) for a, b in group)
        print(f"{name:<18}{len(group):>6}{sum(right(a) for a, _ in group):>6}{sum(right(b) for _, b in group):>6}"
              f"{fixed:>7}{broken:>8}{sum(right(a, 10) for a, _ in group):>12}{sum(right(b, 10) for _, b in group):>12}")
        if name == "AJIMEE-Bench":
            print(f"  two equally good models would differ this much {chance(fixed, broken):.1%} of the time")
    print(f"first candidate differs on {sum(a['candidates'][:1] != b['candidates'][:1] for a, b in pairs)} of {len(pairs)}")

    print("\nmilliseconds")
    for name, times in ("old", [a["ms"] for a, _ in pairs]), ("new", [b["ms"] for _, b in pairs]):
        times.sort()
        print(f"  {name}: median {statistics.median(times):.0f}, 95% {times[int(len(times) * 0.95)]:.0f}, max {times[-1]:.0f}")

    for title, one, other in ("fixed", 1, 0), ("broken", 0, 1):
        print(f"\n{title}")
        for pair in pairs:
            if right(pair[one]) and not right(pair[other]):
                a, b = pair
                print(f"  [{a['left']}] {a['reading']}\n    old {a['candidates'][0]}\n    new {b['candidates'][0]}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    {"measure": measure, "report": report}[sys.argv[1]](*sys.argv[2:])
