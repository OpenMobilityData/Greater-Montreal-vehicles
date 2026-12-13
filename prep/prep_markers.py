#!/usr/bin/env python
"""prep_markers.py: the markers of the video « Cars in Greater Montréal, 1899–2025 », static/data/markers.json.

The 39 markers (33 historical events, 6 openings of autoroutes) with their years and the window of the timeline
in which each is shown, in English and in French. The strings are those of the video: they are copied, never
rewritten. The two tables are in prep/sources/ (copies of the video's own tables of marker windows).

    python prep/prep_markers.py

The structure of the file written is described in prep/FORMAT.md. Signed « OpenMobilityData MTL ».
"""
import argparse
import json
import re
import sys
from pathlib import Path

import pandas as pd

HERE = Path(__file__).resolve().parent
REPO = HERE.parent

# The fixed note shown with the markers, as the video's English and French strings have it.
NOTE_EN = "for orientation only"
NOTE_FR = "à titre de repères seulement"

NUMBERS = ["start", "end", "window_years", "visible_years_with_fade_out"]


def number(cell):
    s = str(cell).strip()
    return int(s) if re.fullmatch(r"[+-]?\d+", s) else float(s)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--en", type=Path, default=HERE / "sources" / "markers_windows_v6.csv")
    ap.add_argument("--fr", type=Path, default=HERE / "sources" / "markers_windows_v6_fr.csv")
    ap.add_argument("--note-en", default=NOTE_EN)
    ap.add_argument("--note-fr", default=NOTE_FR)
    ap.add_argument("--out", type=Path, default=REPO / "static" / "data" / "markers.json")
    a = ap.parse_args()
    en = pd.read_csv(a.en, dtype=str, keep_default_na=False, encoding="utf-8")
    fr = pd.read_csv(a.fr, dtype=str, keep_default_na=False, encoding="utf-8")
    assert len(en) == len(fr) == 39, (len(en), len(fr))
    # the two tables hold the same markers in the same order: only the name differs
    same = [c for c in en.columns if c != "name"]
    assert (en[same] == fr[same]).all().all(), "the English and French tables differ outside the names"
    assert set(en.new) == {"True", "False"}
    markers = []
    for e, f in zip(en.itertuples(), fr.itertuples()):
        ys = [int(x) for x in re.split(r"[–-]", e.years)]
        markers.append({"years": e.years, "first_year": ys[0], "last_year": ys[-1],
                        "kind": "autoroute" if e.new == "True" else "historical",
                        "en": e.name, "fr": f.name,
                        **{k: number(getattr(e, k)) for k in NUMBERS}})
    kinds = [m["kind"] for m in markers]
    assert kinds.count("historical") == 33 and kinds.count("autoroute") == 6, kinds
    doc = {"format": "greater-montreal-vehicles/markers/1",
           "signature": "OpenMobilityData MTL",
           "what": "the markers of the video « Cars in Greater Montréal, 1899–2025 »: historical events and openings of "
                   "autoroutes, shown « for orientation only »",
           "note": {"en": a.note_en, "fr": a.note_fr},
           "time_unit": "start and end are times on the video's time axis, in years: the year Y runs from Y.0 to Y+1.0, and Y+1.0 is the "
                        "end of the year Y (the moment of its year-end count). A marker is shown from « start » to « end » "
                        "(window_years = end − start) and, in the video, fades out after « end » "
                        "(visible_years_with_fade_out − window_years, in years)",
           "sources": {"en": "prep/sources/" + a.en.name, "fr": "prep/sources/" + a.fr.name,
                       "columns": "years, name, new (True = kind « autoroute »), " + ", ".join(NUMBERS)},
           "markers": markers}
    a.out.parent.mkdir(parents=True, exist_ok=True)
    s = json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n"
    a.out.write_text(s, encoding="utf-8")
    print(f"wrote {a.out.name}: {len(s.encode('utf-8')):,} bytes; {len(markers)} markers ({kinds.count('historical')} historical, {kinds.count('autoroute')} autoroute)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
