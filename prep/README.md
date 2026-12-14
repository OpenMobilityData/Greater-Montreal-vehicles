# `prep/`: the programs that write the app's data files

The files of `static/data/` are generated; they are never edited by hand. Their exact structure is in
[`FORMAT.md`](FORMAT.md) (the grid of modelled counts: [`FORMAT_GRID.md`](FORMAT_GRID.md)).

Python 3 with pandas, numpy, shapely (2.1 or later, for the coverage functions), geopandas, pyarrow and matplotlib.
No program downloads anything, and none has a built-in path outside this repository: every outside input is an
argument. Replace the placeholders in capitals below with your own paths.
`prep_roads.py` and its test also use pyogrio (GDAL with its OpenStreetMap driver), pyproj and scipy.
`prep_underlay.py` uses rasterio (GDAL) and Pillow with WebP; its test, Pillow and shapely (and rasterio with `--tci`).

## Inputs: which are public

| Placeholder | What it is | Public? |
|---|---|---|
| `QVR` | a clone of the repository OpenMobilityData/Quebec-vehicle-registrations (the tables and method pages of the videos) | public (GitHub) |
| `prep/sources/markers_windows_v6.csv`, `markers_windows_v6_fr.csv` | the video's 39 markers with their windows, English and French | in this repository (copies of the video's own tables) |
| `prep/sources/texts_fr.csv` | the French of the texts of the data files that the app shows: where the text is, the English text exactly as the file writes it, its French (empty where none is approved yet: the app then shows the text as it is) | in this repository |
| `prep/sources/additions_scenario_2026_2066.csv` | a scenario of vehicles added after 2025 and still registered, at the end of each year from 2026 to 2066 (see below) | in this repository |
| `prep/sources/highway_sections_public.csv` | the public table of the 98 autoroute pieces with their opening years and sources | in this repository. It is the public form of a working table that is not published; it is made outside this repository and is not edited here |
| `HIGHWAY_LINES` | GeoParquet of the same 98 pieces with their lines (EPSG:32188), cut from OpenStreetMap ways | not in a repository; derived from OpenStreetMap (© OpenStreetMap contributors, ODbL) |
| `MUNICIPALITIES` | GeoParquet of the 82 municipal polygons (EPSG:32188; columns `muni_code`, `muni_name`, `part`, `geometry`) | not in a repository; made from a public file: Statistics Canada, 2021 Census boundary files, census subdivisions (digital boundary file `lcsd000a21a_e`), the 82 kept by code |
| `WATER_LARGE` | GeoParquet of OpenStreetMap water bodies of 20,000 m² or more around the 82 (EPSG:32188) | not in a repository; derived from OpenStreetMap (ODbL), Geofabrik's Québec extract of November 11, 2026 |
| `WATER_ALL` | GeoParquet of every OpenStreetMap water polygon around the 82 (EPSG:32188) | the same |
| `OSM_EXTRACT` | an OpenStreetMap extract that covers the 82, in the `.osm.pbf` format (its `lines` layer is read in the box of the 82) | public, not in a repository: © OpenStreetMap contributors, ODbL; the file used is Geofabrik's Québec extract of November 11, 2026 |
| `TCI_1`, `TCI_2` | two Copernicus Sentinel-2 Level-2A true-colour images (`TCI.tif`: bands 4, 3, 2; 8 bits; 10 m; cloud-optimized GeoTIFF) of one pass that together cover the 82; the files used are the scenes `S2B_18TWR_20260603_0_L2A` and `S2B_18TXR_20260603_0_L2A` (June 3, 2026), named `<scene>_TCI.tif` | public, not in a repository: Copernicus Sentinel data, free under the « Legal Notice on the use of Copernicus Sentinel Data and Service Information »; a modified image carries « Contains modified Copernicus Sentinel data 2026 » |
| `BOROUGHS` | the Ville de Montréal's file « Limites administratives de l'agglomération de Montréal », GeoJSON (fields `NOM` and `TYPE`; 34 rows, 19 of them of type « Arrondissement ») | public, not in a repository: Ville de Montréal open data, CC BY 4.0 |

## The programs

```
python prep/prep_values.py   --qvr QVR
python prep/prep_markers.py
python prep/prep_highways.py --geometry HIGHWAY_LINES
python prep/prep_outlines.py --municipalities MUNICIPALITIES --water-coarse WATER_LARGE --water-fine WATER_ALL
python prep/prep_roads.py    --osm OSM_EXTRACT --boroughs BOROUGHS
python prep/prep_underlay.py --tci TCI_1 TCI_2
```

