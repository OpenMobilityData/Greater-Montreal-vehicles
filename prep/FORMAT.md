# The data files of `static/data/`: exact structure

JSON files, UTF-8, written compact (no spaces), one object each, ending with a line feed. They are generated
by the programs of `prep/` and are never edited by hand. Every file has `"format"` (a name and a version number,
for example `greater-montreal-vehicles/values/1`) and `"signature"` (« OpenMobilityData MTL »).

A decoder can ignore any key it does not know. A key named `what`, `source`, `…_source`, `sources`, `method_page`,
`encoding` or `…_note` holds a sentence for people, not data.

The grid of modelled counts has its own description, `FORMAT_GRID.md`.

## 0. Conventions shared by the files

**Territories.** Four territories appear, always under these keys, and they are never added or compared without
their names:

| key | name |
|---|---|
| `island` | the island of Montréal (16 municipalities) |
| `laval` | Laval (1 municipality) |
| `ring` | the ring: the 65 municipalities of the 82 outside the island of Montréal and Laval |
| `all82` | the 82 together (the 82 municipalities of the Communauté métropolitaine de Montréal) |

A municipality's `part` is `island`, `laval` or `ring`. « The municipality of Montréal » (code `66023`) is one of
the 16 municipalities of the island of Montréal: it is a fifth territory, used only in `per_1000_residents`.

**Municipality codes** are strings of five digits (`"66023"`), never numbers.

**Numbers.** A value that the source table writes as a whole number is a JSON integer; any other number is a JSON
decimal number, with the digits of the table. A cell that is empty in the table is `null`. In Rust: `Option<i64>`
for the whole-number series, `Option<f64>` for the others (section 1 says which is which).

**Parallel arrays.** A series is an array that runs parallel to the array `years` of the same object: element *i*
of the series is the value for `years[i]`.

**Coordinates** (`highways.json`, `outlines.json`, `outlines_fine.json`). EPSG:32188 (NAD83 / MTM zone 8), in
metres: `x` is the easting, `y` the northing, **`y` grows to the north** (flip it for a screen). Every coordinate is
a whole number of metres (`i32` is enough: `x` is near 300,000 and `y` near 5,050,000).

**Delta encoding.** A line or a ring is one flat array of whole numbers

    [x0, y0, dx1, dy1, dx2, dy2, …, dxn, dyn]

The first pair is the first point. Each later pair is the difference from the point before it. To decode:

    x = 0; y = 0
    for each pair (a, b):  x += a;  y += b;  emit (x, y)

The array's length is even; a line has at least 2 points (length ≥ 4); a ring has at least 3 points (length ≥ 6).
**A ring is given without its closing point**: after the last point, close back to the first. No point equals the
point before it.

**Polygons.** A list of polygons is an array of polygons; a polygon is an array of rings; the first ring is the
exterior (counter-clockwise, with `y` to the north), the others are its holes (clockwise). So
`polygons[p][r]` is the delta-encoded ring `r` of polygon `p`. To fill, use the even-odd rule or the ring order.

**French: the key `fr`.** `values.json`, `highways.json` and `roads.json` each end with a key `fr`: one object whose
keys are English texts of that file, exactly as the file writes them, and whose values are their French:

    "fr": {"the ring": "la couronne", "published count": "nombre publié", …}

It is the LAST key of each of the three files, and nothing before it depends on it: a file less its key `fr` is the
file of before. The French is copied from the public table `prep/sources/texts_fr.csv` (columns `where`, `en`, `fr`),
word for word; a data program stops if a text it lists as shown is not a row of that table. `fr` holds the texts the
app shows to a reader, and only those: each section below says which. A sentence for a reader of the file (`what`,
`…_note`, `encoding`, `rules`), a path, a column name, a status code and a proper name are not in it. A text shown
whose row of the table has an empty `fr` (no French approved yet) is not in it either: the app shows that text as the
file gives it. To show a text in French, look it up in `fr` and fall back to the text itself. The French is written
with ordinary spaces before « : », « ; », « ? », « ! » and inside guillemets, and with straight apostrophes; the app
sets the narrow no-break space (U+202F) there when it shows it. (`markers.json` carries its French differently, as
`en` / `fr` pairs: section 2.)

## 1. `values.json` (from `prep_values.py`)

Every number and every status string is copied from a table or a page of the public repository
OpenMobilityData/Quebec-vehicle-registrations; each object's `source` names the file and the columns.

