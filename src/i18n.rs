//! The interface's own words, in English and French.
//!
//! Every string of the interface is a field of `T`, with one constant for
//! each language; a view reads `lang.t().field`. The French table starts as a
//! copy of the English one (`..EN`): a string that is not yet written in
//! French falls back to English, and writing it is one line in `FR`.
//!
//! Texts that state a fact about the data (the status of a year, the names of
//! the fuel classes, the name of a territory) are NOT here: they come from
//! `static/data/values.json`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// The language of the browser: French if it starts with « fr ».
    pub fn from_browser() -> Self {
        let lang = web_sys::window().and_then(|w| w.navigator().language()).unwrap_or_default();
        if lang.to_lowercase().starts_with("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::En => Self::Fr,
            Self::Fr => Self::En,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Fr => "FR",
        }
    }

    pub fn t(self) -> &'static T {
        match self {
            Self::En => &EN,
            Self::Fr => &FR,
        }
    }
}

/// The signature of the app; the same in both languages.
pub const SIGNATURE: &str = "OpenMobilityData MTL";

#[derive(Clone, Copy)]
pub struct T {
    // Header
    /// The title of the app (the title of the video).
    pub title: &'static str,
    /// Before the year: « end of 1958 ».
    pub end_of: &'static str,
    /// Between groups of three digits of a number.
    pub thousands: &'static str,
    /// The button that changes the language (names the other language).
    pub switch_language: &'static str,

    // Controls
    pub play: &'static str,
    pub pause: &'static str,
    pub previous_year: &'static str,
    pub next_year: &'static str,
    /// The name of the slider, for screen readers.
    pub year_slider: &'static str,

    // Legend (two fixed lines of the brief)
    pub one_dot_one_vehicle: &'static str,
    pub position_is_illustration: &'static str,
    pub north: &'static str,
    pub unit_m: &'static str,
    pub unit_km: &'static str,
    /// The name of the legend, for screen readers.
    pub legend: &'static str,

    // Loading
    pub loading_dots: &'static str,
    pub dots_failed: &'static str,
    pub no_webgl: &'static str,
    /// The name of the map, for screen readers.
    pub map_label: &'static str,

    // The panel of a selection (a tap on the map)
    /// Between the whole part and the decimals of a number.
    pub decimal: &'static str,
    pub close: &'static str,
    pub municipality: &'static str,
    pub autoroute_piece: &'static str,
    pub route_numbers: &'static str,
    pub year_opened: &'static str,
    pub source_of_year: &'static str,
    pub status: &'static str,
    pub source: &'static str,
    /// Where the public table has no count for a municipality in a year.
    pub no_count_this_year: &'static str,
    /// Before the first and last year of the counts by municipality:
    /// « counts by municipality exist only for 2011–2024 ».
    pub counts_by_municipality_only_for: &'static str,
    /// The name of the panel, for screen readers.
    pub selection: &'static str,

    // The markers
    /// The name of the markers' panel, for screen readers.
    pub markers: &'static str,
    /// The button that opens the whole list in a narrow window.
    pub all_markers: &'static str,

    // The model after 2025
    /// The switch of the mode.
    pub model_switch: &'static str,
    /// Under the number of the header in the mode.
    pub model_count_label: &'static str,
    pub loading_model: &'static str,
    pub model_failed: &'static str,

    // The tabs
    pub tab_map: &'static str,
    pub tab_density: &'static str,
    pub tab_charts: &'static str,
    pub tab_method: &'static str,
    /// The name of the row of tabs, for screen readers.
    pub tabs_label: &'static str,

    // The panel of a selection: its short lines (PROPOSED texts)
    /// The source of a municipal count to the last year of the open data.
    pub src_muni_open: &'static str,
    /// The source of a municipal count of the later years.
    pub src_muni_released: &'static str,
    /// Before the link to the Method tab, for the value of a part.
    pub src_part_lead: &'static str,
    /// Before the link to the Method tab, for the fuel classes.
    pub src_fuel_lead: &'static str,
    /// The heading of the fuel classes of a unit.
    pub fuel_heading: &'static str,