| Program | Writes | What it does |
|---|---|---|
| `prep_values.py` | `static/data/values.json` | copies, cell by cell, the values and statuses of the public tables: each year 1899–2025 for the island of Montréal, Laval, the ring and the 82 together; vehicles by municipality (2011–2024); fuel classes by municipality and by part (2011–2025); the model after 2025 in a key of its own (the video's series, vehicles leaving at 40 years of age, to 2066: `tables/age40/exits_by_year.csv`, with the video's fixed line); vehicles per 1,000 residents with the territory of each table; and, from this repository's own table `prep/sources/additions_scenario_2026_2066.csv` (`--scenario` for another copy), the scenario of vehicles added after 2025, under the model's key. It computes nothing. |
| `prep_markers.py` | `static/data/markers.json` | the 39 markers, English and French, with their windows and the note « for orientation only » |
| `prep_highways.py` | `static/data/highways.json` | the 98 pieces with their texts from the public table (`--table`, by default `prep/sources/highway_sections_public.csv`), the flag of the 11 pieces on realigned structures, and their lines simplified (3 m), in whole metres, delta-encoded |
| `prep_outlines.py` | `static/data/outlines.json`, `static/data/outlines_fine.json` | the 82 municipal outlines, their union, the outside and the water, at 25 m (first load) and at 5 m (zoomed in). The municipalities and the outside are simplified together as one coverage (`shapely.coverage_simplify`), so neighbours keep one shared border. |
| `check_image.py --out PICTURE.png` | a picture | the outlines, the water and the autoroutes by decade, decoded from the JSON files alone, for checking by eye |
| `prep_roads.py` | `static/data/roads.json` | for the close zoom: the main roads inside the 82 with their names (OpenStreetMap ways tagged trunk, primary, secondary or tertiary; the autoroutes of `highways.json` are not repeated; ways of the same name and class that touch are one road; lines simplified at 3 m, in whole metres, delta-encoded; sorted by class, the longest first), and a label point for each of the 82 municipalities and of Montréal's 19 boroughs. It runs after `prep_outlines.py` and `prep_highways.py`, whose files it reads. |
| `prep_roads.py --check-image PICTURE.png` | a picture | the roads by class over the 82, and a close view 3.4 km wide with the road names along the lines and the borough names, decoded from `roads.json` and `outlines.json` alone (`--close-centre X Y`, `--close-width`) |
| `prep_underlay.py` | `static/data/underlay/`: `underlay.json`, `u40.webp`, `t20/<col>_<row>.webp`, `t10/<col>_<row>.webp` | the optional satellite image under the map of dots: the two images warped to EPSG:32188 at 10 m (cubic; where they overlap, the first one given), cut to the 82 plus 5 km, averaged to 40 m (one image) and to 20 m (110 tiles of 512 pixels), and kept at 10 m (399 tiles of 512 pixels), lightened 70 % toward white, written as WebP. It stops if a pixel of the rectangle lies outside every image. It runs after `prep_outlines.py`, whose fine file gives the bounds. About a minute and a quarter; the 10 m level is held once more as 32-bit numbers while it is lightened (about 1.2 GB beside the mosaic's 0.3 GB and the warps' working copies); nothing is written but the folder. |
| `prep_underlay.py --sizes-only` | nothing | prints what the 40 m image, the 20 m tiles and the 10 m tiles would weigh as JPEG and as WebP at a few qualities, lightened and not |

`prep_values.py`, `prep_highways.py` and `prep_roads.py` end their file with a key `fr`, the French of the texts the
app shows (`FORMAT.md`, section 0), copied from `prep/sources/texts_fr.csv` through `textslib.py`. Each stops if a
text it lists as shown is not a row of that table. Nothing else in the three files depends on the table.

**`prep/sources/additions_scenario_2026_2066.csv`: vehicles added after 2025 and still registered (a scenario).**
« A scenario, not a forecast: vehicles added each year at the average counted in 2012–2024, leaving at the model's
rates. » Columns: `year_end` (2026 to 2066); `added_each_year_central`, `_low`, `_high`: the constant number of
vehicles added in each year (the same in every row); `added_and_still_registered_central`, `_low`, `_high`: of the
vehicles added since the end of 2025, those still registered at that year end (expected numbers, with decimals).
The yearly number is the mean of the net additions counted by model-year cohort in the SAAQ's year-end files of
2012–2024 for the 82 municipalities (183,932 a year; the lowest year 153,747 in 2020, the highest 198,706 in 2015:
the two ends of the band). An added vehicle leaves at the model's pooled departure rates of its vehicle group and
age, and at the latest at 40 years of age. Additions with no vehicle group in the files of 2023–2024 (about 0.4 %
of the counted additions) are left out of the split by group. Both this scenario and the model follow vehicles
under 40 years of age; the two are not added together, and the table holds no sum of them. The table is made
outside this repository and is not edited here; the detail of the method is to be described on the Greater Montréal
method page.