```
{
  "format", "signature", "source_repository",
  "territories": { "island": "the island of Montréal", "laval": "Laval", "ring": "the ring", "all82": "the 82 together" },
  "by_year": { … },             (a) 1899–2025, four territories
  "municipalities": { … },      the list of the 82
  "by_municipality": { … },     (b) all vehicles by municipality
  "fuel": { … },                (c) fuel classes, 2011–2025
  "model_after_2025": { … },    (d) a model, kept apart: never to be joined to by_year
  "per_1000_residents": { … }   (e)
}
```

### 1.1 `by_year`: registered motor vehicles at the end of each year, 1899–2025

```
"by_year": {
  "what", "what_short", "method_page",
  "years": [1899, 1900, …, 2025],                       127 integers
  "island": { "territory", "values": [i64; 127], "status": [string; 127], "source" },
  "laval":  { same },
  "ring":   { same },
  "all82":  { same },                                   values = the table's column « total »; status = « status_shown »
  "ring_share_pct": { "what", "values": [f64; 127], "source" },
  "status_wording": { "territory", "wording": [string; 127], "islands_and_rest": [string; 127],
                      "strip_line": [string; 127], "source" },
  "ring_rule": { "territory", "ring_value": [i64; 127], "ring_status": [string; 127], "rule": [string; 127],
                 "upper_end": [i64 or null; 127], "sensitivity_towns_direct": [i64 or null; 127],
                 "note": [string or null; 127], "source" }
}
```

- `what_short` is « registered motor vehicles of every kind »: an exact piece of the sentence `what`, for the app to
  show as it is (the app cuts no sentence itself).
- `status` strings are those of the table, unchanged. `island`: « count as printed », « a model », « the total less
  Laval's part (a model): for the dots only ». `laval`: « published count », « sum of published rows », « a model »,
  « a model: for the dots only ». `ring`: « count », « estimate from published counts of a larger area »,
  « interpolated or scaled (a model) ». `all82`: « published count », « estimate from published counts of a larger
  area », « interpolated value ». The method page defines each.
- `status_wording.wording` is the status line of the video for the year; `islands_and_rest` is the table's
  two-letter code and `strip_line` its line style (« solid », « long dashes », « short dashes »).
- `upper_end` and `sensitivity_towns_direct` are whole numbers, or `null` where the table's cell is empty.

### 1.2 `municipalities` and `by_municipality`

```
"municipalities": { "what", "source",
  "list": [ { "code": "55057", "name": "Richelieu", "part": "ring", "region": "16" }, … ] }     82 entries
"by_municipality": { "what", "source",
  "years": [2011, …, 2024],
  "values": { "55057": [i64 or null; 14], … },          82 keys; null = the table has no row for that year
  "no_row": { "66092": [2011, …, 2024], "71095": [2011, …, 2022] } }
```

`region` is the SAAQ's administrative region as the table writes it (a string: `"06"`, `"13"`, `"14"`, `"15"`,
`"16"`). The order of `list` is the order of the source table.

### 1.3 `fuel`: three classes, 2011–2025

```
"fuel": { "what", "before_2011_note", "method_page",
  "class_order": ["other", "hybrid", "bev"],
  "classes": { "other":  { "legend": "gasoline, diesel and other", "colour": "#1b3a6b" },
               "hybrid": { "legend": "hybrid (incl. plug-in)",     "colour": "#f47230" },
               "bev":    { "legend": "battery-electric",           "colour": "#00b894" } },
  "years": [2011, …, 2025],
  "status": [string; 15],                                the table's status code of each year
  "periods": [ { "years": "2011–2016", "from": 2011, "to": 2016, "status_in_table": "inferred_backward",
                 "what_gives_the_counts": "…", "line_on_the_frame": "fuel: inferred from make, model and model year (not recorded before 2017)" }, … ],     4 periods
  "by_municipality": { "55057": { "vehicles":   { "other": [f64; 15], "hybrid": [f64; 15], "bev": [f64; 15] },
                                  "share":      { same, f64 or null },
                                  "adj_factor": { same, f64 or null } }, … },                   82 keys
  "by_part": { "island": { "territory", "vehicles": { "other": [f64; 15], … }, "share": { … } },
               "laval": …, "ring": …, "all82": … } }
```

