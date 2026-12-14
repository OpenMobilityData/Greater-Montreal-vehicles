#!/usr/bin/env python
"""prep_values.py: the app's values, static/data/values.json.

Every number and every status string is copied from a table or from the method page of the public repository
OpenMobilityData/Quebec-vehicle-registrations (argument --qvr: the folder of a clone of it). Nothing is computed:
no sum, no rate, no rounding. A cell that is empty in a table is null here; a cell written as a whole number
stays a whole number; any other number is the table's decimal number.

    python prep/prep_values.py --qvr PATH/TO/Quebec-vehicle-registrations

The last key of the file, « fr », gives the French of the texts that the app shows (the names of the territories,
what is counted, the statuses, the status lines, the names and lines of the fuel classes, the model's fixed line,
the five texts of the scenario of vehicles added, the notes on the rates, the sentence on the paths): the English
text → its French, copied from the public table prep/sources/texts_fr.csv. Nothing else in the file depends on it.

One table is not in that repository but in this one: prep/sources/additions_scenario_2026_2066.csv (a scenario of
vehicles added after 2025, shown on the chart of the model only). It is copied the same way, cell by cell, under
model_after_2025.additions_scenario (--scenario for another copy of it).

The structure of the file written is described in prep/FORMAT.md. Signed « OpenMobilityData MTL ».
"""
import argparse
import json
import re
import sys
from pathlib import Path

import pandas as pd

import textslib

HERE = Path(__file__).resolve().parent
REPO = HERE.parent

VIDEO = "video-cars-in-greater-montreal-1899-2025"
F_REGION = f"{VIDEO}/region_values_by_year_1899-2025.csv"
F_RING = f"{VIDEO}/ring_values_by_year_1899-2025.csv"
F_WORDING = f"{VIDEO}/tables/video/status_wording_by_year.csv"
F_FUEL_MUNI = f"{VIDEO}/tables/fuel/fuel_class_by_municipality_2011_2025.csv"
F_FUEL_PART = f"{VIDEO}/tables/fuel/fuel_class_totals_by_part.csv"
F_EXITS = f"{VIDEO}/tables/age40/exits_by_year.csv"
F_METHOD = f"{VIDEO}/README.md"
F_MUNI = "derived/tables/vehicles_by_municipality.csv"
F_PER_ISLAND = "derived/tables/history_island_per_1000.csv"
F_PER_ISLAND_14 = "derived/tables/history_island_per_1000_aged_14_and_over.csv"
F_PER_MUNI = "derived/tables/history_municipality_per_1000.csv"
F_PER_CENSUS = "derived/tables/vehicles_per_1000_residents.csv"
F_HISTORY = "history/README.md"

# The names of the territories: they are never mixed without their names.
TERRITORIES = {
    "island": "the island of Montréal",
    "laval": "Laval",
    "ring": "the ring",
    "all82": "the 82 together",
}
MUNICIPALITY_OF_MONTREAL = "the municipality of Montréal"
CLASS_ORDER = ["other", "hybrid", "bev"]       # the class codes of the fuel tables
# The scenario of vehicles added after 2025: the table (in this repository) and the five texts the app shows with it.
# In « rates_line » the app writes the three numbers of « added_each_year », as whole numbers, at {central}, {low}, {high}.
F_SCENARIO = "prep/sources/additions_scenario_2026_2066.csv"
SCENARIO_TEXTS = {
    "label": "vehicles added after 2025 and still registered (a scenario)",
    "band_label": "between the lowest and the highest year counted, 2012–2024",
    "fixed_line": "A scenario, not a forecast: vehicles added each year at the average counted in 2012–2024, "
                  "leaving at the model's rates.",
    "rates_line": "Vehicles added each year in the scenario: {central} (the average counted in 2012–2024); "
                  "band: {low} (the lowest year, 2020) to {high} (the highest year, 2015).",
    "traces_note": "Both traces follow vehicles under 40 years of age; the two traces are not added together.",
}
SCENARIO_RATES = ("central", "low", "high")
# Two short texts the app shows: each is an exact piece of a sentence of this file (asserted where it is written).
WHAT_SHORT = "registered motor vehicles of every kind"
BEFORE_2011_NOTE = "no fuel is recorded or inferred before 2011"


