//! The interface's own words, in English and French.
//!
//! Every string of the interface is a field of `T`, with one constant for
//! each language; a view reads `lang.t().field`.
//!
//! Texts that state a fact about the data (the status of a year, the names of
//! the fuel classes, the name of a territory) are NOT here: they come from
//! the data files of `static/data/`, which carry their French in a key `fr`
//! (the English text → its French); `T::d` gives the text of the page's
//! language.
//!
//! French typography is set by ONE function, `typeset_fr`: the narrow
//! no-break space (U+202F) before « : », « ; », « ? », « ! », « % », inside
//! guillemets and between groups of three digits. The French table is
//! written with ordinary spaces (`FR_PLAIN`) and passed through it once; the
//! French texts of the data files pass through it when they are registered.
//! The English texts are never touched by it.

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
            Self::Fr => fr(),
        }
    }
}

/// The signature of the app; the same in both languages.
pub const SIGNATURE: &str = "OpenMobilityData MTL";

#[derive(Clone, Copy)]
pub struct T {
    /// The language of this table.
    pub lang: Lang,
    /// The colon after a label the program sets before a text (« Status: … »),
    /// with the space the language wants before it.
    pub colon: &'static str,
    /// The percent sign after a number, with its space.
    pub percent: &'static str,

    // Header
    /// The title of the app (the title of the video).
    pub title: &'static str,
    /// The description of the page (the `description` tag of its head).
    pub description: &'static str,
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
    /// the column's name in the public table (the name, the label); then
    /// (W16) the labels of the three other columns, what the rates are made
    /// of, shown in the chart's read-out.
    pub rate_labels: [(&'static str, &'static str); 10],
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