- The four status codes: `inferred_backward` (2011–2016), `recorded` (2017–2022),
  `published_region_inferred_split` (2023–2024), `published_region_2024_pattern` (2025). `periods` gives, for each,
  the method page's own words (section 4.2): what gives the counts, and the line shown on the video's frame.
- `vehicles` are expected counts: decimal numbers, also where they are whole (`55260.0`). `share` is the class's
  share of the municipality's vehicles (0 to 1); it is `null` where the table's cell is empty (L'Île-Dorval in
  every year, L'Île-Cadieux in 2011–2022: no vehicle in the table). `adj_factor` is `null` except in 2023–2025.
- No fuel is recorded or inferred before 2011: there is nothing to draw by class for earlier years.
  `before_2011_note` is « no fuel is recorded or inferred before 2011 », an exact piece of the sentence `what`, for
  the app to show as it is.

### 1.4 `model_after_2025`: a model, not a forecast

```
"model_after_2025": { "what", "territory": "the 82 together", "fixed_line", "fixed_line_source", "method_page",
  "dots_in_the_picture": { "years": [2025, …, 2066],                    42 years
      "remaining_at_start", "leaving_model", "leaving_age40", "leaving_age40_at_start", "leaving_total",
      "remaining", "remaining_other", "remaining_hybrid", "remaining_bev": [i64; 42],
      "share_remaining_pct", "share_left_pct": [f64; 42], "source" },
  "additions_scenario": { "what", "label", "band_label", "fixed_line", "rates_line", "traces_note",
      "years": [2026, …, 2066],                                          41 year ends
      "added_each_year": { "central": 183932.462, "low": 153747, "high": 198706 },
      "added_and_still_registered": { "central", "low", "high": [f64; 41] },
      "table" } }
```

- **The series is the public file `video-cars-in-greater-montreal-1899-2025/tables/age40/exits_by_year.csv`** of the
  repository Quebec-vehicle-registrations, every column, unchanged: the video's own series after 2025, in which a
  vehicle leaves the picture when the model retires it or when it reaches 40 years of age, whichever comes first.
  No other series of the model is in the file.
- `fixed_line` is the sentence the video shows on every frame of this part; show it wherever these numbers are shown.
- `remaining` is the number in the picture at the end of each year: 2,562,510 at the end of 2025, once the 14,568
  vehicles aged 40 or more are left out (`leaving_age40_at_start`), and 0 at the end of 2066. `remaining_other`,
  `remaining_hybrid` and `remaining_bev` are the same by fuel class. `leaving_model` and `leaving_age40` are the
  vehicles leaving during the year by each of the two rules; `leaving_total` their sum with `leaving_age40_at_start`.
  `share_remaining_pct` and `share_left_pct` are percentages of the 2,577,078 vehicles of the end of 2025.

**`additions_scenario`: vehicles added after 2025 and still registered (a scenario).** The last key of the block,
for the chart of the model only; the map does not show it. It is the table
`prep/sources/additions_scenario_2026_2066.csv` of this repository, cell by cell (`table` names it and its columns;
it is not a path of the repository Quebec-vehicle-registrations, which is why the key is not called `source`).

- What it is: « A scenario, not a forecast: vehicles added each year at the average counted in 2012–2024, leaving at
  the model's rates. » (`fixed_line`: show it wherever these numbers are shown.)
- `added_each_year`: the constant number of vehicles added in each year from 2026 to 2066. `central` is the mean of
  the net additions counted by model-year cohort in the SAAQ's year-end files of 2012–2024 for the 82 municipalities
  (183,932 a year; the table writes 183932.462); `low` and `high` are the lowest and the highest of those years
  (153,747 in 2020; 198,706 in 2015).
- An added vehicle leaves at the model's pooled departure rates of its vehicle group and age, and at the latest at
  40 years of age. Additions with no vehicle group in the files of 2023–2024 (about 0.4 % of the counted additions)
  are left out of the split by group.
- `added_and_still_registered`: for each of the three numbers, the vehicles added since the end of 2025 that are
  still registered at the end of each year of `years` (expected numbers, with decimals; shown as whole numbers). At
  the end of 2025 none has been added: the chart draws each trace from 0 at that year end, which is not a row of the
  table.
- `label` and `band_label` name the central trace and the band between the two ends; `rates_line` is a sentence with
  three places, `{central}`, `{low}` and `{high}`, where the app writes the three numbers of `added_each_year` as
  whole numbers; `traces_note`: « Both traces follow vehicles under 40 years of age; the two traces are not added
  together. »
- **The scenario is never added to `dots_in_the_picture`.** The file holds no sum of the two, and nothing that shows
  these numbers may show one (no line, read-out, label or exported picture).
- The detail of the method is to be described on the Greater Montréal method page.

### 1.5 `per_1000_residents`

```
"per_1000_residents": { "what", "note", "note_source",
  "series": [ { "territory": "the island of Montréal", "residents": "…", "years": [1986, …, 2025],
                "columns": { "residents_july_1": [i64; n], "all_vehicles_per_1000": [f64 or null; n], … },
                "source": "derived/tables/history_island_per_1000.csv: columns …" }, … ] }       4 series
```

Each series is one public table, all its columns under their own names. Two are for the island of Montréal (all
ages; aged 14 and over) and two for the municipality of Montréal. There is none for Laval, the ring or the 82
together.

### 1.6 `fr`: the French of the texts shown

The last key (section 0). Its keys are: the four names of `territories` and « the municipality of Montréal » (the
`territory` of every object that has one); `by_year.what_short`; every distinct value of the four `status` arrays
of `by_year` and of `by_year.status_wording.wording`; the `legend` of each fuel class; `fuel.before_2011_note`; the
`line_on_the_frame` and the `what_gives_the_counts` of each period; `model_after_2025.fixed_line`;
`per_1000_residents.what` and `.note`; each distinct `residents`; `source_repository`; and, the last five, the
`label`, `band_label`, `fixed_line`, `rates_line` (with its three places) and `traces_note` of
`model_after_2025.additions_scenario`. 46 texts. Not in it: `what`,
the `rule` and `note` of `by_year.ring_rule`, `strip_line`, the status codes of `fuel.status`, every `source`.

## 2. `markers.json` (from `prep_markers.py`)

```
{ "format", "signature", "what",
  "note": { "en": "for orientation only", "fr": "à titre de repères seulement" },
  "time_unit", "sources": { "en", "fr", "app_overrides", "columns" },
  "markers": [ { "years": "1914–1918",            the label, as the video prints it (an en dash in a range)
                 "first_year": 1914, "last_year": 1918,
                 "kind": "historical",            or "autoroute" (6 of the 39)
                 "en": "First World War", "fr": "Première Guerre mondiale",
                 "start": 1914.0, "end": 1919.0,  f64, years on the time axis
                 "window_years": 5.0, "visible_years_with_fade_out": 5.6 }, … ] }     39 markers, in the table's order
```

The time axis: the year Y runs from Y.0 to Y+1.0, and Y+1.0 is the end of the year Y. A marker is shown from
`start` to `end`; in the video it then fades out over `visible_years_with_fade_out − window_years` (0.6 year).
The strings are approved texts of the video: show them unchanged, with the note.

One marker has a year of the application's own (region protocol section 56): « Autoroute Métropolitaine opens » /
« Ouverture de l'autoroute Métropolitaine » has `years` « 1960 », `start` 1960.0, `end` 1964.0 (`window_years` 4.0,
`visible_years_with_fade_out` 4.6) in this file, while the video keeps 1959 (1959.4 to 1963.4): La Presse of
January 25, 1960 (p. 3) reports that the section from boulevard Pie-IX to a little west of the Autoroute des
Laurentides opened on January 24, 1960. The two tables `markers_windows_v6.csv` and `markers_windows_v6_fr.csv` stay
byte-identical copies of the video's; the change is the table `prep/sources/markers_app_overrides.csv` (one row per
language: `lang`, `video_years`, then the windows tables' columns), which `prep_markers.py` applies after reading the
copies (`sources.app_overrides`). The same four pieces of the Métropolitaine are drawn from 1960 in `highways.json`
(section 3).