    // The charts (their words about the data are PROPOSED texts)
    pub chart_a_title: &'static str,
    pub chart_b_title: &'static str,
    pub chart_c_title: &'static str,
    pub chart_d_title: &'static str,
    /// After what is counted: « … at the end of the year ».
    pub at_year_end: &'static str,
    pub scale: &'static str,
    pub scale_linear: &'static str,
    pub scale_log: &'static str,
    /// Beside the dotted style of the long record.
    pub model_not_forecast: &'static str,
    /// How the styles are laid along a line.
    pub segment_rule: &'static str,
    pub log_zero_note: &'static str,
    /// What the fuel chart draws, before the name of the part.
    pub share_of_all: &'static str,
    /// What the read-out of the fuel chart gives.
    pub fuel_counts_note: &'static str,
    /// The name of the choice of a part, of a table (screen readers).
    pub part_label: &'static str,
    pub table_label: &'static str,
    /// The source line of the long record, before the link's word.
    pub src_counts: &'static str,
    /// Before the path of a public table.
    pub src_table_lead: &'static str,
    /// The source line of the model after 2025, before the link's word.
    pub src_model_lead: &'static str,
    /// Around the number of vehicles left out of the model: « … at the end of 2025, 14,568, … ».
    pub left_out_a: &'static str,
    pub left_out_b: &'static str,
    pub export_png: &'static str,
    /// In the read-out before a year is pointed at.
    pub chart_hint: &'static str,
    /// After a number of thousands or of millions on an axis.
    pub thousand_suffix: &'static str,
    pub million_suffix: &'static str,
    pub version: &'static str,
    /// The labels of the columns of rates of the per-1,000 chart, keyed on
    /// the column's name in the public table (the name, the label). The last
    /// is not ruled yet: it is the column's own name with spaces.
    pub rate_labels: [(&'static str, &'static str); 7],
    /// The map without WebGL 2: under the note.
    pub fallback_note: &'static str,

    // The density view
    /// The unit of its levels.
    pub density_unit: &'static str,
    /// The two lines shown on the view, always (fixed wording).
    pub density_line_1: &'static str,
    pub density_line_2: &'static str,
    /// How the terraces are cut and drawn (PROPOSED text).
    pub density_steps: &'static str,
    /// In the years of the model after 2025 (PROPOSED text).
    pub density_model_note: &'static str,
    /// The name of the view, for screen readers.
    pub density_label: &'static str,

    /// How the density view is turned and moved (PROPOSED text).
    pub density_turn_hint: &'static str,

    // The buttons over the view
    /// The name of the group of buttons, for screen readers.
    pub tools_label: &'static str,
    /// The two buttons that make a picture of the view (fixed labels).
    pub copy_image: &'static str,
    pub save_image: &'static str,
    /// The title of the copy button where the page is not a secure one (fixed wording).
    pub copy_needs_secure: &'static str,
    /// The same where the browser cannot copy a picture.
    pub copy_missing: &'static str,
    /// In place of « Copy image » for a moment, after the click.
    pub image_copied: &'static str,
    pub image_not_copied: &'static str,
    /// The button that returns the density view to its first view.
    pub first_view: &'static str,

    // The credits of the roads and of the borough names
    /// The name of the line of credits on the map, for screen readers.
    pub credits_label: &'static str,

    // The satellite image under the map of dots (off by default)
    /// The switch, beside the picture buttons.
    pub satellite_switch: &'static str,

    /// The method view (PROPOSED texts).
    pub m: M,
}

