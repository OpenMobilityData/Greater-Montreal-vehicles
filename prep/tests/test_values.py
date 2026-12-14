#!/usr/bin/env python
"""T1: every value and every status of static/data/values.json equals the public table it names, cell by cell.

The public tables are read again here with the csv module, by this file's own code (prep_values.py is not
imported). A check that fails stops the program (assert). One line is printed per check, then the count.

    python prep/tests/test_values.py --qvr PATH/TO/Quebec-vehicle-registrations
"""
import argparse
import csv
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
V = "video-cars-in-greater-montreal-1899-2025"
N = {"checks": 0, "cells": 0}


def passed(what, cells):
    N["checks"] += 1
    N["cells"] += cells
    print(f"PASS  {what}: {cells:,} cells compared")


def table(qvr, rel):
    with open(qvr / rel, newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def expect_number(cell):
    """What a number cell of a table must be in the JSON file: empty -> null; whole number -> integer; else decimal."""
    if cell == "":
        return None
    if re.fullmatch(r"[+-]?[0-9]+", cell):
        return int(cell)
    return float(cell)


def expect_text(cell):
    return None if cell == "" else cell


def same(j, e, where):
    assert type(j) is type(e) and j == e, f"{where}: the file has {j!r}, the table has {e!r}"
    return 1


def compare_column(series, rows, column, where, kind=expect_number):
    assert len(series) == len(rows), f"{where}: {len(series)} values for {len(rows)} rows"
    return sum(same(j, kind(r[column]), f"{where}, row {i + 2}") for i, (j, r) in enumerate(zip(series, rows)))


def squeeze(s):
    return re.sub(r"\s+", " ", s).strip()

def french_table(path):
    """The public table of French texts, read here with the test's own code: the English text -> its French."""
    import csv as _csv
    with open(path, encoding="utf-8", newline="") as f:
        rows = list(_csv.DictReader(f))
    assert rows and list(rows[0]) == ["where", "en", "fr"]
    assert len({r["en"] for r in rows}) == len(rows), "an English text is given twice in the table"
    return {r["en"]: r["fr"] for r in rows}


def check_french(doc, shown, table, allowed_without=()):
    """Every English text shown has its French in the file's key « fr », equal to the table's; nothing else is there."""
    fr = doc["fr"]
    assert list(doc)[-1] == "fr", "« fr » is not the last key of the file"
    shown = list(dict.fromkeys(shown))
    assert all(type(k) is str and type(v) is str and v != "" for k, v in fr.items())
    without = [t for t in shown if t not in fr]
    for t in without:
        assert t in table and table[t] == "", f"a text shown has no French in the file: « {t} »"
    assert sorted(without) == sorted(allowed_without), f"texts shown without French: {without}"
    extra = [k for k in fr if k not in shown]
    assert not extra, f"« fr » holds texts the app does not show: {extra}"
    for en, french in fr.items():
        assert table.get(en) == french, f"the French of « {en} » is not the table's"
    # French punctuation as the table writes it: a space before : ; ? ! and inside guillemets (the app sets the narrow no-break space there)
    for french in fr.values():
        assert not re.search(r"\S[;?!»]|«\S|\S:(\s|$)|\d%", french), f"spacing: « {french} »"
    return len(fr), without


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--qvr", required=True, type=Path, help="a clone of the public repository Quebec-vehicle-registrations")
    ap.add_argument("--values", type=Path, default=REPO / "static" / "data" / "values.json")
    ap.add_argument("--texts-fr", type=Path, default=REPO / "prep" / "sources" / "texts_fr.csv")
    ap.add_argument("--scenario", type=Path, default=None, help="another copy of the scenario's table (by default this repository's own)")
    a = ap.parse_args()
    qvr = a.qvr.expanduser()
    doc = json.loads(a.values.read_text(encoding="utf-8"))

    # ---- (a) the values of each year, 1899-2025
    f_region = f"{V}/region_values_by_year_1899-2025.csv"
    R = table(qvr, f_region)
    by = doc["by_year"]
    assert [int(r["year"]) for r in R] == by["years"] == list(range(1899, 2026))
    n = 0
    for key, vcol, scol, name in (("island", "island", "island_status", "the island of Montréal"), ("laval", "laval", "laval_status", "Laval"),
                                  ("ring", "ring", "ring_status", "the ring"), ("all82", "total", "status_shown", "the 82 together")):
        assert by[key]["territory"] == name == doc["territories"][key]
        assert by[key]["source"] == f"{f_region}: columns {vcol}, {scol}"
        n += compare_column(by[key]["values"], R, vcol, f"by_year.{key}.values")
        n += compare_column(by[key]["status"], R, scol, f"by_year.{key}.status", expect_text)
        assert all(type(v) is int for v in by[key]["values"]) and all(s for s in by[key]["status"])
    n += compare_column(by["ring_share_pct"]["values"], R, "ring_share_pct", "by_year.ring_share_pct")
    passed(f"by year, 1899–2025: the island of Montréal, Laval, the ring and the 82 together, value and status, and the ring's share ({f_region})", n)

    assert by["what_short"] == "registered motor vehicles of every kind" and by["what_short"] in by["what"]
    assert doc["fuel"]["before_2011_note"] == "no fuel is recorded or inferred before 2011" and doc["fuel"]["before_2011_note"] in doc["fuel"]["what"]
    passed("the two short texts the app shows are exact pieces of sentences of the file: by_year.what_short in by_year.what, "
           "fuel.before_2011_note in fuel.what", 2)

    n = sum(1 for i, r in enumerate(R) if int(r["island"]) + int(r["laval"]) + int(r["ring"]) == by["all82"]["values"][i])
    assert n == 127, "in the table a total differs from the sum of its three named parts"
    passed("by year: in each year the value of the 82 together is the table's own total, and the table's total equals its three named parts", n)

    f_word = f"{V}/tables/video/status_wording_by_year.csv"
    W = table(qvr, f_word)
    assert [int(r["year"]) for r in W] == by["years"]
    n = sum(compare_column(by["status_wording"][c], W, c, f"by_year.status_wording.{c}", expect_text) for c in ("wording", "islands_and_rest", "strip_line"))
    passed(f"by year: the wording of the status line ({f_word})", n)

    f_ring = f"{V}/ring_values_by_year_1899-2025.csv"
    G = table(qvr, f_ring)
    assert [int(r["year"]) for r in G] == by["years"]
    rr = by["ring_rule"]
    n = sum(compare_column(rr[c], G, c, f"by_year.ring_rule.{c}") for c in ("ring_value", "upper_end", "sensitivity_towns_direct"))
    n += sum(compare_column(rr[c], G, c, f"by_year.ring_rule.{c}", expect_text) for c in ("ring_status", "rule", "note"))
    assert rr["ring_value"] == by["ring"]["values"] and rr["ring_status"] == by["ring"]["status"], "the two public tables differ on the ring"
    passed(f"by year: the ring's value, status, rule, upper end, sensitivity and note ({f_ring}); its value and status equal the region table's", n)

    # ---- the 82 municipalities
    f_fm = f"{V}/tables/fuel/fuel_class_by_municipality_2011_2025.csv"
    FM = table(qvr, f_fm)
    seen = {}
    for r in FM:
        seen.setdefault(r["muni_code"], (r["muni_code"], r["muni_name"], r["part"], r["region"]))
        assert seen[r["muni_code"]] == (r["muni_code"], r["muni_name"], r["part"], r["region"])
    lst = doc["municipalities"]["list"]
    assert len(lst) == len(seen) == 82
    n = 0
    for m, e in zip(lst, seen.values()):
        n += sum(same(m[k], e[i], f"municipalities.{e[0]}.{k}") for i, k in enumerate(("code", "name", "part", "region")))
    parts = [m["part"] for m in lst]
    assert (parts.count("island"), parts.count("laval"), parts.count("ring")) == (16, 1, 65)
    passed(f"the 82 municipalities: code, name, part and region; 16 on the island of Montréal, 1 Laval, 65 in the ring ({f_fm})", n)
    codes = [m["code"] for m in lst]

    # ---- (b) vehicles by municipality
    f_muni = "derived/tables/vehicles_by_municipality.csv"
    M = [r for r in table(qvr, f_muni) if r["muni_code"] in seen]
    cell = {(r["muni_code"], int(r["year"])): r["n"] for r in M}
    assert len(cell) == len(M)
    bm = doc["by_municipality"]
    assert bm["years"] == sorted({y for _, y in cell}) and sorted(bm["values"]) == sorted(codes)
    n, nulls = 0, 0
    for c in codes:
        assert len(bm["values"][c]) == len(bm["years"])
        for y, j in zip(bm["years"], bm["values"][c]):
            if (c, y) in cell:
                n += same(j, expect_number(cell[(c, y)]), f"by_municipality.{c}.{y}")
                assert type(j) is int
            else:
                assert j is None and y in bm["no_row"][c], f"by_municipality.{c}.{y}: a value where the table has no row"
                nulls += 1
    assert n == len(M) and nulls == sum(len(v) for v in bm["no_row"].values())
    passed(f"by municipality, {bm['years'][0]}–{bm['years'][-1]}: every row of the 82 in the table is in the file and equal; "
           f"{nulls} municipality-years with no row in the table are null ({f_muni})", n)

    # ---- (c) fuel
    fu = doc["fuel"]
    assert fu["years"] == list(range(2011, 2026)) and sorted(fu["class_order"]) == ["bev", "hybrid", "other"]
    fcell = {(r["muni_code"], int(r["year"]), r["cls"]): r for r in FM}
    assert len(fcell) == len(FM) == 82 * 15 * 3 and sorted(fu["by_municipality"]) == sorted(codes)
    n = 0
    for c in codes:
        for k in ("vehicles", "share", "adj_factor"):
            for cls in fu["class_order"]:
                series = fu["by_municipality"][c][k][cls]
                assert len(series) == 15
                n += sum(same(j, expect_number(fcell[(c, y, cls)][k]), f"fuel.by_municipality.{c}.{k}.{cls}.{y}") for y, j in zip(fu["years"], series))
    passed(f"fuel by municipality, 2011–2025: vehicles, share and adjustment factor of each class ({f_fm})", n)

    st = {}
    for r in FM:
        st.setdefault(int(r["year"]), set()).add(r["status"])
    assert all(len(s) == 1 for s in st.values())
    n = sum(same(j, next(iter(st[y])), f"fuel.status.{y}") for y, j in zip(fu["years"], fu["status"]))
    passed(f"fuel: the status of each year, one a year ({f_fm}, column status)", n)

    f_fp = f"{V}/tables/fuel/fuel_class_totals_by_part.csv"
    FP = table(qvr, f_fp)
    pcell = {(r["part"], int(r["year"]), r["cls"]): r for r in FP}
    assert len(pcell) == len(FP) == 4 * 15 * 3 and sorted(fu["by_part"]) == sorted(doc["territories"])
    n = 0
    for part, block in fu["by_part"].items():
        assert block["territory"] == doc["territories"][part]
        for k in ("vehicles", "share"):
            for cls in fu["class_order"]:
                n += sum(same(j, expect_number(pcell[(part, y, cls)][k]), f"fuel.by_part.{part}.{k}.{cls}.{y}") for y, j in zip(fu["years"], block[k][cls]))
    passed(f"fuel by part, 2011–2025: the island of Montréal, Laval, the ring and the 82 together, each named ({f_fp})", n)

    md = (qvr / V / "README.md").read_text(encoding="utf-8")
    lines = md.splitlines()
    s42 = md[md.index("### 4.2 "):md.index("### 4.3 ")].splitlines()      # section 4.2 of the method page
    n = 0
    for p in fu["periods"]:                 # each period is one row of the table of section 4.2, word for word
        row = [ln for ln in s42 if ln.startswith(f"| {p['years']} |")]
        assert len(row) == 1, f"fuel.periods: {p['years']} is not one row of the method page"
        cells = [c.strip() for c in row[0].strip().strip("|").split("|")]
        n += same(p["what_gives_the_counts"], cells[1].replace("**", ""), f"fuel.periods.{p['years']}.what_gives_the_counts")
        n += same("« " + p["line_on_the_frame"] + " »", cells[2], f"fuel.periods.{p['years']}.line_on_the_frame")
        assert {fu["status"][fu["years"].index(y)] for y in range(p["from"], p["to"] + 1)} == {p["status_in_table"]}
        n += 1
    assert sorted(y for p in fu["periods"] for y in range(p["from"], p["to"] + 1)) == fu["years"]
    for code, c in fu["classes"].items():   # each class is one row of the method page's table of section 4.1
        row = [ln for ln in lines if ln.startswith(f"| **{c['legend']}** |")]
        assert len(row) == 1 and f"`{c['colour']}`" in row[0].split("|")[2], f"fuel.classes.{code}"
        n += 2
    assert [fu["classes"][c]["legend"] for c in ("other", "hybrid", "bev")] == ["gasoline, diesel and other", "hybrid (incl. plug-in)", "battery-electric"]
    passed("fuel: the status of each period and the three classes' legend names and colours, word for word on the method page (sections 4.1 and 4.2)", n)

    # ---- (d) the model after 2025, kept apart: the video's series (vehicles leaving at 40 years of age), to 2066
    mo = doc["model_after_2025"]
    assert "model_after_2025" not in doc["by_year"] and max(doc["by_year"]["years"]) == 2025
    assert mo["fixed_line"] in squeeze(md) and "not a forecast" in mo["fixed_line"]
    assert sorted(mo) == sorted(["what", "territory", "fixed_line", "fixed_line_source", "method_page", "dots_in_the_picture",
                                 "additions_scenario"]), \
        "model_after_2025 holds something other than the age-40 series, the fixed line and the scenario of vehicles added"
    assert list(mo)[-1] == "additions_scenario", "the scenario is not the last key of model_after_2025"
    assert mo["territory"] == "the 82 together"
    rel = f"{V}/tables/age40/exits_by_year.csv"
    T = table(qvr, rel)
    block = mo["dots_in_the_picture"]
    assert block["source"].startswith(rel + ": columns ")
    cols = block["source"].split(": columns ")[1].split(", ")
    assert cols == [c for c in T[0] if c != "year"] and sorted(cols + ["years", "source"]) == sorted(block)
    assert block["years"] == [int(r["year"]) for r in T] == list(range(2025, 2067))
    n = 1 + sum(compare_column(block[c], T, c, f"model_after_2025.dots_in_the_picture.{c}") for c in cols)
    assert all(type(v) is int for v in block["remaining"]) and block["remaining"][-1] == 0
    passed(f"the model after 2025 (a separate key): the video's series with the 40-year rule, 2025–2066, every column of {rel}; "
           "nothing else under the key but the fixed line, which is on the method page, and the scenario of vehicles added", n)

    # ---- (d2) the scenario of vehicles added after 2025: this repository's own table, cell by cell; no sum of the two traces
    sc = mo["additions_scenario"]
    rel_s = "prep/sources/additions_scenario_2026_2066.csv"
    S = table(REPO, rel_s) if a.scenario is None else table(a.scenario.parent, a.scenario.name)
    rates = ("central", "low", "high")
    cols_s = [f"added_each_year_{r}" for r in rates] + [f"added_and_still_registered_{r}" for r in rates]
    assert list(S[0]) == ["year_end"] + cols_s
    assert sc["table"] == f"{rel_s} (in the app's own repository): columns {', '.join(cols_s)}"
    assert sorted(sc) == sorted(["what", "label", "band_label", "fixed_line", "rates_line", "traces_note", "years",
                                 "added_each_year", "added_and_still_registered", "table"])
    assert sc["years"] == [int(r["year_end"]) for r in S] == list(range(2026, 2067))
    assert list(sc["added_each_year"]) == list(rates) == list(sc["added_and_still_registered"])
    n = len(S)
    for r in rates:
        # the number added each year: one value in the file, equal to the table's cell in every row
        n += sum(same(sc["added_each_year"][r], expect_number(row[f"added_each_year_{r}"]), f"additions_scenario.added_each_year.{r}, row {i + 2}")
                 for i, row in enumerate(S))
        n += compare_column(sc["added_and_still_registered"][r], S, f"added_and_still_registered_{r}", f"additions_scenario.added_and_still_registered.{r}")
    reg = sc["added_and_still_registered"]
    assert all(lo < c < hi for lo, c, hi in zip(reg["low"], reg["central"], reg["high"])), "the central trace is not inside its band"
    assert all(x < y for r in rates for x, y in zip(reg[r], reg[r][1:])), "a trace of the scenario does not rise"
    # the five texts as approved, word for word; the three places of the numbers, each once
    assert sc["label"] == "vehicles added after 2025 and still registered (a scenario)"
    assert sc["band_label"] == "between the lowest and the highest year counted, 2012–2024"
    assert sc["fixed_line"] == ("A scenario, not a forecast: vehicles added each year at the average counted in 2012–2024, "
                                "leaving at the model's rates.")
    assert sc["rates_line"] == ("Vehicles added each year in the scenario: {central} (the average counted in 2012–2024); "
                                "band: {low} (the lowest year, 2020) to {high} (the highest year, 2015).")
    assert sc["traces_note"] == "Both traces follow vehicles under 40 years of age; the two traces are not added together."
    assert re.findall(r"\{(\w+)\}", sc["rates_line"]) == list(rates)
    # the two traces are never added: no array of numbers anywhere in the file is the sum of the 2025 vehicles remaining
    # and a trace of the scenario (as written, or rounded), and no key of the block names a sum or a total
    remaining = dict(zip(block["years"], block["remaining"]))
    sums = [[remaining[y] + x for y, x in zip(sc["years"], reg[r])] for r in rates]
    sums += [[round(x) for x in s_] for s_ in sums]
    def arrays(o):
        if isinstance(o, dict):
            for v in o.values():
                yield from arrays(v)
        elif isinstance(o, list):
            if o and all(type(x) in (int, float) for x in o):
                yield o
            else:
                for v in o:
                    yield from arrays(v)
    n_arrays = 0
    for arr in arrays(doc):
        n_arrays += 1
        for s_ in sums:
            assert not any(arr[k:k + len(s_)] == s_ for k in range(0, len(arr) - len(s_) + 1)), "an array of the file is the sum of the two traces"
    assert not any(w in k.lower() for k in sc for w in ("sum", "total", "fleet")) and "check" not in json.dumps(sc)
    passed(f"the scenario of vehicles added after 2025: the year ends, the three numbers added each year and the three traces equal "
           f"{rel_s}; the five texts as approved; no sum of the two traces in any of the file's {n_arrays} arrays of numbers", n)

    # ---- (e) per 1,000 residents
    hist = squeeze((qvr / "history" / "README.md").read_text(encoding="utf-8"))
    per = doc["per_1000_residents"]
    assert per["note"] in hist
    n = 1
    expected_territory = {"derived/tables/history_island_per_1000.csv": "the island of Montréal",
                          "derived/tables/history_island_per_1000_aged_14_and_over.csv": "the island of Montréal",
                          "derived/tables/history_municipality_per_1000.csv": "the municipality of Montréal",
                          "derived/tables/vehicles_per_1000_residents.csv": "the municipality of Montréal"}
    assert len(per["series"]) == len(expected_territory)
    for s in per["series"]:
        rel = s["source"].split(": columns ")[0]
        assert s["territory"] == expected_territory[rel], f"per_1000_residents: {rel} is given the territory {s['territory']!r}"
        T = table(qvr, rel)
        cols = s["source"].split(": columns ")[1].split(", ")
        assert cols == [c for c in T[0] if c != "year"] == list(s["columns"])
        assert s["years"] == [int(r["year"]) for r in T]
        n += sum(compare_column(s["columns"][c], T, c, f"per_1000_residents.{rel}.{c}") for c in cols)
    passed("per 1,000 residents: four public tables, every column, each with the territory it is for (the island of Montréal; the municipality of Montréal)", n)

    # ---- every source named is a file of the public repository
    def sources(o):
        if isinstance(o, dict):
            for k, v in o.items():
                if isinstance(v, str) and (k == "source" or k.endswith("_source") or k == "method_page"):
                    yield v
                else:
                    yield from sources(v)
        elif isinstance(o, list):
            for v in o:
                yield from sources(v)
    src = sorted(set(sources(doc)))
    for s in src:
        rel = re.split(r"[:,]", s)[0]
        assert (qvr / rel).is_file(), f"a source names a file that is not in the public repository: {rel}"
    passed("every « source » and « method_page » names a file that exists in the public repository", len(src))

    # ---- the French of the texts the app shows (key « fr »)
    by, fuel, per = doc["by_year"], doc["fuel"], doc["per_1000_residents"]
    shown = ([doc["territories"][k] for k in ("island", "laval", "ring", "all82")] + [s["territory"] for s in per["series"]] + [by["what_short"]]
             + [st for k in ("island", "laval", "ring", "all82") for st in by[k]["status"]] + by["status_wording"]["wording"]
             + [fuel["classes"][c]["legend"] for c in fuel["class_order"]] + [fuel["before_2011_note"]]
             + [p[k] for p in fuel["periods"] for k in ("line_on_the_frame", "what_gives_the_counts")]
             + [doc["model_after_2025"]["fixed_line"], per["what"], per["note"]] + [s["residents"] for s in per["series"]] + [doc["source_repository"]]
             + [doc["model_after_2025"]["territory"]] + [fuel["by_part"][k]["territory"] for k in fuel["by_part"]] + [by[k]["territory"] for k in ("island", "laval", "ring", "all82")]
             + [doc["model_after_2025"]["additions_scenario"][k] for k in ("label", "band_label", "fixed_line", "rates_line", "traces_note")])
    n_fr, _ = check_french(doc, shown, french_table(a.texts_fr))
    passed("French: every text the app shows (territories, what is counted, statuses, status lines, fuel classes and lines, the model's fixed line, "
           "the five texts of the scenario, the notes on the rates, the sentence on the paths) has its French in « fr », the last key, equal to prep/sources/texts_fr.csv; nothing else is there", n_fr)

    print(f"{N['checks']} checks passed, 0 failed; {N['cells']:,} cells compared in all")
    return 0


if __name__ == "__main__":
    sys.exit(main())
