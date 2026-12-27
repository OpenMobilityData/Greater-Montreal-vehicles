#!/usr/bin/env python
"""T4: the autoroute pieces of static/data/highways.json and the public table prep/sources/highway_sections_public.csv.

From the file alone, with the public table as the reference for each row: no piece is given a year other than its
row's; every text and the flag equal the table; the statuses are the five known; the length of the network at the
end of seven years and in all is within 1 % of the check values; every line decodes; and no working code or working
word is public: no text of the file or of the table holds a code of the form « one of the letters P, R, D, H and
one or two digits, standing alone », nor one of four working words.

    python prep/tests/test_highways.py
"""
import argparse
import csv
import json
import math
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
# the network's length inside the 82 municipalities at the end of each year, km (the check values of the table's own report)
CHECK_KM = {1960: 51, 1970: 328, 1980: 500, 1990: 508, 2000: 552, 2010: 563, 2025: 601}
TOTAL_KM = 600.5
# a working code: one of the letters P, R, D, H followed by one or two digits, standing alone
CODE = re.compile(r"\b[PRDH]\d{1,2}\b(?!\d)")
# four working words that must not be public: « reader »; « protocol »; « nan » as a whole word; the word « viewer »
# followed by the abbreviation « p. »
WORKING_WORDS = re.compile(r"reader|protocol|\bnan\b|viewer\s+p\.", flags=re.I)
# the five statuses of the table, and three wordings of the public table (column, text, rows)
STATUSES = ["Répertoire, read on the page", "press of the day, read on the page",
            "announced in the press of the day; the opening not checked", "provisional, press check pending",
            "year of the adjoining section"]
PUBLIC_WORDINGS = [("year_source", "Le Jour, 1974-05-24, page 1 in BAnQ's viewer", 1),
                   ("osm_ref_note", "trunk-tagged way of the Ville-Marie in the extract, added on December 12, 2026", 6),
                   ("osm_ref_note", "OSM way without ref or name, assigned to 40 by the tagged ways it joins", 1)]
PIECE_ID = re.compile(r"\bP\d{3}\b")
# W17 (December 27, 2026): the pieces per status, since the Métropolitaine is drawn from 1960 in the application (region
# protocol section 56; P007 moved from the Répertoire to the press of the day)
STATUS_COUNTS = {"Répertoire, read on the page": 74, "press of the day, read on the page": 15,
                 "announced in the press of the day; the opening not checked": 1, "provisional, press check pending": 1,
                 "year of the adjoining section": 7}
# W17: the Métropolitaine, the application's own year (the videos keep 1959), and the network at the end of 1959
METROPOLITAINE = ["P005", "P006", "P007", "P008"]
P007_SOURCE = "La Presse, 1960-01-25, p. 3"
KM_END_1959 = 40.24
N = {"checks": 0}


def passed(what):
    N["checks"] += 1
    print(f"PASS  {what}")


def decode(flat):
    """[x0, y0, dx1, dy1, ...] -> [(x0, y0), (x1, y1), ...]"""
    assert len(flat) >= 4 and len(flat) % 2 == 0 and all(type(v) is int for v in flat)
    pts, x, y = [], 0, 0
    for i in range(0, len(flat), 2):
        x, y = x + flat[i], y + flat[i + 1]
        pts.append((x, y))
    return pts


def strings(o, path=""):
    """Every string of a JSON value, with where it is (keys are texts too)."""
    if isinstance(o, str):
        yield path, o
    elif isinstance(o, dict):
        for k, v in o.items():
            yield path + "/(key)", k
            yield from strings(v, f"{path}/{k}")
    elif isinstance(o, list):
        for i, v in enumerate(o):
            yield from strings(v, f"{path}[{i}]")


