"""Rebuild the offline subtitle dictionary from a pinned ECDICT CSV.

python scripts/build-dictionary.py path/to/ecdict.csv
https://raw.githubusercontent.com/skywind3000/ECDICT/39cfb9672c0906b63569e0453c2e6abfb9ab182a/ecdict.csv
See notices/ECDICT.txt for attribution and license.
"""

import csv
import gzip
import hashlib
import re
import sys
from pathlib import Path

source = Path(sys.argv[1])
if (
    hashlib.sha256(source.read_bytes()).hexdigest()
    != "d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc"
):
    raise SystemExit("Unexpected ECDICT revision")
entries, inflections = {}, {}
with source.open(encoding="utf-8-sig", newline="") as f:
    for row in csv.DictReader(f):
        word = row["word"].lower().strip()
        if not re.fullmatch(r"[a-z][a-z'-]*(?: [a-z'-]+){0,7}", word):
            continue
        # Keep words attested in the frequency lists, exam lists, common
        # contractions, and multi-word expressions. Store inflections as links.
        ranked = any(
            row[k] not in ("", "0") for k in ("frq", "bnc", "collins", "oxford", "tag")
        )
        if not ranked and " " not in word and "'" not in word:
            continue
        glosses = [
            g.strip() for g in row["translation"].replace(r"\r", "").split(r"\n")
        ]
        meaning = (
            "；".join(g for g in glosses if g and not g.startswith("[")) or glosses[0]
        )
        if not meaning or not re.search("[一-鿿]", meaning):
            continue
        entries[word] = (row["phonetic"], " ".join(meaning.split())[:320], "")
        for item in row["exchange"].split("/"):
            kind, _, variant = item.partition(":")
            if kind in ("p", "d", "i", "3", "s", "r", "t") and re.fullmatch(
                "[a-z'-]+", variant
            ):
                inflections.setdefault(variant, word)

# Short conversational senses for everyday subtitles.
for word, meaning in {
    "a": "一（个）；某一个",
    "the": "定冠词，指双方都知道的人或事物",
    "i": "我",
    "we": "我们",
    "it": "它；这件事",
    "hello": "你好；喂",
    "awesome": "太棒了；令人惊叹的",
    "just in time": "正好赶上；恰好来得及",
    "in time": "及时；迟早",
    "make it": "赶到；成功做到；撑过去",
    "made it": "赶到了；做到了",
    "get away with": "做了坏事却逃过惩罚；蒙混过关",
    "look at": "看；观察；考虑",
    "a long day": "漫长而辛苦的一天",
    "it's": "it is 或 it has 的缩写",
    "i'm": "I am 的缩写",
    "gonna": "打算，将要（going to 的口语形式）",
    "wanna": "想要（want to 的口语形式）",
    "gotta": "得，必须（have got to 的口语形式）",
    "hang on": "等一下；坚持住；抓紧",
    "never mind": "没关系；别在意",
    "no way": "绝不可能；不会吧",
    "come on": "快点；得了吧；加油",
    "figure out": "弄懂；想出；解决",
    "take care": "保重；当心",
    "how's it going": "最近怎么样？",
    "what's up": "怎么了？最近怎么样？",
}.items():
    entries[word] = (entries.get(word, ("",))[0], meaning, "")
for word, lemma in inflections.items():
    entries.setdefault(word, ("", "", lemma))

dest = Path(__file__).resolve().parents[1] / "data" / "english.tsv.gz"
dest.parent.mkdir(exist_ok=True)
with gzip.GzipFile(str(dest), "wb", mtime=0, compresslevel=9) as out:
    for key, fields in sorted(entries.items()):
        out.write(("\t".join((key, *fields)) + "\n").encode("utf-8"))
print(
    f"{len(entries)} entries, {sum(' ' in w for w in entries)} expressions, {dest.stat().st_size} bytes"
)