def num(cell):
    """A table cell as it is: empty -> None; a whole number stays whole; anything else the decimal number."""
    s = "" if cell is None else str(cell).strip()
    if s == "":
        return None
    if re.fullmatch(r"[+-]?\d+", s):
        return int(s)
    return float(s)


def text(cell):
    s = "" if cell is None else str(cell)
    return None if s == "" else s


def read(qvr, rel):
    """A table read as text, cell by cell (no type guessed, no cell changed)."""
    return pd.read_csv(qvr / rel, dtype=str, keep_default_na=False, encoding="utf-8")


def col(t, name, f=num):
    return [f(v) for v in t[name].tolist()]


def md_rows(md, heading):
    """The rows of the first table that follows a heading of the method page (cells stripped)."""
    i = md.index(heading)
    rows, started = [], False
    for line in md[i:].splitlines()[1:]:
        if line.startswith("|"):
            started = True
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if not all(re.fullmatch(r":?-+:?", c) for c in cells):
                rows.append(cells)
        elif started:
            break
    return rows[0], rows[1:]


def one_line(s):
    return re.sub(r"\s+", " ", s).strip()


def by_year(qvr):
    r, g, w = read(qvr, F_REGION), read(qvr, F_RING), read(qvr, F_WORDING)
    years = col(r, "year")
    assert years == list(range(1899, 2026)), "the region table does not run from 1899 to 2025"
    assert col(g, "year") == years and col(w, "year") == years, "the three tables by year do not hold the same years"
    out = {"what": "registered motor vehicles of every kind at the end of the year, as shown in the video "
                   "« Cars in Greater Montréal, 1899–2025 » (the method page defines every status)",
           "what_short": WHAT_SHORT,
           "method_page": F_METHOD,
           "years": years}
    assert out["what_short"] in out["what"], "what_short is not a piece of what"
    for key, vcol, scol in (("island", "island", "island_status"), ("laval", "laval", "laval_status"),
                            ("ring", "ring", "ring_status"), ("all82", "total", "status_shown")):
        out[key] = {"territory": TERRITORIES[key], "values": col(r, vcol), "status": col(r, scol, text),
                    "source": f"{F_REGION}: columns {vcol}, {scol}"}
    out["ring_share_pct"] = {"what": "the ring's value as a percentage of the value of the 82 together, as the table gives it",
                             "values": col(r, "ring_share_pct"), "source": f"{F_REGION}: column ring_share_pct"}
    out["status_wording"] = {"territory": TERRITORIES["all82"],
                             "wording": col(w, "wording", text), "islands_and_rest": col(w, "islands_and_rest", text),
                             "strip_line": col(w, "strip_line", text),
                             "source": f"{F_WORDING}: columns wording, islands_and_rest, strip_line"}
    out["ring_rule"] = {"territory": TERRITORIES["ring"],
                        "ring_value": col(g, "ring_value"), "ring_status": col(g, "ring_status", text),
                        "rule": col(g, "rule", text), "upper_end": col(g, "upper_end"),
                        "sensitivity_towns_direct": col(g, "sensitivity_towns_direct"), "note": col(g, "note", text),
                        "source": f"{F_RING}: columns ring_value, ring_status, rule, upper_end, sensitivity_towns_direct, note"}
    return out


def municipalities(fuel):
    m = fuel.drop_duplicates("muni_code")[["muni_code", "muni_name", "part", "region"]]
    assert len(m) == 82, f"{len(m)} municipalities in the fuel table, not 82"
    n = m.part.value_counts().to_dict()
    assert n == {"ring": 65, "island": 16, "laval": 1}, n
    # one name, one part and one region for each code, in every row of the table
    assert len(fuel.drop_duplicates(["muni_code", "muni_name", "part", "region"])) == 82
    lst = [{"code": r.muni_code, "name": r.muni_name, "part": r.part, "region": r.region} for r in m.itertuples()]
    return {"what": "the 82 municipalities of the Communauté métropolitaine de Montréal; part: island (16), laval (1), "
                    "ring (65); region: the SAAQ's administrative region, as the table writes it",
            "list": lst,
            "source": f"{F_FUEL_MUNI}: columns muni_code, muni_name, part, region (its 82 distinct municipalities, in the table's order)"}


