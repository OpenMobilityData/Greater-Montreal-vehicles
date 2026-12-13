# `prep/`: the programs that write the app's data files

The files of `static/data/` are generated; they are never edited by hand. Their exact structure is in
[`FORMAT.md`](FORMAT.md) (the grid of modelled counts: [`FORMAT_GRID.md`](FORMAT_GRID.md)).

Python 3 with pandas, numpy, shapely (2.1 or later, for the coverage functions), geopandas, pyarrow and matplotlib.
No program downloads anything, and none has a built-in path outside this repository: every outside input is an
argument. Replace the placeholders in capitals below with your own paths.

## Inputs: which are public

| Placeholder | What it is | Public? |
|---|---|---|
| `QVR` | a clone of the repository OpenMobilityData/Quebec-vehicle-registrations (the tables and method pages of the videos) | public (GitHub) |
| `prep/sources/markers_windows_v6.csv`, `markers_windows_v6_fr.csv` | the video's 39 markers with their windows, English and French | in this repository (copies of the video's own tables) |
| `HIGHWAY_TABLE` | the working table of the 98 autoroute pieces with their opening years and sources (CSV) | not in a repository: it holds working codes. `prep_highways.py` writes its public form, `prep/sources/highway_sections_public.csv`, which is in this repository |
| `HIGHWAY_LINES` | GeoParquet of the same 98 pieces with their lines (EPSG:32188), cut from OpenStreetMap ways | not in a repository; derived from OpenStreetMap (© OpenStreetMap contributors, ODbL) |
| `MUNICIPALITIES` | GeoParquet of the 82 municipal polygons (EPSG:32188; columns `muni_code`, `muni_name`, `part`, `geometry`) | not in a repository; made from a public file: Statistics Canada, 2021 Census boundary files, census subdivisions (digital boundary file `lcsd000a21a_e`), the 82 kept by code |
| `WATER_LARGE` | GeoParquet of OpenStreetMap water bodies of 20,000 m² or more around the 82 (EPSG:32188) | not in a repository; derived from OpenStreetMap (ODbL), Geofabrik's Québec extract of November 11, 2026 |
| `WATER_ALL` | GeoParquet of every OpenStreetMap water polygon around the 82 (EPSG:32188) | the same |

## The programs

```
python prep/prep_values.py   --qvr QVR
python prep/prep_markers.py
python prep/prep_highways.py --sections HIGHWAY_TABLE --geometry HIGHWAY_LINES
python prep/prep_outlines.py --municipalities MUNICIPALITIES --water-coarse WATER_LARGE --water-fine WATER_ALL
```

| Program | Writes | What it does |
|---|---|---|
| `prep_values.py` | `static/data/values.json` | copies, cell by cell, the values and statuses of the public tables: each year 1899–2025 for the island of Montréal, Laval, the ring and the 82 together; vehicles by municipality (2011–2024); fuel classes by municipality and by part (2011–2025); the model after 2025 in a key of its own (the video's series, vehicles leaving at 40 years of age, to 2066: `tables/age40/exits_by_year.csv`, with the video's fixed line); vehicles per 1,000 residents with the territory of each table. It computes nothing. |
| `prep_markers.py` | `static/data/markers.json` | the 39 markers, English and French, with their windows and the note « for orientation only » |
| `prep_highways.py` | `prep/sources/highway_sections_public.csv`, `static/data/highways.json` | the public table: the working table with its working codes taken out of the text columns by the six rules written in the program (`public_text`), and nothing else changed; the program stops if a code is left. Then the 98 pieces with their texts from the public table, the flag of the 11 pieces on realigned structures, and their lines simplified (3 m), in whole metres, delta-encoded |
| `prep_outlines.py` | `static/data/outlines.json`, `static/data/outlines_fine.json` | the 82 municipal outlines, their union, the outside and the water, at 25 m (first load) and at 5 m (zoomed in). The municipalities and the outside are simplified together as one coverage (`shapely.coverage_simplify`), so neighbours keep one shared border. |
| `check_image.py --out PICTURE.png` | a picture | the outlines, the water and the autoroutes by decade, decoded from the JSON files alone, for checking by eye |

Options: `--out` (or `--out-dir`) on every program; `--tolerance` (`prep_highways.py`); `--coarse-tolerance`,
`--fine-tolerance`, `--margin-km` (`prep_outlines.py`); `--note-en`, `--note-fr` (`prep_markers.py`).

## The tests

Plain Python programs (no test framework). Each prints one line per check, beginning with `PASS`, then the count;
a check that fails stops the program with the reason.

```
python prep/tests/test_values.py   --qvr QVR
python prep/tests/test_markers.py
python prep/tests/test_highways.py                  (add --working HIGHWAY_TABLE to list the rewritten cells)
python prep/tests/test_outlines.py --municipalities MUNICIPALITIES
```

| Test | What it checks |
|---|---|
| `test_values.py` (T1) | re-reads the public tables with its own code (it does not import `prep_values.py`) and compares every value and every status of `values.json` with the table, cell by cell; prints the number of cells compared |
| `test_markers.py` | the 39 markers against the two tables of `prep/sources/`; 33 historical and 6 autoroute markers |
| `test_highways.py` (T4) | no piece has a year other than its row's in the public table; texts and flag equal the table; no reader's code (P, R, D or H and one or two digits; piece ids and section ids are told apart), no « reader », no « protocol », no « nan » as a whole word and no « viewer p. » in any text of `highways.json` or of the public table; the five statuses; three public wordings; the network's length at the end of 1960, 1970, 1980, 1990, 2000, 2010 and 2025, and in all, within 1 % of the check values; every line decodes. With `--working HIGHWAY_TABLE` it also lists what was rewritten |
| `test_outlines.py` | 82 municipalities, 16, 1 and 65 by part; each area within 3 % (coarse) or 1 % (fine) of the original; no overlap between neighbours above 1 m²; no gap (the 82 and the outside fill the frame to within 1 m²); the territory is the union of the 82; sizes under the limits |

## Words used

« The island of Montréal » (16 municipalities), « Laval », « the ring » (the 65 municipalities of the 82 outside the
island of Montréal and Laval) and « the 82 together » are four territories; « the municipality of Montréal » is one
of the island's 16. They are never added or compared without their names. An interpolated value is a model, not a
count and never a forecast; the part after 2025 is a model of the vehicles registered at the end of 2025, not a
forecast.

OpenMobilityData MTL
