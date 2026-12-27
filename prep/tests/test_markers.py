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
    ap.add_argument("--overrides", type=Path, default=REPO / "prep" / "sources" / "markers_app_overrides.csv")   # W17
    a = ap.parse_args()
    doc = json.loads(a.markers.read_text(encoding="utf-8"))
    en, fr = table(a.en), table(a.fr)
    # W17: the rows of the application's own years replace, cell by cell, the row of the same name and video year
    ov = table(a.overrides)
    assert len(ov) == 2 and sorted(o["lang"] for o in ov) == ["en", "fr"]
    for o in ov:
        tab = en if o["lang"] == "en" else fr
        hit = [i for i, r in enumerate(tab) if r["name"] == o["name"] and r["years"] == o["video_years"]]
        assert len(hit) == 1, o
        tab[hit[0]] = {k: o[k] for k in tab[hit[0]]}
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
    passed(f"years, English and French names, kind and windows equal the two tables with the application's own rows applied: {cells} cells compared")

    # W17: the Métropolitaine at 1960.0 in both languages (the video's tables keep 1959.4, and are not edited)
    met = [m for m in ms if m["en"] == "Autoroute Métropolitaine opens"]
    assert len(met) == 1 and met[0]["fr"] == "Ouverture de l'autoroute Métropolitaine"
    m = met[0]
    assert (m["years"], m["first_year"], m["start"], m["end"], m["window_years"], m["visible_years_with_fade_out"]) == ("1960", 1960, 1960.0, 1964.0, 4.0, 4.6), m
    video = [r for r in table(a.en) + table(a.fr) if r["name"] in (m["en"], m["fr"])]
    assert len(video) == 2 and all(r["years"] == "1959" and r["start"] == "1959.4" for r in video)
    # no more than three markers listed at once between 1958 and 1967, by the map's rule (start < t <= end)
    most = max(sum(1 for k in ms if k["start"] < t / 1000 <= k["end"]) for t in range(1958000, 1967001))
    assert most <= 3, most
    passed(f"the Métropolitaine: « {m['en']} » / « {m['fr']} » at {m['start']} to {m['end']} in the file (the video's two tables keep 1959.4); "
           f"at most {most} markers listed at once between 1958 and 1967 (start < t <= end, steps of 0.001 year)")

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