def by_municipality(qvr, codes):
    v = read(qvr, F_MUNI)
    v = v[v.muni_code.isin(codes)]
    years = sorted({int(y) for y in v.year})
    assert years == list(range(years[0], years[-1] + 1))
    cell = {(r.muni_code, int(r.year)): r.n for r in v.itertuples()}
    assert len(cell) == len(v), "a municipality has two rows for one year"
    values = {c: [num(cell.get((c, y))) for y in years] for c in codes}
    no_row = {c: [y for y in years if (c, y) not in cell] for c in codes}
    return {"what": "all vehicles by municipality at the end of the year: the rows of the 82 municipalities; "
                    "null where the table has no row for the municipality that year",
            "years": years, "values": values,
            "no_row": {c: ys for c, ys in no_row.items() if ys},
            "source": f"{F_MUNI}: column n (rows whose muni_code is one of the 82)"}


def fuel_block(qvr, fuel, md):
    # the three classes: legend names and colours from the table of section 4.1 of the method page
    head, rows = md_rows(md, "### 4.1 The three classes")
    assert head[:2] == ["Class (legend)", "Colour"], head
    classes = {}
    for cells in rows:
        label = re.fullmatch(r"\*\*(.+)\*\*", cells[0]).group(1)
        colour = re.search(r"`(#[0-9a-fA-F]{6})`", cells[1]).group(1)
        code = "bev" if label.startswith("battery-electric") else "hybrid" if label.startswith("hybrid") else "other"
        assert code not in classes
        classes[code] = {"legend": label, "colour": colour}
    assert sorted(classes) == sorted(CLASS_ORDER), classes
    # the status of each period: the table of section 4.2 of the method page
    head, rows = md_rows(md, "### 4.2 What the files give on fuel, year by year")
    assert head == ["Years", "What gives each municipality's counts by class", "Line on the frame"], head
    periods = []
    for cells in rows:
        ys = [int(x) for x in re.split(r"[–-]", cells[0])]
        line = re.fullmatch(r"«\s*(.+?)\s*»", cells[2]).group(1)
        periods.append({"years": cells[0], "from": ys[0], "to": ys[-1],
                        "what_gives_the_counts": cells[1].replace("**", ""), "line_on_the_frame": line})

    years = sorted({int(y) for y in fuel.year})
    assert years == list(range(2011, 2026)), years
    assert sorted(set(fuel.cls)) == sorted(CLASS_ORDER)
    st = fuel.drop_duplicates(["year", "status"])
    assert len(st) == len(years), "a year has more than one status in the fuel table"
    status = {int(r.year): r.status for r in st.itertuples()}
    for p in periods:           # one status code a period, and no code shared by two periods
        codes_p = {status[y] for y in range(p["from"], p["to"] + 1)}
        assert len(codes_p) == 1, (p["years"], codes_p)
        p["status_in_table"] = codes_p.pop()
    assert len({p["status_in_table"] for p in periods}) == len(periods)
    assert sorted(y for p in periods for y in range(p["from"], p["to"] + 1)) == years

    codes = list(dict.fromkeys(fuel.muni_code))
    cell = {(r.muni_code, int(r.year), r.cls): (r.vehicles, r.share, r.adj_factor) for r in fuel.itertuples()}
    assert len(cell) == len(fuel) == len(codes) * len(years) * 3
    by_muni = {}
    for c in codes:
        by_muni[c] = {k: {cls: [num(cell[(c, y, cls)][i]) for y in years] for cls in CLASS_ORDER}
                      for i, k in enumerate(("vehicles", "share", "adj_factor"))}
    fp = read(qvr, F_FUEL_PART)
    assert sorted({int(y) for y in fp.year}) == years
    pcell = {(r.part, int(r.year), r.cls): (r.vehicles, r.share) for r in fp.itertuples()}
    assert len(pcell) == len(fp) == 4 * len(years) * 3 and sorted(set(fp.part)) == sorted(TERRITORIES)
    by_part = {}
    for part in TERRITORIES:
        by_part[part] = {"territory": TERRITORIES[part],
                         **{k: {cls: [num(pcell[(part, y, cls)][i]) for y in years] for cls in CLASS_ORDER}
                            for i, k in enumerate(("vehicles", "share"))}}
    what = ("vehicles by fuel class at the end of the year, 2011–2025: expected counts (decimal numbers) and "
            "shares, with the status of each year; no fuel is recorded or inferred before 2011")
    assert BEFORE_2011_NOTE in what, "before_2011_note is not a piece of what"
    return {"what": what,
            "before_2011_note": BEFORE_2011_NOTE,
            "method_page": f"{F_METHOD}, section 4",
            "class_order": CLASS_ORDER, "classes": classes,
            "classes_source": f"{F_METHOD}: table of section 4.1 (columns « Class (legend) », « Colour »)",
            "years": years,
            "status": [status[y] for y in years],
            "status_source": f"{F_FUEL_MUNI}: column status (one value a year)",
            "periods": periods,
            "periods_source": f"{F_METHOD}: table of section 4.2 (its three columns); status_in_table: {F_FUEL_MUNI}, column status",
            "by_municipality": by_muni,
            "by_municipality_source": f"{F_FUEL_MUNI}: columns vehicles, share, adj_factor (by muni_code, year, cls)",
            "by_part": by_part,
            "by_part_source": f"{F_FUEL_PART}: columns vehicles, share (by part, year, cls)"}