    // The satellite image under the map of dots, and the names on it (two switches, on by default)
    /// The switch, beside the picture buttons.
    pub satellite_switch: &'static str,
    /// The switch of the names on the map (PROPOSED).
    pub names_switch: &'static str,
    /// The words before the day of the satellite image, in the legend (PROPOSED): « image of June 3, 2026 ».
    pub image_of: &'static str,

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
    /// The scenario of vehicles added after 2025 that the chart of the model also shows (PROPOSED text).
    pub model_scenario: &'static str,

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
    /// The words of the link to this application's own repository.
    pub repo_link: &'static str,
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
    lang: Lang::En,
    colon: ":",
    percent: "\u{a0}%",
    title: "Cars in Greater Montréal, 1899–2025",
    description: "One dot for each registered motor vehicle in the 82 municipalities of the Communauté métropolitaine de Montréal, year by year, 1899–2025.",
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
    chart_d_title: "After 2025: the vehicles of 2025 that remain, and a scenario of vehicles added",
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
        // W16: a column of what the rate is made of, shown in the read-out
        ("residents_july_1", "Residents, July 1"),
        ("population_census", "Population, census"),
        ("automobiles_light_trucks", "Automobiles and light trucks"),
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
    names_switch: "Names",
    image_of: "image of",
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
    model_scenario: "The chart also shows a scenario of vehicles added after 2025 and still registered: a constant number added each year, the mean of the net additions counted by model-year cohort in 2012–2024, each leaving at the model’s rates and at the latest at 40 years of age. It is a scenario, not a forecast; the map does not show it.",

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
    repo_link: "Source code and data files",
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

const FR_PLAIN: T = T {
    lang: Lang::Fr,
    colon: " :",
    percent: " %",
    title: "L’automobile dans le Grand Montréal, 1899–2025",
    description: "Un point pour chaque véhicule à moteur immatriculé dans les 82 municipalités de la Communauté métropolitaine de Montréal, année par année, de 1899 à 2025.",
    end_of: "fin de",
    thousands: "\u{202f}",
    switch_language: "English",
    play: "Lecture",
    pause: "Pause",
    previous_year: "Année précédente",
    next_year: "Année suivante",
    year_slider: "Année",
    one_dot_one_vehicle: "un point = un véhicule",
    position_is_illustration: "la position de chaque point est illustrative",
    north: "N",
    unit_m: "m",
    unit_km: "km",
    legend: "Légende",
    loading_dots: "Chargement des points…",
    dots_failed: "Les points n’ont pas pu être chargés.",
    no_webgl: "Ce navigateur ne peut pas dessiner la carte (WebGL 2 n’est pas disponible).",
    map_label: "Carte des 82 municipalités",
    decimal: ",",
    close: "Fermer",
    municipality: "Municipalité",
    autoroute_piece: "Tronçon d’autoroute",
    route_numbers: "Numéros de route",
    year_opened: "Année d’ouverture",
    source_of_year: "Source de l’année",
    status: "Statut",
    source: "Source",
    no_count_this_year: "aucun nombre dans le tableau public pour cette année",
    counts_by_municipality_only_for: "les nombres par municipalité n’existent que pour",
    selection: "Sélection",
    markers: "Repères",
    all_markers: "Tous les repères de ce moment",
    model_switch: "Après 2025 : un modèle",
    model_count_label: "points sur la carte selon le modèle",
    loading_model: "Chargement du modèle…",
    model_failed: "Le modèle n’a pas pu être chargé.",
    tab_map: "Carte",
    tab_density: "Densité",
    tab_charts: "Graphiques",
    tab_method: "Méthode",
    tabs_label: "Vues",
    src_muni_open: "SAAQ, véhicules en circulation : données ouvertes",
    src_muni_released: "SAAQ, fichiers obtenus en vertu de la Loi sur l’accès (03.06.34729)",
    src_part_lead: "sources : voir",
    src_fuel_lead: "SAAQ, champ du carburant des fichiers de véhicules ; voir",
    fuel_heading: "véhicules par catégorie de carburant",
    chart_a_title: "La longue série",
    chart_b_title: "Catégories de carburant",
    chart_c_title: "Véhicules pour 1 000 habitants",
    chart_d_title: "Après 2025 : les véhicules de 2025 qui restent, et un scénario de véhicules ajoutés",
    at_year_end: "à la fin de l’année",
    scale: "Échelle",
    scale_linear: "linéaire",
    scale_log: "logarithmique",
    model_not_forecast: "une valeur interpolée est un modèle, non un dénombrement, et jamais une prévision",
    segment_rule: "le segment de chaque année, à partir de l’année précédente, est tracé dans le style de cette année",
    log_zero_note: "sur l’échelle logarithmique, une valeur de 0 n’est pas tracée",
    share_of_all: "part de l’ensemble des véhicules",
    fuel_counts_note: "lecture : la part, et le nombre de véhicules (un nombre attendu, affiché en nombre entier)",
    part_label: "Partie",
    table_label: "Tableau",
    src_counts: "Sources : Québec, Annuaire statistique ; Bureau fédéral de la statistique ; Régie de l’assurance automobile du Québec ; Société de l’assurance automobile du Québec (données ouvertes 2011–2022, CC BY 4.0 ; tableaux obtenus en vertu de la Loi sur l’accès pour 2023–2025, dossier 03.06.35334) ; voir",
    src_table_lead: "Tableau public :",
    src_model_lead: "Un modèle dont les taux de sortie proviennent uniquement des fichiers de la SAAQ, véhicule par véhicule, de 2011 à 2024 ; voir",
    left_out_a: "les véhicules ayant déjà 40 ans ou plus à la fin de",
    left_out_b: "sont laissés de côté par le modèle",
    export_png: "Enregistrer en PNG",
    chart_hint: "pointez le graphique pour lire une année",
    thousand_suffix: "\u{202f}k",
    million_suffix: "\u{202f}M",
    version: "version",
    rate_labels: [
        ("all_vehicles_per_1000", "Tous les véhicules"),
        ("automobiles_light_trucks_every_use_per_1000", "Automobiles et camions légers, tous usages"),
        ("automobiles_light_trucks_personal_use_per_1000", "Automobiles et camions légers, promenade (usage personnel)"),
        ("automobiles_trucks_buses_per_1000", "Automobiles, camions et autobus (quatre roues ou plus)"),
        ("context_regie_three_categories_per_1000", "Régie, trois catégories (contexte, série non raccordée)"),
        ("context_regie_total_per_1000", "Régie, total (contexte, série non raccordée)"),
        ("per_1000_residents", "Automobiles et camions légers, tous usages"),
        // W16: a column of what the rate is made of, shown in the read-out
        ("residents_july_1", "Habitants au 1er juillet"),
        ("population_census", "Population au recensement"),
        ("automobiles_light_trucks", "Automobiles et camions légers"),
    ],
    fallback_note: "Les municipalités sont affichées sans les points ni les autoroutes.",
    density_unit: "véhicules par km²",
    density_line_1: "véhicules selon l’adresse d’immatriculation : ni la circulation, ni les voitures stationnées",
    density_line_2: "un modèle à l’intérieur de la municipalité ; avant 2011, la répartition est modélisée d’après l’âge des bâtiments",
    density_steps: "paliers à 250, puis tous les 1 000 ; hauteurs à l’échelle",
    density_model_note: "Le modèle après 2025 n’est montré que sous l’onglet Carte : cette vue reste à la fin de 2025.",
    density_label: "Densité des véhicules immatriculés dans les 82 municipalités, en paliers",
    density_turn_hint: "faites glisser pour tourner la vue ; deux doigts, ou la touche Maj, pour la déplacer",
    tools_label: "La vue : sa vue initiale, et une image de celle-ci",
    copy_image: "Copier l’image",
    save_image: "Enregistrer l’image",
    copy_needs_secure: "la copie exige une page sécurisée (https)",
    copy_missing: "ce navigateur ne peut pas copier une image",
    image_copied: "Copiée",
    image_not_copied: "Non copiée",
    first_view: "Vue initiale",
    credits_label: "Mentions de source des routes et des noms",
    satellite_switch: "Image satellite",
    names_switch: "Noms",
    image_of: "image du",
    m: FR_PLAIN_M,
};

const FR_PLAIN_M: M = M {
    intro: "Ce que montre cette application et comment elle a été faite, en bref. Les pages de méthode des trois vidéos donnent le détail.",
    pages_lead: "Pages de méthode (en anglais) :",
    page_region: "L’automobile dans le Grand Montréal, 1899–2025",
    page_islands: "L’automobile à Montréal et à Laval, 1899–2025",
    page_island: "L’automobile à Montréal, 1899–2025",

    map_h: "Ce que montre la carte",
    map: [
        "Un point pour chaque véhicule à moteur immatriculé dans les 82 municipalités de la Communauté métropolitaine de Montréal, année par année, de 1899 à 2025.",
        "Les chiffres sont des dénombrements de véhicules à moteur immatriculés de toutes catégories (automobiles, camions, motocyclettes et autres), à la fin de l’année.",
        "« Les 82 » désigne les 82 municipalités de la Communauté métropolitaine de Montréal : l’île de Montréal (16 municipalités), Laval et « la couronne » : les 65 municipalités hors de l’île de Montréal et de Laval. Les trois ne sont jamais additionnées sans être nommées.",
        "Toucher une municipalité affiche son propre nombre là où le tableau public en a un, et sinon la valeur de sa partie avec le statut de l’année. Toucher une autoroute affiche le tronçon et l’année à partir de laquelle il est tracé.",
    ],

    status_h: "Le statut de chaque valeur",
    status: [
        "Jusqu’en 2025, le nombre affiché est un nombre publié là où un tel nombre a été trouvé, et ailleurs une estimation tirée de dénombrements de territoires plus vastes ou une interpolation entre des dénombrements.",
        "Une valeur interpolée est un modèle, non un dénombrement, et jamais une prévision.",
        "La couronne : les municipalités elles-mêmes ne sont dénombrées que de 2011 à 2024. Tout chiffre antérieur pour la couronne provient d’une unité imprimée plus vaste, réduite selon une part, ou est interpolé, ou est obtenu par mise à l’échelle du chiffre de l’île.",
        "1943–1946 : les rapports fédéraux impriment une seule ligne pour les deux îles ; la répartition utilisée pour les points est un modèle.",
    ],
    status_table: "Les années par statut, telles que les donne le fichier de données",
    col_territory: "Territoire",
    col_status: "Statut",
    col_years: "Années",
    col_drawn: "Sur le graphique",
    drawn_solid: "trait plein",
    drawn_dashed: "tirets",
    drawn_dotted: "pointillé",
    status_1956: "Pour 1956, le graphique suit le statut du tableau public, une estimation d’après des nombres publiés pour un territoire plus vaste ; la courbe de la vidéo trace cette année comme une valeur interpolée.",

    dots_h: "Où sont les points",
    dots: [
        "Chaque point représente un véhicule immatriculé. La position de chaque point est illustrative : c’est une illustration, non une observation.",
        "Une immatriculation situe un véhicule à l’adresse de son propriétaire (pour une entreprise, un siège social ou une succursale), non là où le véhicule est gardé, conduit ou stationné, et les données ouvertes ne donnent aucune adresse.",
        "Les points sont placés par un modèle : chaque résidence est pondérée par ses logements × les automobiles par ménage modélisées pour son aire de diffusion du recensement ; une unité est utilisée à partir de son année de construction.",
        "Cette application conserve les points sous forme de nombres par cellule de 50 m. Ses fichiers ne contiennent aucune coordonnée d’un point ni d’un bâtiment : seulement des indices de cellule, des bits de masque, des années, des catégories et des nombres.",
        "Chaque point est dessiné à un endroit tiré au hasard à l’intérieur de sa cellule, dans les sous-cellules que son masque permet ; l’image diffère point par point d’une visite à l’autre, mais non le nombre de points d’une cellule.",
    ],
    dots_not_on_land: "Avec les positions tirées lors d’un essai, 313 des 2 577 078 points de la fin de 2025 sont tombés sur l’eau ou hors des 82 ; 185 d’entre eux à un même endroit à Oka, où le modèle place 231 véhicules sur une bande de terre d’environ 4 m de large.",

    fuel_h: "Les catégories de carburant",
    fuel: [
        "À partir de la fin de 2011, la couleur de chaque point indique le carburant de son véhicule (trois catégories). Les hybrides rechargeables sont avec les hybrides ; les véhicules à hydrogène sont dans la troisième catégorie.",
        "Le carburant n’est consigné véhicule par véhicule qu’à partir de 2017. Aucun fichier véhicule par véhicule antérieur à 2011 n’a été trouvé dans les sources consultées.",
        "Seuls les nombres sont fixés par les données : dans chaque municipalité, à chaque fin d’année, le nombre de points de chaque catégorie. Le point qui porte chaque catégorie est tiré au hasard ; un amas d’une même couleur dans une vue rapprochée ne signifie rien.",
        "Les chiffres affichés proviennent du tableau public des véhicules ; les points reprennent les parts de chaque municipalité, de sorte que leurs nombres par catégorie diffèrent du tableau d’au plus 410 dans une année.",
        "Ce qui donne les nombres par catégorie de chaque municipalité, période par période :",
    ],
    col_period: "Années",
    col_gives: "Ce qui donne les nombres par catégorie",
    col_line: "Ligne de statut",

    model_h: "Après 2025",
    model: [
        "Ceci n’est pas une prévision du nombre de véhicules qu’il y aura. Tout véhicule immatriculé après 2025 est laissé de côté : le modèle montre combien de temps les véhicules déjà immatriculés à la fin de 2025 le resteraient, rien d’autre.",
        "Un véhicule quitte la carte lorsque le modèle le retire ou lorsqu’il atteint 40 ans, selon la première éventualité. L’âge de 40 ans est une règle propre à la carte, choisie après que les premiers résultats ont été vus.",
        "Les taux de sortie proviennent uniquement des fichiers de la SAAQ, véhicule par véhicule, de 2011 à 2024.",
        "La méthode a échoué au test fixé avant son utilisation : ajustée sur 2011→2019, elle retirait les véhicules trop vite après 2019.",
        "Les véhicules ayant déjà 40 ans ou plus à la fin de",
    ],
    model_left_out_c: "sont entièrement laissés de côté par le modèle : le nombre affiché devient",
    model_scenario: "Le graphique montre aussi un scénario de véhicules ajoutés après 2025 et toujours immatriculés : un nombre constant ajouté chaque année, la moyenne des ajouts nets dénombrés par cohorte d’année modèle de 2012 à 2024, chacun quittant aux taux du modèle et au plus tard à 40 ans. C’est un scénario, non une prévision ; la carte ne le montre pas.",

    roads_h: "Les autoroutes",
    roads: [
        "Le tracé des autoroutes à l’intérieur des 82 municipalités, chaque tronçon étant dessiné à partir de l’année de son ouverture.",
        "L’année de chaque tronçon : le Répertoire des autoroutes du Québec du ministère ; un compte rendu de la presse du jour, lu sur la page, l’emporte sur le Répertoire ; une annonce, non.",
        "Un tronçon d’un ouvrage dont le tracé a été modifié est dessiné sur le tracé d’aujourd’hui, à partir de l’année de la première ouverture de la traversée.",
    ],
    roads_pieces: "tronçons, selon le statut de leur année :",
    roads_realigned: "tronçons appartiennent à un ouvrage au tracé modifié.",
    roads_lines: "Tracés : © les contributeurs d’OpenStreetMap (ODbL).",

    markers_h: "Les repères",
    markers: "Les événements historiques et les ouvertures d’autoroutes sont indiqués « à titre de repères seulement » ; aucun n’est présenté comme la cause de quoi que ce soit dans la courbe.",

    density_h: "La vue de densité",
    density_cut: "la surface lissée est coupée à l’eau : de 3 à 5 % de celle-ci tombe sur l’eau ou hors des 82 et n’est pas montrée",
    src_road_names: "Routes principales et leurs noms, en vue rapprochée",
    src_borough_names: "Noms des arrondissements de Montréal",

    sources_h: "Sources et licences",
    col_source: "Source",
    col_terms: "Licence ou conditions",
    sources: [
        ("Société de l’assurance automobile du Québec (SAAQ), véhicules en circulation : données ouvertes, 2011–2022", "CC BY 4.0"),
        ("SAAQ, fichiers de véhicules de 2023–2024", "obtenus en vertu de la Loi sur l’accès, dossier 03.06.34729"),
        ("SAAQ, tableaux publiés de 2023–2025", "obtenus en vertu de la Loi sur l’accès, dossier 03.06.35334"),
        ("Annuaires historiques et rapports fédéraux : Québec, Annuaire statistique ; Bureau fédéral de la statistique ; Régie de l’assurance automobile du Québec", "cités dans les pages de méthode"),
        ("Rôles d’évaluation foncière du Québec et de Montréal, pour le modèle des points", "CC BY 4.0"),
        ("OpenStreetMap : eau et tracé des autoroutes", "ODbL ; données cartographiques © les contributeurs d’OpenStreetMap"),
        ("Limites municipales", "Adapté de Statistique Canada, Recensement de 2021 – Fichiers des limites (subdivisions de recensement), 2021. Cela ne constitue pas une approbation de ce produit par Statistique Canada."),
        // PROPOSED text (the seventh review copy); a native test compares it with the underlay's own file
        ("Image satellite sous la carte, lorsqu’elle est activée : Copernicus Sentinel-2, images du 3 juin 2026, éclaircies", "Legal Notice on the use of Copernicus Sentinel Data and Service Information. Contains modified Copernicus Sentinel data 2026"),
    ],
    tables_h: "Les tableaux publics derrière les chiffres",
    tables_own: "Les tableaux des autoroutes et des repères se trouvent dans le dépôt de cette application.",
    repo_link: "Code source et fichiers de données",
    col_figures: "Chiffres",
    col_table: "Tableau et colonnes",
    fig_values: "les valeurs par année",
    fig_municipal: "les nombres par municipalité",
    fig_fuel_municipal: "les catégories de carburant par municipalité",
    fig_fuel_part: "les catégories de carburant par partie",
    fig_model: "le modèle après 2025",
    fig_rates: "véhicules pour 1 000 habitants",
    fig_roads: "les autoroutes",
    fig_markers: "les repères",

    limits_h: "Limites",
    limits: [
        "Hors de l’île de Montréal et de Laval, les municipalités elles-mêmes ne sont dénombrées que de 2011 à 2024 ; avant 2011, la part de la couronne est une estimation tirée de dénombrements d’un territoire plus vaste, ou est interpolée, ou est mise à l’échelle d’après l’île, et son chiffre de 2025 est une estimation.",
        "1960–1979 et 1989–1997 sont interpolées : les valeurs ne renseignent pas sur la forme de la croissance pendant ces années.",
        "Une année de recensement (2021) et une année de dénombrements (2024) sont reportées en arrière sur 125 ans.",
        "Sur l’île, les points sont répartis entre les 16 municipalités selon le secteur postal et les logements, non selon la municipalité, de sorte que les points d’une municipalité peuvent différer de son nombre.",
        "Le modèle des ménages prédit des automobiles immatriculées, non des véhicules en usage. Les vues rapprochées montrent une densité de points, jamais un dénombrement de voitures stationnées.",
        "Là où un secteur postal compte plus de véhicules immatriculés que ses ménages n’en expliquent, l’excédent est placé à l’intérieur du contour des bâtiments non résidentiels de ce secteur : dans le Vieux-Montréal, cela met des points sur un quai du Vieux-Port.",
        // PROPOSED text (the seventh review copy)
        "L’image satellite que l’on peut activer sous la carte est d’un seul jour, le 3 juin 2026 : sous les points de n’importe quelle année, elle montre le sol de ce jour-là.",
        "Les fichiers ne donnent aucune géographie du carburant à l’intérieur d’une municipalité : le point qui porte une catégorie est tiré au hasard.",
        "2011–2016 sont déduites, jusqu’à six ans avant les années de référence de la déduction (testée jusqu’à trois ans).",
        "2023–2025 : la répartition par municipalité est déduite et ajustée aux nombres régionaux publiés.",
        "Après 2025 : un modèle, pas une prévision. Il laisse de côté tout véhicule immatriculé après 2025 ; il ne dit rien de la taille du parc futur.",
        "La méthode du modèle a échoué au test fixé avant son utilisation ; si les sorties restent aussi lentes qu’en 2019–2023, les points partent plus tôt que ne le feraient les véhicules.",
        "Les véhicules de la fin de 2025 sont construits à partir du fichier de 2024 (vieillis d’un an, plus des entrées supposées), et non lus dans un fichier de 2025.",
        "L’âge de 40 ans est une règle propre à la carte ; ce n’est pas une constatation sur le registre, où de tels véhicules demeurent.",
    ],

    sign_h: "Signature et version",
};

impl T {
    /// The table with every text passed through `f` (the names of the columns of rates are keys, not
    /// texts: they are kept).
    fn each(&self, f: fn(&'static str) -> &'static str) -> T {
        T {
            lang: self.lang,
            colon: f(self.colon),
            percent: f(self.percent),
            title: f(self.title),
            description: f(self.description),
            end_of: f(self.end_of),
            thousands: f(self.thousands),
            switch_language: f(self.switch_language),
            play: f(self.play),
            pause: f(self.pause),
            previous_year: f(self.previous_year),
            next_year: f(self.next_year),
            year_slider: f(self.year_slider),
            one_dot_one_vehicle: f(self.one_dot_one_vehicle),
            position_is_illustration: f(self.position_is_illustration),
            north: f(self.north),
            unit_m: f(self.unit_m),
            unit_km: f(self.unit_km),
            legend: f(self.legend),
            loading_dots: f(self.loading_dots),
            dots_failed: f(self.dots_failed),
            no_webgl: f(self.no_webgl),
            map_label: f(self.map_label),
            decimal: f(self.decimal),
            close: f(self.close),
            municipality: f(self.municipality),
            autoroute_piece: f(self.autoroute_piece),
            route_numbers: f(self.route_numbers),
            year_opened: f(self.year_opened),
            source_of_year: f(self.source_of_year),
            status: f(self.status),
            source: f(self.source),
            no_count_this_year: f(self.no_count_this_year),
            counts_by_municipality_only_for: f(self.counts_by_municipality_only_for),
            selection: f(self.selection),
            markers: f(self.markers),
            all_markers: f(self.all_markers),
            model_switch: f(self.model_switch),
            model_count_label: f(self.model_count_label),
            loading_model: f(self.loading_model),
            model_failed: f(self.model_failed),
            tab_map: f(self.tab_map),
            tab_density: f(self.tab_density),
            tab_charts: f(self.tab_charts),
            tab_method: f(self.tab_method),
            tabs_label: f(self.tabs_label),
            src_muni_open: f(self.src_muni_open),
            src_muni_released: f(self.src_muni_released),
            src_part_lead: f(self.src_part_lead),
            src_fuel_lead: f(self.src_fuel_lead),
            fuel_heading: f(self.fuel_heading),
            chart_a_title: f(self.chart_a_title),
            chart_b_title: f(self.chart_b_title),
            chart_c_title: f(self.chart_c_title),
            chart_d_title: f(self.chart_d_title),
            at_year_end: f(self.at_year_end),
            scale: f(self.scale),
            scale_linear: f(self.scale_linear),
            scale_log: f(self.scale_log),
            model_not_forecast: f(self.model_not_forecast),
            segment_rule: f(self.segment_rule),
            log_zero_note: f(self.log_zero_note),
            share_of_all: f(self.share_of_all),
            fuel_counts_note: f(self.fuel_counts_note),
            part_label: f(self.part_label),
            table_label: f(self.table_label),
            src_counts: f(self.src_counts),
            src_table_lead: f(self.src_table_lead),
            src_model_lead: f(self.src_model_lead),
            left_out_a: f(self.left_out_a),
            left_out_b: f(self.left_out_b),
            export_png: f(self.export_png),
            chart_hint: f(self.chart_hint),
            thousand_suffix: f(self.thousand_suffix),
            million_suffix: f(self.million_suffix),
            version: f(self.version),
            rate_labels: self.rate_labels.map(|(column, label)| (column, f(label))),
            fallback_note: f(self.fallback_note),
            density_unit: f(self.density_unit),
            density_line_1: f(self.density_line_1),
            density_line_2: f(self.density_line_2),
            density_steps: f(self.density_steps),
            density_model_note: f(self.density_model_note),
            density_label: f(self.density_label),
            density_turn_hint: f(self.density_turn_hint),
            tools_label: f(self.tools_label),
            copy_image: f(self.copy_image),
            save_image: f(self.save_image),
            copy_needs_secure: f(self.copy_needs_secure),
            copy_missing: f(self.copy_missing),
            image_copied: f(self.image_copied),
            image_not_copied: f(self.image_not_copied),
            first_view: f(self.first_view),
            credits_label: f(self.credits_label),
            satellite_switch: f(self.satellite_switch),
            names_switch: f(self.names_switch),
            image_of: f(self.image_of),
            m: self.m.each(f),
        }
    }

    /// A text of a data file in the language of this table: in French the file's own French for it
    /// (its key `fr`, registered when the file was read), typeset; a text the files give no French
    /// for is shown as it is.
    pub fn d<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        match self.lang {
            Lang::En => std::borrow::Cow::Borrowed(text),
            Lang::Fr => match data_texts().read().ok().and_then(|m| m.get(text).cloned()) {
                Some(french) => std::borrow::Cow::Owned(french),
                None => std::borrow::Cow::Borrowed(text),
            },
        }
    }

