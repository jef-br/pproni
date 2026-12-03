"""Headcut proof script (#34, T34.1).
Usage: python -I headcut_proof.py <output folder> <csv path>

MUST NEVER CHANGE between the three independent proof runs. Same script, same bytes.

Reads a Pproni output folder and its subfolders. One CSV row per exported image
(`<stem>--EIX=<trbl>[--BGC=..][--FGC=..].jpg`), sorted by file. Skips `<stem>_segmask.jpg`,
the trace pictures `<stem>  -  NN.jpg` and the logs.

Columns:
  file   the source stem (output name up to `--EIX=`); subfolder files get the relative
         path with forward slashes, e.g. `sub/123`.
  EIX    the four-character edge code from the debug-tag name.
  route  the bracket text of the column-0 line starting `90 [` in `<stem>  -  log.txt`,
         e.g. `R1 - CenterAndStretch`; empty if there is no log or no such line.
  cut    `yes` if the export carries the mark, else `no`.
  ma     the mark's value exactly as written (text after `ma:`); empty when none.

The mark: a JPEG comment segment (FF FE, 2-byte big-endian length counting itself, then
`ma:<v>`) right after SOI. Segments are read in order from SOI up to SOS (FF DA); the first
COM segment whose text starts with `ma:` counts.
"""
import csv, os, re, sys

out_dir, csv_path = sys.argv[1], sys.argv[2]
name_re = re.compile(r"^(?P<stem>.*?)--EIX=(?P<eix>[0-9_]{4})(--BGC=[^-]*)?(--FGC=[^-]*)?\.jpg$")
route_re = re.compile(r"^90 \[(?P<route>[^\]]*)\]")


def read_mark(path):
    """Return the text after `ma:` of the first matching COM segment, or None."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:2] != b"\xff\xd8":
        return None
    i, n = 2, len(data)
    while i + 4 <= n:
        if data[i] != 0xFF:
            return None  # not at a marker: stop
        mk = data[i + 1]
        if mk == 0xFF:  # fill byte
            i += 1
            continue
        if mk == 0xDA:  # SOS: stop
            return None
        if mk == 0x01 or 0xD0 <= mk <= 0xD9:  # standalone markers, no length
            i += 2
            continue
        ln = (data[i + 2] << 8) | data[i + 3]
        if ln < 2:
            return None
        if mk == 0xFE:
            text = data[i + 4:i + 2 + ln]
            if text.startswith(b"ma:"):
                return text[3:].decode("utf-8", errors="replace")
        i += 2 + ln
    return None


rows = []
for root, dirs, files in os.walk(out_dir):
    rel = os.path.relpath(root, out_dir).replace("\\", "/")
    prefix = "" if rel == "." else rel + "/"
    for name in files:
        m = name_re.match(name)
        if not m:
            continue
        stem, eix = m["stem"], m["eix"]
        route = ""
        log = os.path.join(root, f"{stem}  -  log.txt")
        if os.path.isfile(log):
            with open(log, encoding="utf-8", errors="replace") as f:
                for line in f:
                    r = route_re.match(line)
                    if r:
                        route = r["route"]
                        break
        ma = read_mark(os.path.join(root, name))
        rows.append((prefix + stem, eix, route, "no" if ma is None else "yes", "" if ma is None else ma))

rows.sort(key=lambda r: r[0])
with open(csv_path, "w", newline="", encoding="utf-8") as f:
    wr = csv.writer(f)
    wr.writerow(["file", "EIX", "route", "cut", "ma"])
    wr.writerows(rows)
print(len(rows), "rows ->", csv_path)