## 3. `highways.json` (from `prep_highways.py`)

```
{ "format", "signature", "what", "crs": "EPSG:32188", "units": "metre",
  "simplification": { "rule": "Douglas–Peucker", "tolerance_m": 3.0, "rounding": "whole metres" },
  "encoding", "bounds": [xmin, ymin, xmax, ymax], "length_note", "flag_note", "sources": { "table", "columns", "lines" },
  "pieces": [ { "piece_id": "P002",
                "autoroutes": ["15", "40"],              route numbers; joined with ";" = the table's cell
                "section_ids": ["A15-6", "A40-3"],       joined with " | " = the table's cell (may be empty)
                "sections": ["[A15-6] Autoroute des Laurentides: …", "[A40-3] …"],    joined with " || "
                "year": 1958,                            i32: the piece is drawn from this year on
                "year_source": "…", "status": "…",      strings of the public table, unchanged
                "length_km": 0.05,                       f64, the table's length (see below)
                "flag": "…",                             OPTIONAL: present on 11 of the 98 pieces only (see below)
                "lines": [ [x0, y0, dx1, dy1, …], … ] }, … ] }                         98 pieces
```

- Every text comes from the public table `prep/sources/highway_sections_public.csv` (read by `prep_highways.py`,
  argument `--table`; the same 98 rows; it also has
  the columns `years_all`, `year_repertoire`, `conflict_note`, `adjoining_piece`, `osm_ref_note` and
  `municipalities`, which are not in this file).