    /// A text the program has put together (a label, a colon, a quotation): typeset in French, as it
    /// is in English.
    pub fn set(&self, text: String) -> String {
        match self.lang {
            Lang::En => text,
            Lang::Fr => typeset_fr(&text).into_owned(),
        }
    }
}

impl M {
    fn each(&self, f: fn(&'static str) -> &'static str) -> M {
        M {
            intro: f(self.intro),
            pages_lead: f(self.pages_lead),
            page_region: f(self.page_region),
            page_islands: f(self.page_islands),
            page_island: f(self.page_island),
            map_h: f(self.map_h),
            map: self.map.map(f),
            status_h: f(self.status_h),
            status: self.status.map(f),
            status_table: f(self.status_table),
            col_territory: f(self.col_territory),
            col_status: f(self.col_status),
            col_years: f(self.col_years),
            col_drawn: f(self.col_drawn),
            drawn_solid: f(self.drawn_solid),
            drawn_dashed: f(self.drawn_dashed),
            drawn_dotted: f(self.drawn_dotted),
            status_1956: f(self.status_1956),
            dots_h: f(self.dots_h),
            dots: self.dots.map(f),
            dots_not_on_land: f(self.dots_not_on_land),
            fuel_h: f(self.fuel_h),
            fuel: self.fuel.map(f),
            col_period: f(self.col_period),
            col_gives: f(self.col_gives),
            col_line: f(self.col_line),
            model_h: f(self.model_h),
            model: self.model.map(f),
            model_left_out_c: f(self.model_left_out_c),
            model_scenario: f(self.model_scenario),
            roads_h: f(self.roads_h),
            roads: self.roads.map(f),
            roads_pieces: f(self.roads_pieces),
            roads_realigned: f(self.roads_realigned),
            roads_lines: f(self.roads_lines),
            markers_h: f(self.markers_h),
            markers: f(self.markers),
            density_h: f(self.density_h),
            density_cut: f(self.density_cut),
            src_road_names: f(self.src_road_names),
            src_borough_names: f(self.src_borough_names),
            sources_h: f(self.sources_h),
            col_source: f(self.col_source),
            col_terms: f(self.col_terms),
            sources: self.sources.map(|(source, terms)| (f(source), f(terms))),
            tables_h: f(self.tables_h),
            tables_own: f(self.tables_own),
            repo_link: f(self.repo_link),
            col_figures: f(self.col_figures),
            col_table: f(self.col_table),
            fig_values: f(self.fig_values),
            fig_municipal: f(self.fig_municipal),
            fig_fuel_municipal: f(self.fig_fuel_municipal),
            fig_fuel_part: f(self.fig_fuel_part),
            fig_model: f(self.fig_model),
            fig_rates: f(self.fig_rates),
            fig_roads: f(self.fig_roads),
            fig_markers: f(self.fig_markers),
            limits_h: f(self.limits_h),
            limits: self.limits.map(f),
            sign_h: f(self.sign_h),
        }
    }
}

const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_FR: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];

impl Lang {
    /// A day a data file writes `YYYY-MM-DD`, in words: « June 3, 2026 »,
    /// « 3 juin 2026 » (« 1er » for the first of a month). Nothing if the
    /// text is not such a day.
    pub fn day_in_words(self, iso: &str) -> Option<String> {
        let mut parts = iso.split('-');
        let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || y.len() != 4 || m.len() != 2 || d.len() != 2 {
            return None;
        }
        let (y, m, d): (u32, usize, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        Some(match self {
            Lang::En => format!("{} {d}, {y}", MONTHS_EN[m - 1]),
            Lang::Fr => format!("{d}{} {} {y}", if d == 1 { "er" } else { "" }, MONTHS_FR[m - 1]),
        })
    }

    /// The legend's line of the satellite image's day: « image of June 3,
    /// 2026 », « image du 3 juin 2026 » (the French through the typesetting).
    pub fn image_day_line(self, iso: &str) -> Option<String> {
        let line = format!("{} {}", self.t().image_of, self.day_in_words(iso)?);
        Some(match self {
            Lang::En => line,
            Lang::Fr => typeset_fr(&line).into_owned(),
        })
    }
}

/// The French table, typeset: `FR_PLAIN` passed through `typeset_fr`, once.
pub fn fr() -> &'static T {
    static FR: std::sync::OnceLock<T> = std::sync::OnceLock::new();
    FR.get_or_init(|| {
        FR_PLAIN.each(|text| match typeset_fr(text) {
            std::borrow::Cow::Borrowed(same) => same,
            std::borrow::Cow::Owned(set) => Box::leak(set.into_boxed_str()),
        })
    })
}

/// The French of the texts of the data files, keyed on the English text, typeset.
fn data_texts() -> &'static std::sync::RwLock<std::collections::HashMap<String, String>> {
    static TEXTS: std::sync::OnceLock<std::sync::RwLock<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
    TEXTS.get_or_init(Default::default)
}

