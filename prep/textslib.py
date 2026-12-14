"""textslib.py: the French of the texts of the data files, from the public table prep/sources/texts_fr.csv.

The table has three columns: « where » (the file and the key that hold the English text), « en » (the English text,
exactly as the data file writes it) and « fr » (its French, exactly as approved; empty where no French has been
approved: the app then shows the text as the file gives it).

A data program gives `french()` the English texts of its file that the app shows; it gets back the object written
under the key « fr » of the file: the English text → its French, in the table's order. A text shown that is not a
row of the table stops the program: a new text does not reach the app without a decision on its French.
"""
import csv
from pathlib import Path

TABLE = Path(__file__).resolve().parent / "sources" / "texts_fr.csv"


def read_table(path=TABLE):
    with open(path, encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    assert rows and list(rows[0]) == ["where", "en", "fr"], "texts_fr.csv: the columns are where, en, fr"
    en = [r["en"] for r in rows]
    assert len(set(en)) == len(en), "texts_fr.csv: an English text is given twice"
    assert all(r["en"] == r["en"].strip() and r["fr"] == r["fr"].strip() and r["en"] for r in rows)
    return rows


def french(shown, path=TABLE):
    """(the object « fr », the texts shown that have no French in the table)"""
    rows = read_table(path)
    table = {r["en"]: r["fr"] for r in rows}
    shown = list(dict.fromkeys(shown))
    unknown = [t for t in shown if t not in table]
    assert not unknown, f"texts shown by the app that are not rows of {Path(path).name}: {unknown}"
    wanted = set(shown)
    fr = {r["en"]: r["fr"] for r in rows if r["en"] in wanted and r["fr"] != ""}
    without = [r["en"] for r in rows if r["en"] in wanted and r["fr"] == ""]
    return fr, without