- A piece is shown at a date when `year` ≤ the year shown.
- The Métropolitaine (pieces P005, P006, P007, P008) has `year` 1960 here, the application's own year (region
  protocol section 56; P007 « press of the day, read on the page », from La Presse of January 25, 1960, p. 3; the
  three pieces of the Décarie interchange, 1960 by the Répertoire's own row « Échangeur Décarie »), while the videos
  draw it from 1959. The geometry file read by `prep_highways.py` is the videos' and carries 1959 for those pieces:
  the program accepts the difference only where the public table's `conflict_note` says « the videos draw this piece
  from 1959 ».
- `flag` (in Rust: `Option<String>`, absent when the table's cell is empty) marks a piece of a structure that was
  realigned: the line is today's alignment, drawn from the year the crossing first opened. Four texts: « Champlain
  Bridge: realigned; today's alignment drawn from the first opening » (6 pieces), « Turcot interchange (within 1 km
  of the A-15 / route 136 meeting): realigned; today's alignment drawn from the first opening » (3), « Île-aux-Tourtes
  bridge: realigned; … » (1), « Île-des-Sœurs bridge: realigned; … » (1). Show it with the piece's year.
- `status` is one of five texts: « Répertoire, read on the page » (74 pieces), « press of the day, read on the
  page » (15), « announced in the press of the day; the opening not checked » (1), « provisional, press check
  pending » (1), « year of the adjoining section » (7).
- `length_km` is the table's length of the piece: half the sum of the two carriageways where the road is divided.
  It is **not** the length of `lines` (both carriageways are drawn). To state the length of the network at a date,
  add `length_km` over the pieces shown.
- `lines` are simplified with a tolerance of 3 m.

**`fr`** (the last key, section 0): the French of every distinct `status`, `flag` and `year_source` of the pieces
(but for a `year_source` that the table leaves without French, which is shown as it is: none today), and of the
names of the 12 `sections` that are not the Répertoire's (their ids are not of the form « A », the route, « - », a
number: `A540`, `R132-3`, `R132-4`, `R335-1`, `RIV-15`, `RIV-20`, `RIV-132`, `VM-1a`, `VM-1b`, `VM-2`, `VM-3`,
`VM-4`; the table's own descriptions, in English; the French keeps the id in brackets). 38 texts. The names of the
Répertoire's own sections are its words, in French, and are not in it.

## 4. `outlines.json` (coarse, first load) and `outlines_fine.json` (from `prep_outlines.py`)

The two files have the same structure, the same frame and the same municipalities in the same order.

```
{ "format", "signature", "level": "coarse" | "fine", "crs": "EPSG:32188", "units": "metre",
  "frame": [xmin, ymin, xmax, ymax],                     [229000, 4994000, 355000, 5109000]
  "simplification": { "municipalities_territory_outside": { "rule", "tolerance_m" },
                      "water": { "rule", "tolerance_m", "layer" }, "rounding" },
  "encoding", "parts": { "island": "the island of Montréal", "laval": "Laval", "ring": "the ring" },
  "sources": { "municipalities", "territory", "outside", "water" },
  "municipalities": [ { "code": "66023", "name": "Montréal", "part": "island", "polygons": [ … ] }, … ],   82
  "territory": [ polygon, … ],
  "outside":   [ polygon, … ],
  "water":     [ polygon, … ] }
```

