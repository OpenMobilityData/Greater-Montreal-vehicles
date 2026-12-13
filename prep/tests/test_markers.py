#!/usr/bin/env python
"""The markers of static/data/markers.json against the two tables of prep/sources/, cell by cell.

The tables are read with the csv module by this file's own code (prep_markers.py is not imported).

    python prep/tests/test_markers.py
"""
import argparse
import csv
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
N = {"checks": 0}


def passed(what):
    N["checks"] += 1
    print(f"PASS  {what}")


def table(path):
    with open(path, newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--markers", type=Path, default=REPO / "static" / "data" / "markers.json")
    ap.add_argument("--en", type=Path, default=REPO / "prep" / "sources" / "markers_windows_v6.csv")
    ap.add_argument("--fr", type=Path, default=REPO / "prep" / "sources" / "markers_windows_v6_fr.csv")
    a = ap.parse_args()
    doc = json.loads(a.markers.read_text(encoding="utf-8"))
    en, fr = table(a.en), table(a.fr)
    ms = doc["markers"]
    assert len(ms) == len(en) == len(fr) == 39
    passed("39 markers in the file and in each of the two tables")

    cells = 0
    for m, e, f in zip(ms, en, fr):
        assert m["years"] == e["years"] == f["years"], m
        assert m["en"] == e["name"] and m["fr"] == f["name"], m
        assert m["kind"] == ("autoroute" if e["new"] == "True" else "historical") and e["new"] == f["new"], m
        for k in ("start", "end", "window_years", "visible_years_with_fade_out"):
            assert m[k] == float(e[k]) == float(f[k]), (m, k)
        cells += 2 * 7
    passed(f"years, English and French names, kind and windows equal the two tables: {cells} cells compared")

    kinds = [m["kind"] for m in ms]
    assert kinds.count("historical") == 33 and kinds.count("autoroute") == 6
    passed("33 historical markers and 6 autoroute markers")

    for m in ms:
        ys = m["years"].replace("-", "–").split("–")
        assert m["first_year"] == int(ys[0]) and m["last_year"] == int(ys[-1]) and m["first_year"] <= m["last_year"]
        assert m["first_year"] <= m["start"] < m["first_year"] + 1 and m["end"] > m["start"]
        assert abs(m["window_years"] - (m["end"] - m["start"])) < 1e-6
    passed("each marker starts in its first year; its window is end − start")

    assert doc["note"] == {"en": "for orientation only", "fr": "à titre de repères seulement"}
    passed("the fixed note in English and in French")

    print(f"{N['checks']} checks passed, 0 failed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