/// Take in the key `fr` of a data file that has just been read (the English text → its French).
pub fn register_data_texts(fr: &std::collections::HashMap<String, String>) {
    if let Ok(mut texts) = data_texts().write() {
        for (english, french) in fr {
            texts.insert(english.clone(), typeset_fr(french).into_owned());
        }
    }
}

/// The narrow no-break space of French typography.
pub const NNBSP: char = '\u{202f}';

/// French typography, for every French text and number shown: the narrow no-break space (U+202F)
/// in place of the space (or of the no-break space) before « : », « ; », « ? », « ! », « % » and
/// « » », after « « », and between the groups of three digits of a number (« 2 577 078 »). Nothing
/// else is changed; a text without such a place is returned as it is.
pub fn typeset_fr(text: &str) -> std::borrow::Cow<'_, str> {
    let is_space = |c: char| c == ' ' || c == '\u{a0}';
    if !text.chars().any(is_space) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut chars: Vec<char> = text.chars().collect();
    let mut changed = false;
    for i in 0..chars.len() {
        if !is_space(chars[i]) {
            continue;
        }
        let before = if i > 0 { Some(chars[i - 1]) } else { None };
        let after = chars.get(i + 1).copied();
        let narrow = matches!(after, Some(':' | ';' | '?' | '!' | '%' | '»')) || before == Some('«') || {
            // between two groups of digits: one to three digits before (not more), exactly three after
            let three_after = (1..=3).all(|k| chars.get(i + k).is_some_and(char::is_ascii_digit)) && !chars.get(i + 4).is_some_and(char::is_ascii_digit);
            let mut run = 0;
            while run < i && chars[i - 1 - run].is_ascii_digit() {
                run += 1;
            }
            three_after && (1..=3).contains(&run)
        };
        if narrow {
            chars[i] = NNBSP;
            changed = true;
        }
    }
    if changed {
        std::borrow::Cow::Owned(chars.into_iter().collect())
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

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
    #[test]
    fn the_day_of_the_satellite_image_in_words() {
        assert_eq!(Lang::En.image_day_line("2026-06-03").as_deref(), Some("image of June 3, 2026"));
        assert_eq!(Lang::Fr.image_day_line("2026-06-03").as_deref(), Some("image du 3 juin 2026"));
        assert_eq!(Lang::Fr.day_in_words("2026-08-01").as_deref(), Some("1er août 2026"));
        assert_eq!(Lang::En.day_in_words("2026-12-31").as_deref(), Some("December 31, 2026"));
        for bad in ["", "2026", "2026-06", "2026-13-01", "2026-00-10", "2026-06-00", "2026-06-32", "2026-6-3", "June 3, 2026", "2026-06-03-01"] {
            assert!(Lang::En.day_in_words(bad).is_none() && Lang::Fr.image_day_line(bad).is_none(), "{bad}");
        }
    }

    use super::*;

    #[test]
    fn digits_in_groups_of_three() {
        assert_eq!(group_digits(1, ","), "1");
        assert_eq!(group_digits(999, ","), "999");
        assert_eq!(group_digits(1000, ","), "1,000");
        assert_eq!(group_digits(2_577_078, ","), "2,577,078");
        assert_eq!(group_digits(2_577_078, fr().thousands), "2\u{202f}577\u{202f}078");
        assert_eq!(group_decimal(4482.4897, ",", "."), "4,482.4897");
        assert_eq!(group_decimal(55260.0, ",", "."), "55,260.0");
        assert_eq!(group_decimal(0.0014, ",", "."), "0.0014");
        assert_eq!(group_decimal(895833.221, fr().thousands, fr().decimal), "895\u{202f}833,221");
    }

    /// Every text of a table, with a name for it.
    fn texts(t: &T) -> Vec<&'static str> {
        use std::sync::Mutex;
        static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        SEEN.lock().unwrap().clear();
        let _ = t.each(|text| {
            SEEN.lock().unwrap().push(text);
            text
        });
        let out = SEEN.lock().unwrap().clone();
        out
    }

    #[test]
    fn french_typography() {
        let n = '\u{202f}';
        // before the double punctuation and the percent sign, inside guillemets
        assert_eq!(typeset_fr("Après 2025 : un modèle"), format!("Après 2025{n}: un modèle"));
        assert_eq!(typeset_fr("a ; b ? c ! d"), format!("a{n}; b{n}? c{n}! d"));
        assert_eq!(typeset_fr("de 3 à 5 % de celle-ci"), format!("de 3 à 5{n}% de celle-ci"));
        assert_eq!(typeset_fr("5,68\u{a0}%"), format!("5,68{n}%"));
        assert_eq!(typeset_fr("« Les 82 » désigne"), format!("«{n}Les 82{n}» désigne"));
        assert_eq!(typeset_fr("«\u{a0}nombre publié\u{a0}» · «\u{a0}dénombrement\u{a0}»"), format!("«{n}nombre publié{n}» · «{n}dénombrement{n}»"));
        // the groups of three digits
        assert_eq!(typeset_fr("313 des 2 577 078 points"), format!("313 des 2{n}577{n}078 points"));
        assert_eq!(typeset_fr("pour 1 000 habitants"), format!("pour 1{n}000 habitants"));
        assert_eq!(typeset_fr("paliers à 250, puis tous les 1 000 ; hauteurs"), format!("paliers à 250, puis tous les 1{n}000{n}; hauteurs"));
        assert_eq!(typeset_fr("à la fin de 2025, 14 568, sont"), format!("à la fin de 2025, 14{n}568, sont"));
        // not a number in groups: years, a year before a number, a page, a file number, a width
        for same in ["de 2011 à 2024", "1960–1979 et 1989–1997", "le 18 ou le 19 décembre 1986", "p. A 3", "dossier 03.06.35334", "environ 4 m de large", "2011→2019", "Une année de recensement (2021)", "sur 125 ans", "https://example.org/a:b", "prep/sources/x.csv: columns a, b"] {
            assert_eq!(typeset_fr(same), same);
            assert!(matches!(typeset_fr(same), std::borrow::Cow::Borrowed(_)));
        }
        assert_eq!(typeset_fr("fin de 2025 441 461"), format!("fin de 2025 441{n}461"));
        assert_eq!(typeset_fr("12 3456"), "12 3456");
        // setting twice changes nothing more
        for text in texts(&FR_PLAIN) {
            let once = typeset_fr(text).into_owned();
            assert_eq!(typeset_fr(&once), once);
        }
        // the numbers of the French table
        assert_eq!(group_digits(2_577_078, fr().thousands), format!("2{n}577{n}078"));
        assert_eq!(group_decimal(4482.4897, fr().thousands, fr().decimal), format!("4{n}482,4897"));
        assert_eq!(format!("0,5{}", fr().million_suffix), format!("0,5{n}M"));
        assert_eq!(format!("500{}", fr().thousand_suffix), format!("500{n}k"));
        assert_eq!((fr().percent, fr().colon), ("\u{202f}%", "\u{202f}:"));
    }

    #[test]
    fn the_french_table_is_whole_and_typeset() {
        let (en, plain, set) = (texts(&EN), texts(&FR_PLAIN), texts(fr()));
        assert_eq!(en.len(), plain.len());
        assert_eq!(plain.len(), set.len());
        // the texts that are the same in both languages: signs, units, names of licences and of terms
        let same: Vec<&str> = en.iter().zip(&plain).filter(|(e, f)| e == f).map(|(e, _)| *e).collect();
        println!("the same in both languages ({}): {}", same.len(), same.join(" | "));
        for text in &same {
            assert!(
                ["N", "m", "km", "M", "Pause", "Source", "version", "CC BY 4.0"].contains(text) || text.starts_with("Legal Notice on the use of Copernicus"),
                "« {text} » is not written in French"
            );
        }
        // no French text keeps an ordinary space where the narrow no-break space goes; none has a straight apostrophe
        for (p, s) in plain.iter().zip(&set) {
            assert_eq!(typeset_fr(p), *s);
            let chars: Vec<char> = s.chars().collect();
            for (i, c) in chars.iter().enumerate() {
                if matches!(c, ':' | ';' | '?' | '!' | '%' | '»') && i > 0 {
                    assert!(chars[i - 1] != ' ' && chars[i - 1] != '\u{a0}', "« {s} »");
                }
                if *c == '«' {
                    assert_eq!(chars.get(i + 1), Some(&NNBSP), "« {s} »");
                }
            }
            assert!(!s.contains('\''), "a straight apostrophe in « {s} »");
        }
        // the English table is not touched: no narrow no-break space in it
        assert!(en.iter().all(|text| !text.contains(NNBSP)));
        assert_eq!((EN.thousands, EN.decimal, EN.colon, EN.percent), (",", ".", ":", "\u{a0}%"));
        // the two tables keep the same keys of the columns of rates
        assert!(EN.rate_labels.iter().zip(&fr().rate_labels).all(|(a, b)| a.0 == b.0));
        assert_eq!((Lang::En.t().lang, Lang::Fr.t().lang), (Lang::En, Lang::Fr));
        println!("{} texts in each table; {} typeset", en.len(), plain.iter().zip(&set).filter(|(p, s)| p != s).count());
    }

    #[test]
    fn data_texts_follow_the_language() {
        let mut m = std::collections::HashMap::new();
        m.insert("a test text: one".to_string(), "un texte d'essai : un".to_string());
        register_data_texts(&m);
        assert_eq!(fr().d("a test text: one"), "un texte d'essai\u{202f}: un");
        assert_eq!(EN.d("a test text: one"), "a test text: one");
        // a text the files give no French for is shown as it is
        assert_eq!(fr().d("no such text"), "no such text");
        assert_eq!(fr().set("« a »: b".to_string()), "«\u{202f}a\u{202f}»: b");
        assert_eq!(EN.set("« a »: b".to_string()), "« a »: b");
    }
}