- `frame` is the rectangle the file covers: the bounds of the 82 plus 15 km, to whole kilometres.
- `municipalities`: island first (16), then Laval, then the ring (65), by code within each. **A municipality's
  polygons include the water inside its limits** (they are census boundaries, which run in the water). Neighbours
  share their borders exactly: the same points, so there is no gap and no overlap.
- `territory` is the union of the 82 (3 polygons, with holes where land that is not in the 82 is surrounded by
  it). Its boundary is the outline of the territory.
- `outside` is the frame less the 82: everything outside the territory, water included.
- `water` is the water inside the frame. It overlaps the municipalities and the outside: **draw it last**.
- Order of drawing that gives the video's base map: `outside`, then the municipalities, then `water`, then the
  limits and the boundary of `territory`. The video's colours, from its programs: land `#eeeeee` with limits
  `#a6a6a6`; the outline of the territory `#6a6a6a`; water white (the background); land outside the 82, in the
  close views only, `#f4ecdc` hatched with `#d8c9a6`.
- Tolerances: coarse 25 m, fine 5 m. In the coarse file the water is the bodies of 20,000 m² or more (the rule of
  the video's land); in the fine file, every water polygon.

## 5. `roads.json` (from `prep_roads.py`): main roads with their names, and place names, for the close zoom

A sixth JSON file, with the conventions of section 0 (compact, one object, `format`, `signature`; EPSG:32188 in
whole metres, `y` to the north; delta-encoded lines). The app loads it once the dots are drawn (its place names
are shown at the wide scales too), and at the latest when the scale goes below 25 m a pixel. 421,808 bytes;
137,007 gzip-compressed.

```
{ "format": "greater-montreal-vehicles/roads/1", "signature", "what",
  "credit": { "roads":    "map data © OpenStreetMap contributors (ODbL)",
              "boroughs": "Ville de Montréal, Limites administratives de l'agglomération de Montréal (CC BY 4.0)" },
  "crs": "EPSG:32188", "units": "metre",
  "frame": [xmin, ymin, xmax, ymax],                     the frame of outlines.json
  "simplification": { "rule": "Douglas–Peucker", "tolerance_m": 3.0, "rounding": "whole metres" },
  "encoding",
  "bounds": [xmin, ymin, xmax, ymax],                    of the roads' points
  "class_order": ["trunk", "primary", "secondary", "tertiary"],
  "rules": { "classes", "autoroutes", "unnamed", "clip", "merge", "join_m", "shortest", "tertiary_min_length_m",
             "length", "order", "label_points" },        sentences for people, and the values of two options
  "sources": { "roads", "autoroutes", "municipalities", "boroughs" },
  "roads": [ { "name": "Rue Sherbrooke Est",             String; "" for a way without a name tag
               "class": "primary",                       one of class_order
               "length_m": 35132,                        whole metres (u32 is enough)
               "lines": [ [x0, y0, dx1, dy1, …], … ] }, … ],                           1,985 roads, 4,060 lines
  "places": { "municipalities": [ { "code": "66023", "name": "Montréal", "part": "island", "point": [x, y] }, … ],   82
              "boroughs":       [ { "name": "Rosemont–La Petite-Patrie",            the usual spelling: show this one
                                    "name_source": "Rosemont-La Petite-Patrie",     the City file's field NOM, unchanged
                                    "point": [x, y] }, … ] } }                                                       19
```

In Rust: `name: String`, `class: String` (or an enum of the four), `length_m: u32`, `lines: Vec<Vec<i32>>`,
`point: [i32; 2]`; for a borough also `name_source: String`. `credit.roads` must be shown wherever the roads or their names are drawn, `credit.boroughs`
wherever the borough names are.

**Roads.**

- They are the OpenStreetMap ways tagged `highway` = `trunk`, `primary`, `secondary` or `tertiary` inside the 82.
  No `motorway` way and no `_link` way is in the file: **the autoroutes are in `highways.json` and are not repeated
  here**. A trunk way that runs along a line of `highways.json` (within 15 m of it and within 30° of its direction,
  over more than half of its length) is left out: 61 ways, 57 of them the trunk-tagged ways of the Ville-Marie. The
  service roads beside an autoroute are in the file with the class OpenStreetMap gives them.
- `name` is OpenStreetMap's `name` tag, unchanged (capitals, accents, hyphens; « Rue Sherbrooke Est » and « Rue
  Sherbrooke Ouest » are two names). A way without the tag is kept only if it is trunk or primary; its `name` is
  the empty string (9 roads): draw the line, no label.