def scenario_block(path):
    """The scenario of vehicles added after 2025: the table of this repository, cell by cell. Nothing is computed."""
    t = pd.read_csv(path, dtype=str, keep_default_na=False, encoding="utf-8")
    cols = ["year_end"] + [f"added_each_year_{r}" for r in SCENARIO_RATES] + [f"added_and_still_registered_{r}" for r in SCENARIO_RATES]
    assert list(t.columns) == cols, f"{path.name}: the columns are {cols}"
    years = col(t, "year_end")
    assert years == list(range(2026, 2067)), "the scenario's table does not run from the end of 2026 to the end of 2066"
    each = {}
    for r in SCENARIO_RATES:        # one number added each year, the same in every row
        cells = set(t[f"added_each_year_{r}"])
        assert len(cells) == 1, f"added_each_year_{r} is not one number in every row"
        each[r] = num(cells.pop())
    return {"what": "a scenario, not a forecast, shown on the chart of the model only and never on the map: a constant number of "
                    "vehicles added in each year from 2026 to 2066 (central: the mean of the net additions counted by model-year "
                    "cohort in the SAAQ's year-end files of 2012–2024 for the 82 municipalities; low and high: the lowest and "
                    "the highest of those years, 2020 and 2015), each leaving at the model's pooled departure rates of its "
                    "vehicle group and age and at the latest at 40 years of age; added_and_still_registered: those vehicles "
                    "still registered at the end of each year (expected numbers, decimal). It is never added to "
                    "dots_in_the_picture: the file holds no sum of the two",
            **SCENARIO_TEXTS,
            "years": years,
            "added_each_year": each,
            "added_and_still_registered": {r: col(t, f"added_and_still_registered_{r}") for r in SCENARIO_RATES},
            "table": f"{F_SCENARIO} (in the app's own repository): columns {', '.join(cols[1:])}"}


def model_block(qvr, md, scenario):
    m = re.search(r"a fixed line reads: «(.+?)»", md, flags=re.S)
    fixed_line = one_line(m.group(1))
    e = read(qvr, F_EXITS)
    ye = col(e, "year")
    assert ye == list(range(2025, 2067))
    e_cols = [c for c in e.columns if c != "year"]
    return {"what": "the part after 2025 of the video: a model of the vehicles registered in the 82 municipalities at the "
                    "end of 2025, in which no vehicle is added and each vehicle leaves the picture when the model retires it "
                    "or at 40 years of age; kept apart from the values of 1899–2025",
            "territory": TERRITORIES["all82"],
            "fixed_line": fixed_line,
            "fixed_line_source": f"{F_METHOD}: section 7 (« On every frame of this part a fixed line reads »)",
            "method_page": f"{F_METHOD}, sections 7 and 10",
            "dots_in_the_picture": {"years": ye, **{c: col(e, c) for c in e_cols},
                                    "source": f"{F_EXITS}: columns {', '.join(e_cols)}"},
            # the last key of the block, so that nothing before it moves
            "additions_scenario": scenario_block(scenario)}


