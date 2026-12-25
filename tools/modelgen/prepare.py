"""Download the corpora and turn them into the plain text modelgen reads.

    python tools/modelgen/prepare.py <data dir>

Needs about 600 MB of downloads and 2 GB of disk. Files already there are kept.
"""

import bz2
import html
import re
import sys
import urllib.request
import zipfile
import zlib
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

OPUS = "https://object.pouta.csc.fi/OPUS-"
# name: (url, how many bytes from the start, or None for all)
CORPORA = {
    "os": (OPUS + "OpenSubtitles/v2024/mono/bn.txt.gz", None),
    "gv": (OPUS + "GlobalVoices/v2018q4/mono/bn.txt.gz", None),
    "qed": (OPUS + "QED/v2.0a/mono/bn.txt.gz", None),
    "tat": (OPUS + "Tatoeba/v2023-04-12/mono/bn.txt.gz", None),
    "cca": (OPUS + "CCAligned/v1/mono/bn.txt.gz", 80_000_000),
    "wiki": ("https://dumps.wikimedia.org/bnwiki/latest/bnwiki-latest-pages-articles.xml.bz2", 250_000_000),
}
PAIRS = "https://huggingface.co/datasets/ai4bharat/Aksharantar/resolve/main/ben.zip"

BANGLA = re.compile("[\u0980-\u09ff]")
MARKUP = re.compile(r"<ref.*?(?:/>|</ref>)|<[^>]*>")
TEMPLATE = re.compile(r"\{\{[^{}]*\}\}")
LINK = re.compile(r"\[\[(?:[^\]|]*\|)?([^\]|]*)\]\]")


def download(url, path, limit=None):
    if path.exists():
        return
    request = urllib.request.Request(url, headers={"User-Agent": "modelgen"})
    if limit:
        request.add_header("Range", f"bytes=0-{limit}")
    partial = path.with_suffix(".part")
    with urllib.request.urlopen(request) as source, open(partial, "wb") as out:
        while chunk := source.read(1 << 20):
            out.write(chunk)
    partial.rename(path)


def lines(path):
    """Lines of a compressed file, which may be cut off at the end."""
    new = bz2.BZ2Decompressor if path.suffix == ".bz2" else lambda: zlib.decompressobj(31)
    stream, rest = new(), b""
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            while chunk:
                rest += stream.decompress(chunk)
                chunk = stream.unused_data if stream.eof else b""
                if stream.eof:
                    stream = new()
            *whole, rest = rest.split(b"\n")
            for line in whole:
                yield line.decode("utf-8", "ignore")


def prose(line):
    """A line of wiki source as text; empty for tables, headings and lists."""
    if "।" not in line or line[0] in "|{}!*#=:;":
        return ""
    if line[0] == "<" and not line.startswith("<text"):
        return ""
    line = TEMPLATE.sub("", MARKUP.sub(" ", html.unescape(line)))
    return LINK.sub(r"\1", line).replace("'''", "").replace("''", "")


def prepare(name, folder):
    url, limit = CORPORA[name]
    source = folder / (name + (".bz2" if name == "wiki" else ".gz"))
    target = folder / f"{name}.txt"
    if target.exists():
        return f"{name}: already there"
    download(url, source, limit)
    kept = 0
    partial = target.with_suffix(".part")
    with open(partial, "w", encoding="utf-8", newline="\n") as out:
        for line in lines(source):
            if name == "wiki":
                line = prose(line.strip())
            # Mostly Bangla, or not worth reading.
            if line and len(BANGLA.findall(line)) >= 0.4 * len(line):
                out.write(line.strip() + "\n")
                kept += 1
    partial.rename(target)
    return f"{name}: {kept} lines"


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    download(PAIRS, folder / "ben.zip")
    with zipfile.ZipFile(folder / "ben.zip") as z:
        for part in ("train", "valid", "test"):
            z.extract(f"ben_{part}.json", folder / "aks")
    with ProcessPoolExecutor() as pool:
        for report in pool.map(prepare, CORPORA, [folder] * len(CORPORA)):
            print(report)


if __name__ == "__main__":
    main()