def no_code(texts, section_ids, where):
    """No text holds a working code or a working word. Piece ids (the letter P and three digits) and the
    table's section ids are ids, not codes: they are counted, taken out of the text, and what is left is searched."""
    ids_by_length = sorted(section_ids, key=len, reverse=True)
    id_pattern = re.compile(r"(?<![\w-])(?:" + "|".join(re.escape(s) for s in ids_by_length) + r")(?![\w-])")
    n_piece = n_section = n_prdh = 0
    for place, s in texts:
        m = WORKING_WORDS.search(s)
        assert m is None, f"{where}, {place}: « {m.group(0) if m else ''} » in: {s}"
        found = id_pattern.findall(s)
        n_section += len(found)
        n_prdh += sum(1 for f in found if f[0] in "PRDH")
        n_piece += len(PIECE_ID.findall(s))
        rest = PIECE_ID.sub(" ", id_pattern.sub(" ", s))
        m = CODE.search(rest)
        assert m is None, f"{where}, {place}: the code « {m.group(0)} » in: {s}"
        assert CODE.search(s) is None, f"{where}, {place}: an id reads as a code in: {s}"
    return n_piece, n_section, n_prdh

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
    ap.add_argument("--highways", type=Path, default=REPO / "static" / "data" / "highways.json")
    ap.add_argument("--table", type=Path, default=REPO / "prep" / "sources" / "highway_sections_public.csv")
    ap.add_argument("--texts-fr", type=Path, default=REPO / "prep" / "sources" / "texts_fr.csv")
    a = ap.parse_args()
    doc = json.loads(a.highways.read_text(encoding="utf-8"))
    with open(a.table, newline="", encoding="utf-8") as f:
        table = list(csv.DictReader(f))
    rows = {r["piece_id"]: r for r in table}
    pieces = doc["pieces"]
    assert doc["sources"]["table"] == "prep/sources/" + a.table.name

    ids = [p["piece_id"] for p in pieces]
    assert len(pieces) == 98 and len(set(ids)) == 98 and set(ids) == set(rows) and len(table) == 98
    assert all(re.fullmatch(r"P\d{3}", i) for i in ids)
    passed("98 pieces, each once, the same pieces as the public table's 98 rows")

    for p in pieces:
        r = rows[p["piece_id"]]
        assert type(p["year"]) is int and p["year"] == int(r["year"]), f"{p['piece_id']}: year {p['year']}, the table has {r['year']}"
    passed("no piece is given a year other than its row's: 98 years compared")

    cells = 0
    for p in pieces:
        r = rows[p["piece_id"]]
        assert ";".join(p["autoroutes"]) == r["autoroutes"] and p["autoroutes"]
        assert " | ".join(p["section_ids"]) == r["section_ids"]
        assert " || ".join(p["sections"]) == r["sections"]
        assert p["year_source"] == r["year_source"] and p["status"] == r["status"] and p["status"] and p["year_source"]
        assert p["length_km"] == float(r["length_km"])
        cells += 6
    passed(f"autoroutes, section ids, section names, year source, status and length equal the public table: {cells} cells compared")

    n_flag = 0
    for p in pieces:
        r = rows[p["piece_id"]]
        if r["flag"] == "":
            assert "flag" not in p, f"{p['piece_id']}: a flag where the table has none"
        else:
            assert p.get("flag") == r["flag"], f"{p['piece_id']}: flag differs from the table"
            n_flag += 1
    kinds = sorted({r["flag"] for r in table if r["flag"]})
    passed(f"flag: 98 cells compared; {n_flag} pieces have one, word for word the table's; {98 - n_flag} have none in the table and none in the file; "
           f"{len(kinds)} distinct flags")

    # ---- no working code is public
    section_ids = sorted({s for r in table for s in r["section_ids"].split(" | ") if s})
    json_texts = list(strings(doc))
    n_piece, n_section, n_prdh = no_code(json_texts, section_ids, "highways.json")
    passed(f"highways.json: no reader's code (P, R, D or H and one or two digits), no « reader », no « protocol », no « nan » as a whole word "
           f"and no « viewer » followed by « p. » in its {len(json_texts):,} strings "
           f"(keys included); set apart as ids, not codes: {n_piece} piece ids of the form P001–P098 and {n_section} section ids, "
           f"{n_prdh} of them beginning with P, R, D or H")
    text_columns = [c for c in table[0] if c not in ("year", "year_repertoire", "length_km")]
    table_texts = [(f"{r['piece_id']}.{c}", r[c]) for r in table for c in text_columns] + [("header", c) for c in table[0]]
    n_piece, n_section, n_prdh = no_code(table_texts, section_ids, a.table.name)
    r_ids = sorted(s for s in section_ids if s[0] in "PRDH")
    passed(f"{a.table.name}: no reader's code, no « reader », no « protocol », no « nan » as a whole word and no « viewer » followed by "
           f"« p. » in its "
           f"{len(table_texts):,} text cells ({len(text_columns)} text columns "
           f"x 98 rows, and the header); set apart as ids: {n_piece} piece ids and {n_section} section ids ({len(section_ids)} distinct; "
           f"those beginning with P, R, D or H: {', '.join(r_ids)}, found {n_prdh} times)")
    for probe, want in (("Some paper, 1900-01-01, p. 2 (P7, R9)", True), ("as H2 wrote", True), ("see D8", True),
                        ("year of the adjoining piece P083", False), ("[R132-4] Route 132; RIV-20; A30-7; p. D 7", False)):
        assert bool(CODE.search(probe)) is want, probe
    for probe, want in (("an e-reader", True), ("see the protocol", True), ("the name nan here", True), ("viewer" + " p. 3", True),
                        ("Répertoire, read on the page", False), ("Montréal-Nantes; financial; page 1 in BAnQ's viewer", False)):
        assert bool(WORKING_WORDS.search(probe)) is want, probe
    passed("the check itself, on invented samples: it finds the codes « P7 », « R9 », « H2 » and « D8 » and each of the four working words, "
           "and finds nothing in « P083 », « R132-4 », « RIV-20 », « A30-7 », « p. D 7 », « read on the page », « Nantes », « financial », "
           "« page 1 in BAnQ's viewer »")

    counts = {}
    for r in table:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    assert set(counts) <= set(STATUSES), f"a status that is not one of the five: {sorted(set(counts) - set(STATUSES))}"
    assert {p["status"] for p in pieces} == set(counts)
    assert counts == STATUS_COUNTS, f"pieces per status: {counts}, expected {STATUS_COUNTS}"   # W17
    passed(f"status: {len(counts)} distinct in the table and in the file, each one of the five known: "
           + "; ".join(f"« {k} » {counts[k]}" for k in STATUSES if k in counts))
    for col, text, n in PUBLIC_WORDINGS:
        got = sum(1 for r in table if r[col] == text)
        assert got == n, f"{col}: « {text} » on {got} rows, expected {n}"
    assert sum(1 for p in pieces if p["year_source"] == PUBLIC_WORDINGS[0][1]) == 1
    passed("three public wordings are in the table: " + "; ".join(f"{c} « {t} » on {n} row{'s' if n > 1 else ''}" for c, t, n in PUBLIC_WORDINGS)
           + "; the first is in highways.json too")

    for y, check in CHECK_KM.items():
        km = sum(p["length_km"] for p in pieces if p["year"] <= y)
        assert abs(km - check) <= 0.01 * check, f"end of {y}: {km:.2f} km, check value {check} km"
        passed(f"network at the end of {y}: {km:.2f} km, within 1 % of the check value {check} km ({100 * (km - check) / check:+.2f} %)")
    # W17: the Métropolitaine from 1960 in the application (the videos keep 1959); P002 (the Laurentides junction) stays 1958
    by_id = {p["piece_id"]: p for p in pieces}
    assert all(by_id[i]["year"] == 1960 for i in METROPOLITAINE), [(i, by_id[i]["year"]) for i in METROPOLITAINE]
    assert by_id["P002"]["year"] == 1958
    p7 = by_id["P007"]
    assert p7["year_source"].startswith(P007_SOURCE + ": « Le boulevard Métropolitain") and p7["status"] == "press of the day, read on the page"
    assert all(by_id[i]["status"] == "Répertoire, read on the page" for i in ("P005", "P006", "P008"))
    assert all("the videos draw this piece from 1959" in rows[i]["conflict_note"] for i in METROPOLITAINE)
    km59 = sum(p["length_km"] for p in pieces if p["year"] <= 1959)
    assert abs(km59 - KM_END_1959) < 0.005, km59
    passed(f"the Métropolitaine: {', '.join(METROPOLITAINE)} drawn from 1960 (the videos: 1959, as each row's note says), P002 from 1958; "
           f"P007's source begins « {P007_SOURCE} » with the status « press of the day, read on the page »; network at the end of 1959 "
           f"{km59:.2f} km")
    km = sum(p["length_km"] for p in pieces)
    assert abs(km - TOTAL_KM) <= 0.01 * TOTAL_KM
    passed(f"total: {km:.2f} km, within 1 % of the check value {TOTAL_KM} km ({100 * (km - TOTAL_KM) / TOTAL_KM:+.2f} %)")

    assert doc["crs"] == "EPSG:32188" and doc["simplification"]["tolerance_m"] == 3.0
    x0, y0, x1, y1 = doc["bounds"]
    n_lines = n_pts = 0
    drawn_km = 0.0
    worst = (0.0, "")
    for p in pieces:
        assert p["lines"], f"{p['piece_id']}: no line"
        piece_km = 0.0
        for flat in p["lines"]:
            pts = decode(flat)
            assert all(x0 <= x <= x1 and y0 <= y <= y1 for x, y in pts), f"{p['piece_id']}: a point outside the bounds"
            assert all(pts[i] != pts[i + 1] for i in range(len(pts) - 1)), f"{p['piece_id']}: a repeated point"
            piece_km += sum(math.dist(pts[i], pts[i + 1]) for i in range(len(pts) - 1)) / 1000
            n_lines += 1
            n_pts += len(pts)
        drawn_km += piece_km
        # a divided road is drawn as two carriageways and counted once: the lines drawn are 1 to about 2.5 times the table's length
        ratio = piece_km / p["length_km"]
        assert 0.9 <= ratio <= 2.6, f"{p['piece_id']}: lines {piece_km:.2f} km for a length of {p['length_km']} km"
        if ratio > worst[0]:
            worst = (ratio, p["piece_id"])
    passed(f"every line decodes: {n_lines} lines, {n_pts:,} points, all inside the file's bounds, none repeated; lines drawn {drawn_km:.1f} km "
           f"for {km:.2f} km of network (two carriageways drawn where the road is divided; largest ratio {worst[0]:.2f}, {worst[1]})")

    # ---- the French of the statuses, of the sources of the years, of the notes on realignment and of the names of the
    # sections that are not the Répertoire's (W16: the Répertoire's sections, ids « A », route, « - », number, are in French)
    own_sections = [s for p in pieces for i, s in zip(p["section_ids"], p["sections"]) if not re.fullmatch(r"A\d+-\d+", i)]
    assert all(s.startswith(f"[{i}] ") for p in pieces for i, s in zip(p["section_ids"], p["sections"]))
    assert len(set(own_sections)) == 12, f"names of sections that are not the Répertoire's: {len(set(own_sections))}, expected 12"
    shown = [p["status"] for p in pieces] + [p["flag"] for p in pieces if "flag" in p] + [p["year_source"] for p in pieces] + own_sections
    ft = french_table(a.texts_fr)
    known_without = [en for en, french in ft.items() if french == "" and en in shown]
    n_fr, without = check_french(doc, shown, ft, allowed_without=known_without)
    assert all(st in doc["fr"] for st in STATUSES), "a status has no French"
    assert all(s in doc["fr"] for s in own_sections), "a name of a section that is not the Répertoire's has no French"
    passed(f"French: {n_fr} texts in « fr », the last key, each equal to prep/sources/texts_fr.csv: the five statuses, every note on realignment, "
           f"the {len(set(own_sections))} names of sections that are not the Répertoire's, "
           f"every source of a year but {len(without)} that the table leaves without French (shown as the file gives it): {without}")

    print(f"{N['checks']} checks passed, 0 failed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