def per_1000(qvr, hist):
    sentence = "These are counts of registered vehicles over a population estimate; they are not a measure of use."
    assert sentence in one_line(hist), "the sentence on rates is no longer in history/README.md"
    out = []
    for rel, territory, residents in (
            (F_PER_ISLAND, TERRITORIES["island"], "residents of all ages, estimates of July 1"),
            (F_PER_ISLAND_14, TERRITORIES["island"], "residents aged 14 and over, estimates of July 1"),
            (F_PER_MUNI, MUNICIPALITY_OF_MONTREAL, "residents of all ages, estimates of July 1"),
            (F_PER_CENSUS, MUNICIPALITY_OF_MONTREAL, "census population of 2016 and of 2021")):
        t = read(qvr, rel)
        cols = [c for c in t.columns if c != "year"]
        out.append({"territory": territory, "residents": residents, "years": col(t, "year"),
                    "columns": {c: col(t, c) for c in cols},
                    "source": f"{rel}: columns {', '.join(cols)}"})
    return {"what": "registered vehicles per 1,000 residents, where a public table gives it; each series names its territory. "
                    "The municipality of Montréal is one of the 16 municipalities of the island of Montréal. "
                    "No public table gives a rate for Laval, for the ring or for the 82 together.",
            "note": sentence, "note_source": f"{F_HISTORY}: section « Population »",
            "series": out}


def shown_texts(doc):
    """The texts of the file that the app shows to a reader (a path, a column name or a code is not one)."""
    by, fuel, per = doc["by_year"], doc["fuel"], doc["per_1000_residents"]
    out = list(doc["territories"].values()) + [s["territory"] for s in per["series"]] + [by["what_short"]]
    for part in TERRITORIES:
        out += by[part]["status"]
    out += by["status_wording"]["wording"]
    out += [fuel["classes"][c]["legend"] for c in fuel["class_order"]] + [fuel["before_2011_note"]]
    out += [p["line_on_the_frame"] for p in fuel["periods"]] + [p["what_gives_the_counts"] for p in fuel["periods"]]
    out += [doc["model_after_2025"]["fixed_line"], per["what"], per["note"]] + [s["residents"] for s in per["series"]]
    out += [doc["source_repository"]]
    out += [doc["model_after_2025"]["additions_scenario"][k] for k in SCENARIO_TEXTS]
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--qvr", required=True, type=Path, help="a clone of the public repository Quebec-vehicle-registrations")
    ap.add_argument("--out", type=Path, default=REPO / "static" / "data" / "values.json")
    ap.add_argument("--scenario", type=Path, default=REPO / F_SCENARIO,
                    help="the table of the scenario of vehicles added after 2025 (by default this repository's own)")
    a = ap.parse_args()
    qvr = a.qvr.expanduser()
    md = (qvr / F_METHOD).read_text(encoding="utf-8")
    hist = (qvr / F_HISTORY).read_text(encoding="utf-8")
    fuel = read(qvr, F_FUEL_MUNI)
    munis = municipalities(fuel)
    codes = [m["code"] for m in munis["list"]]
    doc = {
        "format": "greater-montreal-vehicles/values/1",
        "signature": "OpenMobilityData MTL",
        "source_repository": "OpenMobilityData/Quebec-vehicle-registrations (public); every « source » below is a path inside it",
        "territories": TERRITORIES,
        "by_year": by_year(qvr),
        "municipalities": munis,
        "by_municipality": by_municipality(qvr, codes),
        "fuel": fuel_block(qvr, fuel, md),
        "model_after_2025": model_block(qvr, md, a.scenario),
        "per_1000_residents": per_1000(qvr, hist),
    }
    # the French of the texts the app shows: the last key, so that nothing before it moves
    doc["fr"], without = textslib.french(shown_texts(doc))
    a.out.parent.mkdir(parents=True, exist_ok=True)
    s = json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n"
    a.out.write_text(s, encoding="utf-8")
    bm = doc["by_municipality"]
    print(f"wrote {a.out.name}: {len(s.encode('utf-8')):,} bytes; by year {len(doc['by_year']['years'])} years; "
          f"by municipality {bm['years'][0]}–{bm['years'][-1]}, municipalities with no row in some year: "
          + ("; ".join(f"{c} ({len(ys)} years)" for c, ys in bm["no_row"].items()) or "none"))
    print(f"French (key « fr »): {len(doc['fr'])} texts; shown without French in the table: {without or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