Options: `--out` (or `--out-dir`) on every program; `--table`, `--tolerance` (`prep_highways.py`); `--scenario` (`prep_values.py` and its test); `--coarse-tolerance`,
`--fine-tolerance`, `--margin-km` (`prep_outlines.py`); `--note-en`, `--note-fr` (`prep_markers.py`).
`prep_roads.py`: `--data-dir`, `--out`, `--tolerance`, `--near` and `--max-angle` (the trunk ways that run along an
autoroute line), `--join-m` (take ways of one name and class this near each other as touching; 0 by default: they
must touch), `--min-tertiary-m` (leave out shorter tertiary roads; 0 by default: none).
`prep_underlay.py`: `--data-dir`, `--out`, `--margin-km` (5), `--lighten` (0.7), `--format` (`webp` or `jpeg`),
`--quality` (90), `--quality-t10` (the 10 m tiles' own; by default `--quality`), `--scene-ids` (if the file names are not `<scene>_TCI.tif`). The images are downloads: run it
with Python's `-I` and not from their folder.

## The tests

Plain Python programs (no test framework). Each prints one line per check, beginning with `PASS`, then the count;
a check that fails stops the program with the reason.

```
python prep/tests/test_values.py   --qvr QVR
python prep/tests/test_markers.py
python prep/tests/test_highways.py
python prep/tests/test_outlines.py --municipalities MUNICIPALITIES
python prep/tests/test_roads.py    --osm OSM_EXTRACT --boroughs BOROUGHS
python prep/tests/test_underlay.py --tci TCI_1 TCI_2
```

| Test | What it checks |
|---|---|
| `test_values.py` (T1) | re-reads the public tables with its own code (it does not import `prep_values.py`) and compares every value and every status of `values.json` with the table, cell by cell; prints the number of cells compared. The scenario of vehicles added is compared the same way with `prep/sources/additions_scenario_2026_2066.csv`, its five texts with the approved wording, and no array of numbers of the file may be the sum of the scenario and of the model's series |
| `test_markers.py` | the 39 markers against the two tables of `prep/sources/`; 33 historical and 6 autoroute markers |
| `test_highways.py` (T4) | no piece has a year other than its row's in the public table; texts and flag equal the table; the five statuses; three public wordings; no reader's code (P, R, D or H and one or two digits; piece ids and section ids are told apart) and none of four working words in any text of `highways.json` or of the public table; the network's length at the end of 1960, 1970, 1980, 1990, 2000, 2010 and 2025, and in all, within 1 % of the check values; every line decodes |
| `test_outlines.py` | 82 municipalities, 16, 1 and 65 by part; each area within 3 % (coarse) or 1 % (fine) of the original; no overlap between neighbours above 1 m²; no gap (the 82 and the outside fill the frame to within 1 m²); the territory is the union of the 82; sizes under the limits |
| `test_roads.py` | every line decodes inside the frame; the four classes and the order; counts and km by class; `length_m` against the lines drawn; no road outside the 82 by more than the tolerance and the rounding; no trunk road along an autoroute line of `highways.json`; 82 municipal label points, each inside its own polygon and out of the water; 19 boroughs, each point inside the municipality of Montréal's polygon; ten road names found by name, and two at a known crossing; no absolute path. With `--osm`: every road name is the `name` tag of a way of the same class in the extract. With `--boroughs`: the 19 names are the City file's, and each point is inside its borough. Without them those two checks print `NOT RUN`. |
| `test_underlay.py` | the fields of `underlay.json`, the credit and the terms' name, no absolute path; the rectangle holds the bounds of the 82 (both outline files) and 5 km around them; the 40 m image decodes at its stated size, covers the rectangle and is under 2,000,000 bytes; every tile listed exists and decodes at 512 × 512 or its stated size, the list is the whole grid, no file is unlisted, and the 20 m tiles are under 6,000,000 bytes together; the same for the 10 m tiles, under 10,000,000 bytes together, and the folder holds nothing else; the 10 m tiles averaged to 20 m are the 20 m tiles, and the 20 m tiles averaged to 40 m are the 40 m image; no pixel of the 82's territory (nor of the rectangle) is darker than a lightened pixel can be. With `--tci`: every point of the territory's outline and the rectangle's corners lie inside an image's footprint; without it that check prints `NOT RUN`. |

Each of `test_values.py`, `test_highways.py` and `test_roads.py` also checks the key `fr` with its own code: it is
the last key; every text the app shows has its French there, equal to the table's (or the table leaves it without
French, and the test prints which); nothing else is there; the French keeps a space before « : », « ; », « ? »,
« ! » and inside guillemets.

## Words used

« The island of Montréal » (16 municipalities), « Laval », « the ring » (the 65 municipalities of the 82 outside the
island of Montréal and Laval) and « the 82 together » are four territories; « the municipality of Montréal » is one
of the island's 16. They are never added or compared without their names. An interpolated value is a model, not a
count and never a forecast; the part after 2025 is a model of the vehicles registered at the end of 2025, not a
forecast.

OpenMobilityData MTL
