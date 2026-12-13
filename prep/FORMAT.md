# The data files of `static/data/`: exact structure

Five JSON files, UTF-8, written compact (no spaces), one object each, ending with a line feed. They are generated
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
      "share_remaining_pct", "share_left_pct": [f64; 42], "source" } }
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

## 2. `markers.json` (from `prep_markers.py`)

```
{ "format", "signature", "what",
  "note": { "en": "for orientation only", "fr": "à titre de repères seulement" },
  "time_unit", "sources": { "en", "fr", "columns" },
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
- `flag` (in Rust: `Option<String>`, absent when the table's cell is empty) marks a piece of a structure that was
  realigned: the line is today's alignment, drawn from the year the crossing first opened. Four texts: « Champlain
  Bridge: realigned; today's alignment drawn from the first opening » (6 pieces), « Turcot interchange (within 1 km
  of the A-15 / route 136 meeting): realigned; today's alignment drawn from the first opening » (3), « Île-aux-Tourtes
  bridge: realigned; … » (1), « Île-des-Sœurs bridge: realigned; … » (1). Show it with the piece's year.
- `status` is one of five texts: « Répertoire, read on the page » (76 pieces), « press of the day, read on the
  page » (13), « announced in the press of the day; the opening not checked » (1), « provisional, press check
  pending » (1), « year of the adjoining section » (7).
- `length_km` is the table's length of the piece: half the sum of the two carriageways where the road is divided.
  It is **not** the length of `lines` (both carriageways are drawn). To state the length of the network at a date,
  add `length_km` over the pieces shown.
- `lines` are simplified with a tolerance of 3 m.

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
