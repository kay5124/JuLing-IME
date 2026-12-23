"""以指定版本的 Tatoeba 普通話句庫重建離線統計或重播保留集。"""
import argparse
import bz2
import collections
import hashlib
import itertools
import re
import struct
import subprocess
import sys
from pathlib import Path

SHA256 = "7e80ae8132ad6891a9c4e5effeee88003d28597da9902618827200a499433d4b"


def corpus(path):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError("需要 2026-12-19 cmn_sentences_detailed.tsv.bz2")
    lines = bz2.decompress(data).decode().splitlines()
    converted = subprocess.run(
        ["opencc", "-c", "s2tw.json"], check=True, text=True, capture_output=True,
        input="\n".join(line.split("\t")[2] for line in lines)
    ).stdout.splitlines()
    authors, train, test = set(), {}, {}
    for line, text in zip(lines, converted, strict=True):
        number, _, _, author, *_ = line.split("\t")
        authors.add(author)
        for chunk in re.findall("[一-鿿]+", text):
            split = hashlib.sha256(chunk.encode()).digest()[0]
            (test if split < 16 else train).setdefault(chunk, number)
    return authors, train, test


def statistics(train):
    counts = collections.Counter()
    for text in train:
        for size in (1, 2, 3):
            counts.update(text[i:i + size] for i in range(len(text) - size + 1))
        # 每句每對非相鄰字只計一次，避免重複字放大相關性。
        counts.update({"~" + min(a, b) + max(a, b) for i, a in enumerate(text)
                       for b in text[i + 2:] if a != b})
    for gram, n in sorted(counts.items()):
        minimum = 5 if gram.startswith("~") else 2 if len(gram) == 3 else 1
        if n >= minimum:
            print(f"{gram}\t{n}")


def strokes(key):
    result = ""
    for a, b in zip(key[::2], key[1::2]):
        value = a - 48 + (b - 48) * 79
        for group in (" 1qaz2wsxedcrfv5tgbyhn", " ujm", " 8ik,9ol.0p;/-"):
            value, index = divmod(value, len(group))
            if index:
                result += group[index]
        result += " 6347"[value]
    return result


def dictionary(folder):
    data = (folder / "words.data").read_bytes()
    offsets = [n for n, in struct.iter_unpack("<I", (folder / "words.offsets").read_bytes())]
    readings = {}
    for start, end in itertools.pairwise(offsets):
        key, values = data[start:end].split(b"\t", 1)
        if len(key) % 2 or key.startswith((b"_ctrl_", b"_half_", b"_kana_", b"_letter_",
                                         b"_number_", b"_numpad_", b"_punctuation_")):
            continue
        parts = values.decode().split()
        for word, score in zip(parts[::2], parts[1::2]):
            if len(word) * 2 == len(key) and float(score) > readings.get(word, (-100,))[0]:
                readings[word] = (float(score), key)
    return readings


def encode(text, readings):
    path = [(0, b"")]
    for end in range(1, len(text) + 1):
        choices = [(path[i][0] + score, path[i][1] + keys)
                   for i in range(max(0, end - 9), end)
                   if (entry := readings.get(text[i:end]))
                   for score, keys in [entry]]
        if not choices:
            return None
        path.append(max(choices))
    return strokes(path[-1][1])


def evaluate(test, folder, programs, latency):
    readings = dictionary(folder)
    cases = [(number, text, keys) for text, number in test.items()
             if 5 <= len(text) <= 32 and (keys := encode(text, readings))]
    if latency:
        text = "".join(text for _, text, _ in cases)
        keys = [encode(text[i:i+40], readings) for i in range(0, 4000, 40)]
        for program in programs:
            subprocess.run([program, "--latency"], input="\n".join(keys), text=True,
                           check=True, stdout=subprocess.DEVNULL)
        return
    stream = "".join(keys + "\n" for _, _, keys in cases)
    total = sum(len(text) for _, text, _ in cases)
    print(len(cases), total, "含人稱或語氣詞", sum(bool(re.search("[我你他她嗎呢吧啊]", s))
                                              for _, s, _ in cases))
    outputs = []
    for program in programs:
        result = subprocess.run([program], input=stream, text=True, capture_output=True, check=True)
        outputs.append(result.stdout.splitlines())
        errors = sum(a != b for (_, text, _), out in zip(cases, outputs[-1], strict=True)
                     for a, b in zip(text, out, strict=True))
        print(program, errors, errors / total)
    if len(outputs) == 2:
        for improved in (True, False):
            examples = [(number, a, b) for (number, text, _), a, b in zip(cases, *outputs)
                        if a != b and text == (b if improved else a)]
            print("整句改對" if improved else "整句改錯", len(examples), examples[:10])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--authors", action="store_true")
    parser.add_argument("--dictionary", type=Path)
    parser.add_argument("--replay", nargs="+")
    parser.add_argument("--latency", action="store_true")
    args = parser.parse_args()
    authors, train, test = corpus(args.source)
    print(f"訓練 {len(train)}，保留 {len(test)}", file=sys.stderr)
    if args.authors:
        print(", ".join(sorted(authors)))
    elif args.replay:
        evaluate(test, args.dictionary, args.replay, args.latency)
    else:
        statistics(train)