- **A road is the ways of one name and one class that touch**, merged. So two roads can have the same name: the
  same name in two towns (« Rue Principale », tertiary: 11 roads), a road that changes class along its course, or
  the two carriageways of a divided road that never join (« Boulevard Henri-Bourassa Est », primary: 2 roads). 334
  of the 1,504 pairs of name and class have more than one road. When labelling, skip a name that is already drawn
  close by.
- `lines`: a road has one line or several (a divided road is drawn as its two carriageways; a line ends where three
  or more of the road's ways meet). The direction of a line is the direction of the ways, which means nothing here:
  turn a label so that it reads from left to right. Lines are cut at the outline of the 82 (`territory` of
  `outlines_fine.json`), then simplified with a tolerance of 3 m and rounded: a point can lie outside that outline
  by up to 3 m and the rounding. A road shorter than 3 m once cut is left out.
- `length_m` is the length of the road's lines before simplification (the lines as drawn are 0.04 % shorter in
  all); both carriageways of a divided road are counted.
- **Order:** by class in the order of `class_order`, then by `length_m`, the longest first. Reading the array from
  the start gives the roads to label first.

| class | roads | lines | points | km (`length_m`) |
|---|---|---|---|---|
| `trunk` | 32 | 82 | 501 | 114.4 |
| `primary` | 151 | 369 | 2,886 | 624.0 |
| `secondary` | 378 | 980 | 7,051 | 1,300.8 |
| `tertiary` | 1,424 | 2,629 | 19,521 | 3,124.0 |
| all | 1,985 | 4,060 | 29,959 | 5,163.2 |

**Places.**

- `municipalities`: the 82, in the order of `outlines.json`, with its `code`, `name` and `part` unchanged.
- `boroughs`: the 19 boroughs of the City of Montréal, in the order of the City's file, each with two spellings.
  `name_source` is the file's field `NOM` unchanged: the file joins the parts of a compound name with a plain hyphen
  (« Côte-des-Neiges-Notre-Dame-de-Grâce ») and writes a straight apostrophe (« L'Île-Bizard-Sainte-Geneviève »).
  `name` is the name to show: the same as `name_source` for 13 boroughs, and for the six compound names the usual
  spelling, with an en dash (U+2013) between the parts and the hyphens inside a part kept: « Côte-des-Neiges–Notre-Dame-de-Grâce »,
  « Rosemont–La Petite-Patrie », « Villeray–Saint-Michel–Parc-Extension », « Mercier–Hochelaga-Maisonneuve »,
  « Rivière-des-Prairies–Pointe-aux-Trembles », « L'Île-Bizard–Sainte-Geneviève » (a table in `prep_roads.py`; the
  apostrophe stays straight). Replacing each en dash of `name` by a hyphen gives `name_source`. The boroughs
  are parts of the municipality of Montréal (code `66023`), which has a label point of its own among the 82.
