"""以兩份固定版本的正體中文資料補足相鄰字統計。只輸出達門檻的計數。"""
import argparse
import collections
import hashlib
import json
import re
from pathlib import Path

SAYIT = "19a73deb16d0e4594f892925bd8c54a1a62e6be7c85fe49f07b7c09e57f3a936"
VSCODE = "d334e0552be14b684881c71556a1f23e608251d0d05983dfde73847445552152"


def checked(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"{path} 與 README 指定的來源版本不同")
    return data


def statistics(texts, prefix, minimum):
    counts = collections.Counter()
    seen = set()
    for text in texts:
        for chunk in re.findall("[一-鿿]{2,}", text):
            # 與 context-model.py 採用相同分桶，同一句不進入保留集與統計兩邊。
            digest = hashlib.sha256(chunk.encode()).digest()
            if digest[0] < 16 or digest in seen:
                continue
            seen.add(digest)
            counts.update(chunk[i:i+2] for i in range(len(chunk) - 1))
    for pair, n in sorted(counts.items()):
        if n >= minimum:
            print(f"{prefix}{pair}\t{min(n, 65535)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("turns", type=Path)
    parser.add_argument("localization", type=Path)
    args = parser.parse_args()
    contents = json.loads(checked(args.localization, VSCODE))["contents"]
    statistics((s for group in contents.values() for s in group.values()), "!", 4)
    turns = checked(args.turns, SAYIT).splitlines()
    statistics((json.loads(line)["text"] for line in turns), "@", 16)