/// The texts of the method view. Each is built from sentences of the public
/// method pages of the three videos and of `prep/FORMAT.md` and
/// `prep/FORMAT_GRID.md`, abridged; the numbers that go with them are read
/// from the data files when the view is shown.
#[derive(Clone, Copy)]
pub struct M {
    pub intro: &'static str,
    /// Before the links that end a section.
    pub pages_lead: &'static str,
    /// The titles of the three method pages (the titles of the videos).
    pub page_region: &'static str,
    pub page_islands: &'static str,
    pub page_island: &'static str,

    pub map_h: &'static str,
    pub map: [&'static str; 4],

    pub status_h: &'static str,
    pub status: [&'static str; 4],
    /// The table of the years by status.
    pub status_table: &'static str,
    pub col_territory: &'static str,
    pub col_status: &'static str,
    pub col_years: &'static str,
    pub col_drawn: &'static str,
    pub drawn_solid: &'static str,
    pub drawn_dashed: &'static str,
    pub drawn_dotted: &'static str,
    /// Under the table of the years by status: the year the chart and the
    /// video's line draw differently (PROPOSED text).
    pub status_1956: &'static str,

    pub dots_h: &'static str,
    pub dots: [&'static str; 5],
    /// The sentence on the dots that are not on land, exactly as ruled.
    pub dots_not_on_land: &'static str,

    pub fuel_h: &'static str,
    pub fuel: [&'static str; 5],
    pub col_period: &'static str,
    pub col_gives: &'static str,
    pub col_line: &'static str,

    pub model_h: &'static str,
    pub model: [&'static str; 5],
    /// Around the two numbers of the file: « … at the end of 2025, 14,568, are left out of the model entirely: the number shown becomes 2,562,510. »
    pub model_left_out_c: &'static str,

    pub roads_h: &'static str,
    pub roads: [&'static str; 3],
    /// Before the list of the statuses of the pieces, after their number.
    pub roads_pieces: &'static str,
    /// After the number of pieces of realigned structures.
    pub roads_realigned: &'static str,
    pub roads_lines: &'static str,

    pub markers_h: &'static str,
    pub markers: &'static str,

    /// The density view: its two fixed lines are `T::density_line_1` and
    /// `T::density_line_2`; then the sentence on the cut at the water (fixed
    /// wording).
    pub density_h: &'static str,
    pub density_cut: &'static str,
    /// What the credits of `roads.json` are for, in the table of sources.
    pub src_road_names: &'static str,
    pub src_borough_names: &'static str,

    pub sources_h: &'static str,
    pub col_source: &'static str,
    pub col_terms: &'static str,
    /// (the source, its licence or terms)
    pub sources: [(&'static str, &'static str); 8],
    pub tables_h: &'static str,
    /// After the file's own sentence on its paths.
    pub tables_own: &'static str,
    pub col_figures: &'static str,
    pub col_table: &'static str,
    /// The names of the figures in the table of paths.
    pub fig_values: &'static str,
    pub fig_municipal: &'static str,
    pub fig_fuel_municipal: &'static str,
    pub fig_fuel_part: &'static str,
    pub fig_model: &'static str,
    pub fig_rates: &'static str,
    pub fig_roads: &'static str,
    pub fig_markers: &'static str,

    pub limits_h: &'static str,
    pub limits: [&'static str; 14],

    pub sign_h: &'static str,
}

pub const EN: T = T {
    title: "Cars in Greater Montréal, 1899–2025",
    end_of: "end of",
    thousands: ",",
    switch_language: "Français",
    play: "Play",
    pause: "Pause",
    previous_year: "Previous year",
    next_year: "Next year",
    year_slider: "Year",
    one_dot_one_vehicle: "one dot = one vehicle",
    position_is_illustration: "the position of a dot is an illustration",
    north: "N",
    unit_m: "m",
    unit_km: "km",
    legend: "Legend",
    loading_dots: "Loading the dots…",
    dots_failed: "The dots could not be loaded.",
    no_webgl: "This browser cannot draw the map (WebGL 2 is not available).",
    map_label: "Map of the 82 municipalities",
    decimal: ".",
    close: "Close",
    municipality: "Municipality",
    autoroute_piece: "Autoroute piece",
    route_numbers: "Route numbers",
    year_opened: "Year opened",
    source_of_year: "Source of the year",
    status: "Status",
    source: "Source",
    no_count_this_year: "no count in the public table for this year",
    counts_by_municipality_only_for: "counts by municipality exist only for",
    selection: "Selection",
    markers: "Markers",
    all_markers: "All the markers of this time",
    model_switch: "After 2025: a model",
    model_count_label: "dots in the model’s picture",
    loading_model: "Loading the model…",
    model_failed: "The model could not be loaded.",
    tab_map: "Map",
    tab_density: "Density",
    tab_charts: "Charts",
    tab_method: "Method",
    tabs_label: "Views",
    src_muni_open: "SAAQ, vehicles in circulation: open data",
    src_muni_released: "SAAQ, files released under the Act (03.06.34729)",
    src_part_lead: "sources: see",
    src_fuel_lead: "SAAQ, fuel field of the vehicle files; see",
    fuel_heading: "vehicles by fuel class",
    chart_a_title: "The long record",
    chart_b_title: "Fuel classes",
    chart_c_title: "Vehicles per 1,000 residents",
    chart_d_title: "After 2025: the model",
    at_year_end: "at the end of the year",
    scale: "Scale",
    scale_linear: "linear",
    scale_log: "logarithmic",
    model_not_forecast: "an interpolated value is a model, not a count and never a forecast",
    segment_rule: "each year’s segment, from the year before, is drawn in that year’s style",
    log_zero_note: "on the logarithmic scale a value of 0 is not drawn",
    share_of_all: "share of all vehicles",
    fuel_counts_note: "read-out: the share, and the number of vehicles (an expected count, shown as a whole number)",
    part_label: "Part",
    table_label: "Table",
    src_counts: "Sources: Québec, Annuaire statistique; Dominion Bureau of Statistics; Régie de l’assurance automobile du Québec; Société de l’assurance automobile du Québec (open data 2011–2022, CC BY 4.0; tables released under the Act for 2023–2025, file 03.06.35334); see",
    src_table_lead: "Public table:",
    src_model_lead: "A model whose departure rates come only from the SAAQ’s vehicle-by-vehicle files of 2011 to 2024; see",
    left_out_a: "the vehicles already aged 40 or more at the end of",
    left_out_b: "are left out of the model",
    export_png: "Save as PNG",
    chart_hint: "point at the chart to read a year",
    thousand_suffix: "K",
    million_suffix: "M",
    version: "version",
    rate_labels: [
        ("all_vehicles_per_1000", "All vehicles"),
        ("automobiles_light_trucks_every_use_per_1000", "Automobiles and light trucks, every use"),
        ("automobiles_light_trucks_personal_use_per_1000", "Automobiles and light trucks, personal use"),
        ("automobiles_trucks_buses_per_1000", "Automobiles, trucks and buses (four wheels or more)"),
        ("context_regie_three_categories_per_1000", "Régie, three categories (context, not joined)"),
        ("context_regie_total_per_1000", "Régie, total (context, not joined)"),
        ("per_1000_residents", "Automobiles and light trucks, every use"),
    ],
    fallback_note: "The municipalities are shown without the dots and the autoroutes.",
    density_unit: "vehicles per km²",
    density_line_1: "vehicles by the address of registration: not traffic, not parked cars",
    density_line_2: "a model below the municipality; before 2011 the placement is modelled from building age",
    density_steps: "terraces at 250, then at every 1,000; heights to scale",
    density_model_note: "The model after 2025 is shown on the Map tab only: this view stays at the end of 2025.",
    density_label: "Density of registered vehicles over the 82 municipalities, as terraces",
    density_turn_hint: "drag to turn the view; two fingers, or the shift key, to move it",
    tools_label: "The view: its first view, and a picture of it",
    copy_image: "Copy image",
    save_image: "Save image",
    copy_needs_secure: "copying needs a secure page (https)",
    copy_missing: "this browser cannot copy a picture",
    image_copied: "Copied",
    image_not_copied: "Not copied",
    first_view: "First view",
    credits_label: "Credits of the roads and of the names",
    satellite_switch: "Satellite image",
    m: EN_M,
};

pub const EN_M: M = M {
    intro: "What this application shows and how it was made, in short. The method pages of the three videos give the detail.",
    pages_lead: "Method pages:",
    page_region: "Cars in Greater Montréal, 1899–2025",
    page_islands: "Cars in Montréal and Laval, 1899–2025",
    page_island: "Cars in Montréal, 1899–2025",

    map_h: "What the map shows",
    map: [
        "One dot for every motor vehicle registered in the 82 municipalities of the Communauté métropolitaine de Montréal, year by year from 1899 to 2025.",
        "The figures are counts of registered motor vehicles of every kind (automobiles, trucks, motorcycles and others), at the end of the year.",
        "« The 82 » means the 82 municipalities of the Communauté métropolitaine de Montréal: the island of Montréal (16 municipalities), Laval and the 65 others, called « the ring ». The three are never added without being named.",
        "A tap on a municipality shows its own count where the public table has one, and otherwise the value of its part with the status of the year. A tap on an autoroute shows the piece and the year from which it is drawn.",
    ],

    status_h: "The status of each value",
    status: [
        "In the years to 2025 the number shown is a published count where one was found, and elsewhere an estimate from counts of larger areas or an interpolation between counts.",
        "An interpolated value is a model, not a count and never a forecast.",
        "The ring: the municipalities themselves are counted only in 2011–2024. Every earlier figure for the ring comes from a larger printed unit cut down by a share, or is interpolated, or is scaled from the island’s figure.",
        "1943–1946: the federal reports print one row for the two islands; the split used for the dots is a model.",
    ],
    status_table: "The years by status, as the data file gives them",
    col_territory: "Territory",
    col_status: "Status",
    col_years: "Years",
    col_drawn: "On the chart",
    drawn_solid: "solid line",
    drawn_dashed: "dashed line",
    drawn_dotted: "dotted line",
    status_1956: "For 1956 the chart follows the public table’s status, an estimate from published counts of a larger area; the video’s line draws that year as an interpolated value.",

    dots_h: "Where the dots are",
    dots: [
        "Each dot stands for one registered vehicle. Its position is illustrative: the position of a dot is an illustration, not an observation.",
        "A registration gives a vehicle’s place as its owner’s address (for a business, a head office or a branch), not where the vehicle is kept, driven or parked, and the open data give no address at all.",
        "The dots are placed by a model: each residence weighted by its dwellings × the modelled automobiles per household of its census dissemination area; a unit used from its year of construction on.",
        "This application holds the dots as counts by 50 m cell. Its files hold no coordinate of a dot or of a building: only cell indices, mask bits, years, classes and counts.",
        "Each dot is drawn at a random place inside its cell, inside the sub-cells its mask allows; the picture differs dot by dot from one visit to the next, not in the count of dots in any cell.",
    ],
    dots_not_on_land: "With the positions drawn in a test, 313 of the 2,577,078 dots of the end of 2025 fell on water or outside the 82; 185 of them at one place in Oka, where the model puts 231 vehicles on a strip of land about 4 m wide.",

    fuel_h: "The fuel classes",
    fuel: [
        "From the end of 2011, each dot’s colour shows its vehicle’s fuel (three classes). Plug-in hybrids are with the hybrids; hydrogen vehicles are in the third class.",
        "Fuel is recorded vehicle by vehicle only from 2017. No vehicle-by-vehicle file before 2011 was found in the sources read.",
        "Only the counts are fixed by the data: in each municipality, at each year end, the number of dots of each class. Which dot carries which class is drawn at random; a cluster of one colour in a close view means nothing.",
        "The figures shown come from the public table of vehicles; the dots take each municipality’s shares, so their class counts differ from the table by up to 410 in a year.",
        "What gives each municipality’s counts by class, period by period:",
    ],
    col_period: "Years",
    col_gives: "What gives the counts by class",
    col_line: "Status line",

    model_h: "After 2025",
    model: [
        "This is not a forecast of how many vehicles there will be. Every vehicle registered after 2025 is left out: the model shows how long the vehicles already registered at the end of 2025 would stay, nothing else.",
        "A vehicle leaves the picture when the model retires it or when it reaches 40 years of age, whichever comes first. The age of 40 is a rule for the picture, chosen after the first results were seen.",
        "The departure rates come only from the SAAQ’s vehicle-by-vehicle files of 2011 to 2024.",
        "The method failed the test fixed before its use: fitted on 2011→2019 it retired vehicles too fast after 2019.",
        "The vehicles already aged 40 or more at the end of",
    ],
    model_left_out_c: "are left out of the model entirely: the number shown becomes",

    roads_h: "The autoroutes",
    roads: [
        "The motorway lines inside the 82 municipalities, each piece drawn from the year it opened.",
        "The year of each piece: the ministry’s Répertoire des autoroutes du Québec; a press report of the day read on the page overrides it, an announcement does not.",
        "A piece of a structure that was realigned is drawn on today’s alignment, from the year the crossing first opened.",
    ],
    roads_pieces: "pieces, by the status of their year:",
    roads_realigned: "pieces are of a realigned structure.",
    roads_lines: "Lines: © OpenStreetMap contributors (ODbL).",

    markers_h: "The markers",
    markers: "Historical events and openings of autoroutes are shown « for orientation only »; none is offered as a cause of anything in the curve.",

    density_h: "The density view",
    density_cut: "the smoothed surface is cut at the water: 3 to 5 % of it falls on water or outside the 82 and is not shown",
    src_road_names: "Main roads and their names, on zooming in",
    src_borough_names: "Names of Montréal’s boroughs",

    sources_h: "Sources and licences",
    col_source: "Source",
    col_terms: "Licence or terms",
    sources: [
        ("Société de l’assurance automobile du Québec (SAAQ), vehicles in circulation: open data, 2011–2022", "CC BY 4.0"),
        ("SAAQ, vehicle files of 2023–2024", "released under the Act, file 03.06.34729"),
        ("SAAQ, published tables of 2023–2025", "released under the Act, file 03.06.35334"),
        ("Historical yearbooks and federal reports: Québec, Annuaire statistique; Dominion Bureau of Statistics; Régie de l’assurance automobile du Québec", "cited on the method pages"),
        ("Québec’s and Montréal’s property assessment rolls, for the model of the dots", "CC BY 4.0"),
        ("OpenStreetMap: water and autoroute lines", "ODbL; map data © OpenStreetMap contributors"),
        ("Municipal outlines", "Adapted from Statistics Canada, 2021 Census – Boundary files (census subdivisions), 2021. This does not constitute an endorsement by Statistics Canada of this product."),
        // PROPOSED text (the seventh review copy); a native test compares it with the underlay's own file
        ("Satellite image under the map, when it is switched on: Copernicus Sentinel-2, images of June 3, 2026, lightened", "Legal Notice on the use of Copernicus Sentinel Data and Service Information. Contains modified Copernicus Sentinel data 2026"),
    ],
    tables_h: "The public tables behind the figures",
    tables_own: "The tables of the autoroutes and of the markers are inside this application’s repository.",
    col_figures: "Figures",
    col_table: "Table and columns",
    fig_values: "the values by year",
    fig_municipal: "the counts by municipality",
    fig_fuel_municipal: "the fuel classes by municipality",
    fig_fuel_part: "the fuel classes by part",
    fig_model: "the model after 2025",
    fig_rates: "vehicles per 1,000 residents",
    fig_roads: "the autoroutes",
    fig_markers: "the markers",

    limits_h: "Limits",
    limits: [
        "Outside the island of Montréal and Laval the municipalities themselves are counted only in 2011–2024; before 2011 the ring’s part is an estimate from counts of a larger area or interpolated or scaled from the island, and its 2025 figure is an estimate.",
        "1960–1979 and 1989–1997 are interpolated: the values carry no information on the shape of the growth in those years.",
        "One census year (2021) and one year of counts (2024) are carried back over 125 years.",
        "On the island the dots are shared among the 16 municipalities by postal area and dwellings, not by municipality, so a municipality’s dots can differ from its count.",
        "The household model predicts registered automobiles, not vehicles in use. The close views show a density of dots, never a count of parked cars.",
        "Where a postal area has more registered vehicles than its households account for, the excess is placed inside the outlines of that area’s non-residential buildings: in Old Montréal this puts dots on a pier of the Old Port.",
        // PROPOSED text (the seventh review copy)
        "The satellite image that can be switched on under the map is of one day, June 3, 2026: under the dots of any year it shows the ground of that day.",
        "The files give no geography of fuel within a municipality: which dot carries a class is random.",
        "2011–2016 are inferred, up to six years before the inference’s reference years (tested to three).",
        "2023–2025: the municipal split is inferred and adjusted to the published regional counts.",
        "After 2025: a model, not a forecast. It leaves out every vehicle registered after 2025; it says nothing of the size of the future fleet.",
        "The method of the model failed the test fixed before its use; if departures stay as slow as in 2019–2023, the dots leave earlier than the vehicles would.",
        "The vehicles of the end of 2025 are built from the 2024 file (aged one year, plus an assumed intake), not read from a file of 2025.",
        "The age of 40 is a rule for the picture; it is not a finding about the register, where such vehicles stay.",
    ],

    sign_h: "Signature and version",
};

/// French: not written yet. Every field falls back to English, except the
/// name of the other language on the switch.
pub const FR: T = T { switch_language: "English", ..EN };

/// A decimal number as the data file writes it (`4482.4897`, `55260.0`):
/// the whole part in groups of three digits, the decimals unchanged.
pub fn group_decimal(x: f64, separator: &str, decimal: &str) -> String {
    // the shortest digits that give the number back: those of the file
    let text = format!("{x:?}");
    if !x.is_finite() || text.contains('e') {
        return text;
    }
    match text.split_once('.') {
        Some((whole, fraction)) => format!("{}{decimal}{fraction}", group_digits(whole.parse().unwrap_or(0), separator)),
        None => text,
    }
}

/// A whole number with its groups of three digits.
pub fn group_digits(n: i64, separator: &str) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(separator);
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_in_groups_of_three() {
        assert_eq!(group_digits(1, ","), "1");
        assert_eq!(group_digits(999, ","), "999");
        assert_eq!(group_digits(1000, ","), "1,000");
        assert_eq!(group_digits(2_577_078, ","), "2,577,078");
        assert_eq!(group_digits(2_577_078, "\u{a0}"), "2\u{a0}577\u{a0}078");
        assert_eq!(group_decimal(4482.4897, ",", "."), "4,482.4897");
        assert_eq!(group_decimal(55260.0, ",", "."), "55,260.0");
        assert_eq!(group_decimal(0.0014, ",", "."), "0.0014");
        assert_eq!(group_decimal(895833.221, "\u{a0}", ","), "895\u{a0}833,221");
    }

    #[test]
    fn french_falls_back_to_english() {
        assert_eq!(FR.play, EN.play);
        assert_eq!(FR.title, EN.title);
    }
}