- `point` is where to put the name: the centre of the largest circle that fits inside the largest land part of the
  polygon (the polygon less the water of `outlines.json`). It is inside the polygon in both outline files and in no
  water polygon of either; a borough's point is inside the borough and inside the polygon of code `66023`. The
  smallest circles: 164 m (L'Île-Dorval) among the municipalities, 742 m (Outremont) among the boroughs.

**`fr`** (the last key, section 0): the French of `credit.roads`. `credit.boroughs` is the French title of the
City's file and has no other form.

## 6. `underlay/` (from `prep_underlay.py`): the optional satellite image under the map of dots

A folder, not a file: `static/data/underlay/`. The image is on by default since December 14, 2026 (a switch on the map;
the choice is kept in the address, `sat=`, and in the browser). The app fetches nothing of it before the first picture of
dots, nor while it is switched off; then `underlay.json` and the 40 m image, and, from 30 m a pixel and closer, the 20 m tiles
the view shows, and from 15 m a pixel and closer its 10 m tiles as well. 14,028,412 bytes in all: `u40.webp` 1,030,758;
the 110 tiles at 20 m 3,351,524 together; the 399 tiles at 10 m 9,636,624 together; the JSON 9,506.

```
underlay/underlay.json
underlay/u40.webp                 one image, 40 m a pixel, 2,604 x 2,352 pixels
underlay/t20/<col>_<row>.webp     110 tiles, 20 m a pixel, 512 x 512 pixels (the last column 88 wide, the last row 96 high)
underlay/t10/<col>_<row>.webp     399 tiles, 10 m a pixel, 512 x 512 pixels (the last column 176 wide, the last row 192 high)
```

**The images.** WebP, lossy (quality 90), three colours, no transparency. EPSG:32188, **north up** (the first row of
pixels is the northern edge of the rectangle, the first column its western edge): the app turns the map itself.
**The pixels are already lightened toward white**: each colour value `v` (0 to 255) is stored as
`v + (255 - v) x lightening`, with `lightening` 0.7, so no stored value is under 178 (less the coding's error). A
decoder draws them as they are. WebP was chosen over JPEG by size on the lightened image (at the same setting
names, 56 to 70 % of the bytes) and because every browser that gives the app the WebGL 2 context it needs also
decodes WebP (Chrome 32, Firefox 65, Safari 14 and later).

**The rectangle** is the bounds of the 82 together (`outlines_fine.json`) plus 5 km, grown to whole multiples of
80 m, so that pixels of 10, 20 and 40 m share their edges: 104.16 x 94.08 km. Every pixel of it has an image
(`pixels_without_image` is 0; the program stops otherwise), so the files carry no mask: where the image ends
(the rectangle's edge) the app feathers it into its own ground colours by a rule of its own, from the rectangle.

**The tiles.** Two levels on the same rectangle: 20 m a pixel (the mean of 4 pixels of the mosaic) and 10 m a pixel
(the mosaic's own pixels: the satellite's 10 m pixels warped to EPSG:32188). A tile (`col`, `row`) of the 20 m level covers, in metres, `x`
from `rectangle[0] + col x 10240` and `y` down from `rectangle[3] - row x 10240`; of the 10 m level, the same with
5120, so that 10 m tile (`col`, `row`) lies inside 20 m tile (`col / 2`, `row / 2`, whole division); its width and height in pixels are in `tiles` (512, or less on the last column and
the last row: the tiles are not padded). Every tile of the grid exists.

```
{ "format": "greater-montreal-vehicles/underlay/1", "signature", "what",
  "credit": "Contains modified Copernicus Sentinel data 2026",        must be shown wherever the image is drawn
  "terms":  "Legal Notice on the use of Copernicus Sentinel Data and Service Information",
  "source",                                              a sentence for people
  "scenes": ["S2B_18TWR_20260603_0_L2A", "S2B_18TXR_20260603_0_L2A"],  the Sentinel-2 scenes, the preferred one first
  "date": "2026-06-03",                                  the day of the image
  "crs": "EPSG:32188", "units": "metre",
  "rectangle": [xmin, ymin, xmax, ymax],                 whole metres; y grows to the north
  "rectangle_rule", "orientation",                       sentences for people
  "image_format": "webp", "quality": 90,
  "lightening": 0.7, "lightening_rule",
  "resampling",                                          a sentence: warped at 10 m (cubic), then means of 4 or 16 pixels (none at 10 m)
  "pixels_without_image": 0,                             pixels of the rectangle outside every image
  "pixels_black_in_the_images": 2,                       pixels inside an image that are 0 in all three colours
  "u40": { "file": "u40.webp", "metres_per_pixel": 40, "width": 2604, "height": 2352, "bytes" },
  "t20": { "name": "t20/{col}_{row}.webp",               replace {col} and {row}
           "metres_per_pixel": 20, "tile_pixels": 512,
           "width": 5208, "height": 4704,                the whole level, in pixels
           "columns": 11, "rows": 10, "origin",
           "tiles": [ [col, row, width, height], … ],    the tiles that exist (all 110), row by row
           "bytes" },                                    of the 110 files together
  "t10": { the same fields: "name": "t10/{col}_{row}.webp", "metres_per_pixel": 10, "tile_pixels": 512,
           "width": 10416, "height": 9408, "columns": 21, "rows": 19, "origin",
           "tiles": [ … ],                                all 399, row by row
           "bytes",                                      of the 399 files together
           "quality": 90 } }                             of this level's files (the program's --quality-t10)
```

In Rust: `rectangle: [f64; 4]`, `tiles: Vec<[u32; 4]>`, the sizes `u32`, `lightening: f64` (`src/map/underlay.rs`
reads only what it draws with).
