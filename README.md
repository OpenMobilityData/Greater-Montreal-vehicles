# Cars in Greater Montréal, 1899–2025

One dot for every motor vehicle registered in the 82 municipalities of the Communauté métropolitaine de Montréal,
year by year from 1899 to 2025.

**https://autos.openmobilitydata.ca**

An application for the browser, in English and French, with four tabs: Map, Density, Charts, Method. It shows
registered motor vehicles of every kind at the end of the year, as shown in the video « Cars in Greater Montréal,
1899–2025 »: the figures are counts of registered motor vehicles of every kind (automobiles, trucks, motorcycles and
others), at the end of the year.

[Français](#français)

## What is shown, and what is not

The application's own lines, as it shows them:

- **one dot = one vehicle**; **the position of a dot is an illustration**, not an observation. A registration gives
  a vehicle’s place as its owner’s address (for a business, a head office or a branch), not where the vehicle is
  kept, driven or parked, and the open data give no address at all.
- The dots are placed by a model: each residence weighted by its dwellings × the modelled automobiles per household
  of its census dissemination area; a unit used from its year of construction on. The application holds the dots as
  counts by 50 m cell. Its files hold no coordinate of a dot or of a building: only cell indices, mask bits, years,
  classes and counts. Each dot is drawn at a random place inside its cell.
- In the years to 2025 the number shown is a published count where one was found, and elsewhere an estimate from
  counts of larger areas or an interpolation between counts. **An interpolated value is a model, not a count and
  never a forecast.**
- « The 82 » means the 82 municipalities of the Communauté métropolitaine de Montréal: the island of Montréal
  (16 municipalities), Laval and the 65 others, called « the ring ». The three are never added without being named.
  The ring: the municipalities themselves are counted only in 2011–2024.
- From the end of 2011, each dot’s colour shows its vehicle’s fuel (three classes). Fuel is recorded vehicle by
  vehicle only from 2017. Which dot carries which class is drawn at random; a cluster of one colour in a close view
  means nothing.
- The markers: historical events and openings of autoroutes are shown « for orientation only »; none is offered as
  a cause of anything in the curve.
- The autoroutes: the motorway lines inside the 82 municipalities, each piece drawn from the year it opened.
- **After 2025: a model**, a separate mode, off by default, with this line on every year: « A model of how long the
  vehicles under 40 years of age registered at the end of 2025 would stay registered if none were added, each
  leaving the picture at 40 at the latest: not a forecast of the fleet. » It leaves out every vehicle registered
  after 2025; it says nothing of the size of the future fleet.
- The density view carries two lines: « vehicles by the address of registration: not traffic, not parked cars » and
  « a model below the municipality; before 2011 the placement is modelled from building age ».
- The satellite image that can be switched on under the map is of one day, June 3, 2026: under the dots of any year
  it shows the ground of that day.

The Method tab gives the status of each value, the sources and the limits in short.

## Method pages

The method pages of the three videos give the detail. They are in the public repository
[OpenMobilityData/Quebec-vehicle-registrations](https://github.com/OpenMobilityData/Quebec-vehicle-registrations),
which also holds every public table behind the figures:

- [Cars in Greater Montréal, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-greater-montreal-1899-2025)
- [Cars in Montréal and Laval, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-montreal-and-laval-1899-2025)
- [Cars in Montréal, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-montreal-1899-2025)

## Build and run

The application is written in Rust (Leptos, client-side), compiled to WebAssembly with
[Trunk](https://trunkrs.dev), and draws the map with WebGL 2. Everything comes from the page's own origin: no font,
no tile, no script from elsewhere, no key.

You need Rust with the `wasm32-unknown-unknown` target, and Trunk (built here with Rust 1.100.1 and Trunk 0.22.2):

```
rustup target add wasm32-unknown-unknown
trunk serve                              # builds, serves the app locally and rebuilds on a change
trunk build --release                    # the build, in dist/
cargo test --lib -- --test-threads=1     # the native tests
```

The native tests read the data files of `static/data/`: among other things, the app's own decoder must find the
public values at every year end. Run them one at a time, as written above (run in parallel, one test of the French
table has failed now and then).

`scripts/deploy.sh` builds the site and publishes it to the `gh-pages` branch, from which GitHub Pages serves it;
`scripts/deploy.sh --dry-run` builds and checks only.

The icon (`static/favicon.svg`, `static/apple-touch-icon.png`) is drawn by `scripts/make_icons.py`. The picture shown
with a link to the application on a social network (`static/preview.png`, 1200 × 630) is made by
`scripts/make_preview.py` from a picture saved by the application itself (the Map at the end of 2025, satellite image
off). Both programs need Pillow. The picture shows the municipal outlines (adapted from Statistics Canada, see Credits)
and lines from OpenStreetMap (© OpenStreetMap contributors).

## The data files

All in `static/data/`, generated by the programs of `prep/`, never edited by hand. Their exact structure:
[`prep/FORMAT.md`](prep/FORMAT.md) and [`prep/FORMAT_GRID.md`](prep/FORMAT_GRID.md). Licences and the lines to
reproduce, file by file: [`LICENSE-DATA.md`](LICENSE-DATA.md).

| File | Bytes (gzip) | What it holds | Source | Licence or terms |
|---|---|---|---|---|
| `values.json` | 197,064 (55,839) | each year 1899–2025 for the island of Montréal, Laval, the ring and the 82 together, with the status of each value; vehicles by municipality (2011–2024); fuel classes (2011–2025); the model after 2025 in a key of its own, with a scenario of vehicles added after 2025 (a scenario, not a forecast); vehicles per 1,000 residents | the public tables of OpenMobilityData/Quebec-vehicle-registrations, copied cell by cell; the scenario from `prep/sources/additions_scenario_2026_2066.csv` | CC BY 4.0 |
| `markers.json` | 9,349 (2,253) | the 39 markers, English and French, with the note « for orientation only » | the video's own tables (`prep/sources/`) | see `LICENSE-DATA.md` |
| `highways.json` | 73,631 (19,165) | the motorway lines inside the 82, in 98 pieces, each with the year from which it is drawn, the source of the year and its status | lines: OpenStreetMap; years: `prep/sources/highway_sections_public.csv` | ODbL; © OpenStreetMap contributors |
| `outlines.json` | 272,668 (106,925) | the 82 municipal outlines, their union, the outside and the water, at 25 m (first load) | Statistics Canada, 2021 Census, boundary files: census subdivisions; water: OpenStreetMap | Statistics Canada's notice; water ODbL |
| `outlines_fine.json` | 754,979 (281,327) | the same at 5 m (zoomed in) | the same | the same |
| `grid.bin.gz` | 2,622,486 | the dots of the picture from 1899 to 2025 as counts by 50 m cell | tables that are not published (see below) | CC BY 4.0 |
| `model_2026_2066.bin.gz` | 1,607,830 | the model after 2025, loaded only when that mode is switched on | the same | CC BY 4.0 |
| `roads.json` | 421,934 (137,106) | for the close zoom: the main roads inside the 82 with their names; a label point for each of the 82 municipalities and of Montréal's 19 boroughs | OpenStreetMap; Ville de Montréal, Limites administratives de l'agglomération de Montréal | ODbL; © OpenStreetMap contributors; borough names CC BY 4.0 |
| `underlay/` | 14,028,391 in 511 files | the satellite image under the map of dots (a switch, on by default, fetched after the first picture): one image at 40 m a pixel, 110 tiles at 20 m a pixel and 399 tiles at 10 m a pixel (9,636,624 bytes, fetched only for the close views looked at), lightened toward white | Copernicus Sentinel-2, images of June 3, 2026 | Legal Notice on the use of Copernicus Sentinel Data and Service Information |

The two `.gz` files are already compressed. The page, the program and the first four files above are read before
the first picture; the grid of dots after it; the finer outlines and the roads later; the model and the satellite image only when
they are switched on.

## How the data files are made, and the tests

[`prep/README.md`](prep/README.md) lists every program, its inputs and its test. The programs are Python; none
downloads anything, and none has a built-in path outside this repository: every outside input is an argument.

Inputs that are in a public repository or in this one: the tables of OpenMobilityData/Quebec-vehicle-registrations;
the tables of `prep/sources/` (the markers, the public table of the 98 autoroute pieces, the French of the texts).

Inputs that are public but not in a repository: Statistics Canada's 2021 Census boundary file of census
subdivisions; an OpenStreetMap extract that covers the 82 (the file used is Geofabrik's Québec extract of November
11, 2026); the Ville de Montréal's file « Limites administratives de l'agglomération de Montréal »; two Copernicus
Sentinel-2 true-colour images of June 3, 2026.

**What cannot be rebuilt from public files:** `grid.bin.gz` and `model_2026_2066.bin.gz` are built from tables
that are NOT published (the dot layer: one row for each life of a dot, with a modelled position; its class events;
the model's exits). Their test needs only the two files and the public repository: it checks that both files decode
completely, that they hold nothing but their tables, and that the decoded counts equal the public tables.

The tests are plain Python programs (no test framework); each prints one line per check:

```
python prep/tests/test_values.py   --qvr QVR
python prep/tests/test_markers.py
python prep/tests/test_highways.py
python prep/tests/test_outlines.py --municipalities MUNICIPALITIES
python prep/tests/test_roads.py    --osm OSM_EXTRACT --boroughs BOROUGHS
python prep/tests/test_underlay.py --tci TCI_1 TCI_2
python prep/tests/test_grid.py     --qvr QVR
```

`QVR` is a clone of OpenMobilityData/Quebec-vehicle-registrations; the other placeholders are explained in
`prep/README.md`.

## Browsers

The application needs WebGL 2; without it, it shows the municipalities without the dots and the autoroutes.

What was actually tried: Chrome on macOS, throughout. Safari was tried once, on an early version of the application. Firefox was not
tried. No phone was tried: phone-sized windows were checked in Chrome on a desktop only.

## Licences

- Program code: MIT ([`LICENSE`](LICENSE)).
- Data files: [`LICENSE-DATA.md`](LICENSE-DATA.md): CC BY 4.0 for the values, the grid, the model after 2025, the
  markers and the table of the autoroutes' years; ODbL
  for the autoroute and road lines; Statistics Canada's notice for the municipal outlines; the Copernicus notice for
  the satellite image. A file made from a source's open data keeps that source's licence or terms; this repository
  adds none of its own to it.
- The line to reproduce with the CC BY 4.0 files: OpenMobilityData MTL, Cars in Greater Montréal, 1899–2025,
  https://autos.openmobilitydata.ca

## Credits

- Map data © OpenStreetMap contributors (ODbL): water, autoroute lines, main roads and their names.
- Adapted from Statistics Canada, 2021 Census – Boundary files (census subdivisions), 2021. This does not constitute
  an endorsement by Statistics Canada of this product.
- Contains modified Copernicus Sentinel data 2026.
- Société de l’assurance automobile du Québec (SAAQ), vehicles in circulation: open data, 2011–2022 (CC BY 4.0);
  SAAQ, vehicle files of 2023–2024, released under the Act, file 03.06.34729; SAAQ, published tables of 2023–2025,
  released under the Act, file 03.06.35334.
- Historical yearbooks and federal reports: Québec, Annuaire statistique; Dominion Bureau of Statistics; Régie de
  l’assurance automobile du Québec (cited on the method pages).
- Québec’s and Montréal’s property assessment rolls, for the model of the dots (CC BY 4.0).
- Ville de Montréal, Limites administratives de l'agglomération de Montréal (CC BY 4.0): the names of Montréal's
  boroughs.

---

## Français

**L’automobile dans le Grand Montréal, 1899–2025**

Un point pour chaque véhicule à moteur immatriculé dans les 82 municipalités de la Communauté métropolitaine de
Montréal, année par année, de 1899 à 2025.

**https://autos.openmobilitydata.ca**

Les chiffres sont des dénombrements de véhicules à moteur immatriculés de toutes catégories (automobiles, camions,
motocyclettes et autres), à la fin de l’année.

### Ce que montre la carte

- **un point = un véhicule** ; **la position de chaque point est illustrative** : c’est une illustration, non une
  observation. Une immatriculation situe un véhicule à l’adresse de son propriétaire (pour une entreprise, un siège
  social ou une succursale), non là où le véhicule est gardé, conduit ou stationné, et les données ouvertes ne
  donnent aucune adresse.
- Les points sont placés par un modèle : chaque résidence est pondérée par ses logements × les automobiles par
  ménage modélisées pour son aire de diffusion du recensement ; une unité est utilisée à partir de son année de
  construction. Cette application conserve les points sous forme de nombres par cellule de 50 m. Ses fichiers ne
  contiennent aucune coordonnée d’un point ni d’un bâtiment : seulement des indices de cellule, des bits de masque,
  des années, des catégories et des nombres.
- Jusqu’en 2025, le nombre affiché est un nombre publié là où un tel nombre a été trouvé, et ailleurs une estimation
  tirée de dénombrements de territoires plus vastes ou une interpolation entre des dénombrements. **Une valeur
  interpolée est un modèle, non un dénombrement, et jamais une prévision.**
- « Les 82 » désigne les 82 municipalités de la Communauté métropolitaine de Montréal : l’île de Montréal
  (16 municipalités), Laval et « la couronne » : les 65 municipalités hors de l’île de Montréal et de Laval. Les
  trois ne sont jamais additionnées sans être nommées.
- À partir de la fin de 2011, la couleur de chaque point indique le carburant de son véhicule (trois catégories).
  Le point qui porte chaque catégorie est tiré au hasard ; un amas d’une même couleur dans une vue rapprochée ne
  signifie rien.
- Les repères : les événements historiques et les ouvertures d’autoroutes sont indiqués « à titre de repères
  seulement » ; aucun n’est présenté comme la cause de quoi que ce soit dans la courbe.
- Les autoroutes : le tracé des autoroutes à l’intérieur des 82 municipalités, chaque tronçon étant dessiné à
  partir de l’année de son ouverture.
- **Après 2025 : un modèle.** « Un modèle de la durée pendant laquelle les véhicules de moins de 40 ans immatriculés
  à la fin de 2025 le resteraient si aucun n'était ajouté, chacun quittant la carte à 40 ans au plus tard : ce n'est
  pas une prévision du parc de véhicules. » Il laisse de côté tout véhicule immatriculé après 2025 ; il ne dit rien
  de la taille du parc futur.
- La vue de densité : « véhicules selon l’adresse d’immatriculation : ni la circulation, ni les voitures
  stationnées » ; « un modèle à l’intérieur de la municipalité ; avant 2011, la répartition est modélisée d’après
  l’âge des bâtiments ».
- L’image satellite que l’on peut activer sous la carte est d’un seul jour, le 3 juin 2026 : sous les points de
  n’importe quelle année, elle montre le sol de ce jour-là.

### Pages de méthode (en anglais)

Les pages de méthode des trois vidéos donnent le détail.

- [L’automobile dans le Grand Montréal, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-greater-montreal-1899-2025)
- [L’automobile à Montréal et à Laval, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-montreal-and-laval-1899-2025)
- [L’automobile à Montréal, 1899–2025](https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/video-cars-in-montreal-1899-2025)

### Sources et licences

| Source | Licence ou conditions |
|---|---|
| Société de l’assurance automobile du Québec (SAAQ), véhicules en circulation : données ouvertes, 2011–2022 | CC BY 4.0 |
| SAAQ, fichiers de véhicules de 2023–2024 | obtenus en vertu de la Loi sur l’accès, dossier 03.06.34729 |
| SAAQ, tableaux publiés de 2023–2025 | obtenus en vertu de la Loi sur l’accès, dossier 03.06.35334 |
| Annuaires historiques et rapports fédéraux : Québec, Annuaire statistique ; Bureau fédéral de la statistique ; Régie de l’assurance automobile du Québec | cités dans les pages de méthode |
| Rôles d’évaluation foncière du Québec et de Montréal, pour le modèle des points | CC BY 4.0 |
| OpenStreetMap : eau et tracé des autoroutes | ODbL ; données cartographiques © les contributeurs d’OpenStreetMap |
| Limites municipales | Adapté de Statistique Canada, Recensement de 2021 – Fichiers des limites (subdivisions de recensement), 2021. Cela ne constitue pas une approbation de ce produit par Statistique Canada. |
| Image satellite sous la carte, lorsqu’elle est activée : Copernicus Sentinel-2, images du 3 juin 2026, éclaircies | Legal Notice on the use of Copernicus Sentinel Data and Service Information. Contains modified Copernicus Sentinel data 2026 |
| Noms des arrondissements de Montréal | Ville de Montréal, Limites administratives de l'agglomération de Montréal (CC BY 4.0) |

---

OpenMobilityData MTL
