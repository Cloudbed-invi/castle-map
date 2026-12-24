//! The saved map: what goes into local storage and share links.
//!
//! The JSON layout is the one the original JavaScript version used, so old
//! links and old saves still open. Loading never fails half-way: any field that
//! is missing or damaged falls back to its default.

use crate::borders::{self, default_lines, Lines, Node};
use crate::grid::{self, CELL_COUNT};
use crate::schedule::{self, Battle};
use serde_json::{json, Map, Number, Value};
use std::collections::BTreeMap;

pub const DEFAULT_PALETTE: [&str; 6] = ["#f472b6", "#60a5fa", "#fb923c", "#86efac", "#c084fc", "#000000"];
pub const MAX_NAME: usize = 24;
const TITLE: &str = "SunFire Castle";
/// What the original version wrote on every map.
const OLD_SUBTITLE: &str = "Team A vs Team B";

/// Who a colour stands for in an SvS battle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Us,
    Enemy,
    Empty,
}

impl Side {
    pub const ALL: [(Side, &'static str, &'static str); 3] =
        [(Side::Us, "us", "Us"), (Side::Enemy, "enemy", "Enemy"), (Side::Empty, "empty", "Keep empty")];

    pub fn key(self) -> &'static str {
        Self::ALL.iter().find(|s| s.0 == self).map_or("", |s| s.1)
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().find(|s| s.1 == key).map(|s| s.0)
    }

    /// The one colour this side has on a public map.
    fn color(self) -> &'static str {
        match self {
            Side::Us => DEFAULT_PALETTE[0],
            Side::Enemy => DEFAULT_PALETTE[1],
            Side::Empty => DEFAULT_PALETTE[5],
        }
    }

    fn default_for(color: &str) -> Self {
        Self::ALL.iter().map(|s| s.0).find(|s| s.color() == color).unwrap_or(Side::Us)
    }
}
pub const DEFAULT_LABEL_SIZE: f64 = 48.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub id: u64,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub rotate: f64,
}

/// Everything drawn on the map. This is the part undo and redo cover.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub cells: BTreeMap<u16, String>,
    /// Who takes which cell. Never part of a public share.
    pub names: BTreeMap<u16, String>,
    pub labels: Vec<Label>,
    pub lines: Lines,
}

impl Default for Drawing {
    fn default() -> Self {
        Self { cells: BTreeMap::new(), names: BTreeMap::new(), labels: Vec::new(), lines: default_lines() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapState {
    pub drawing: Drawing,
    pub palette: Vec<String>,
    pub active: String,
    pub legend: BTreeMap<String, String>,
    pub border_color: String,
    pub title: String,
    pub subtitle: String,
    /// Castle battle date as `YYYY-MM-DD`, or empty for no date.
    pub date: String,
    /// State numbers, shown on the SvS map.
    pub our_state: String,
    pub enemy_state: String,
    /// Sides that differ from `Side::default_for`.
    sides: BTreeMap<String, Side>,
    /// Write who takes each side of the map along its edge.
    pub auto_labels: bool,
}

impl MapState {
    pub fn new(today: &str) -> Self {
        let date = schedule::next_battle(today).unwrap_or_default();
        Self {
            drawing: Drawing::default(),
            palette: DEFAULT_PALETTE.map(String::from).to_vec(),
            active: DEFAULT_PALETTE[0].into(),
            legend: BTreeMap::new(),
            border_color: "#000000".into(),
            title: TITLE.into(),
            subtitle: default_subtitle(kind_of(&date)).into(),
            date,
            our_state: String::new(),
            enemy_state: String::new(),
            sides: BTreeMap::new(),
            auto_labels: true,
        }
    }

    /// Whether this is the SvS or the internal map. The date decides.
    pub fn kind(&self) -> Battle {
        kind_of(&self.date)
    }

    /// The line under the title: the two states once their numbers are known.
    pub fn shown_subtitle(&self) -> String {
        if self.kind() == Battle::Internal || self.our_state.is_empty() && self.enemy_state.is_empty() {
            return self.subtitle.trim().into();
        }
        format!("{} vs {}", self.side_name(Side::Us), self.side_name(Side::Enemy))
    }

    fn side_name(&self, side: Side) -> String {
        if side == Side::Empty {
            return "Keep empty".into();
        }
        let number = self.number_of(side);
        format!("State {}", if number.is_empty() { "?" } else { number })
    }

    pub fn side(&self, color: &str) -> Side {
        self.sides.get(color).copied().unwrap_or_else(|| Side::default_for(color))
    }

    pub fn set_side(&mut self, color: &str, side: Side) {
        if side == Side::default_for(color) {
            self.sides.remove(color);
        } else {
            self.sides.insert(color.into(), side);
        }
    }

    /// Take over how another map looks, but not its players, date or titles.
    pub fn copy_design(&mut self, from: &Self) {
        let names = std::mem::take(&mut self.drawing.names);
        self.drawing = Drawing { names, ..from.drawing.clone() };
        self.palette = from.palette.clone();
        self.active = from.active.clone();
        self.legend = from.legend.clone();
        self.sides = from.sides.clone();
        self.border_color = from.border_color.clone();
        self.auto_labels = from.auto_labels;
    }

    fn number_of(&self, side: Side) -> &str {
        match side {
            Side::Us => &self.our_state,
            Side::Enemy => &self.enemy_state,
            Side::Empty => "",
        }
    }

    /// Who a side of the map belongs to: whoever holds most of it.
    fn owner(&self, cells: &[u16]) -> Option<String> {
        let colors: Vec<&str> = cells.iter().filter_map(|n| self.drawing.cells.get(n)).map(String::as_str).collect();
        let svs = self.kind() == Battle::Svs;
        let taken: Vec<&str> = colors.into_iter().filter(|c| !svs || self.side(c) != Side::Empty).collect();
        // A few painted cells do not make a side.
        if taken.len() * 3 < cells.len() {
            return None;
        }
        let most = |count: usize| count * 5 >= taken.len() * 3;
        for color in &self.palette {
            if most(taken.iter().filter(|c| *c == color).count()) {
                if let Some(name) = self.color_name(color) {
                    return Some(name);
                }
            }
        }
        [Side::Us, Side::Enemy]
            .into_iter()
            .find(|s| {
                svs && !self.number_of(*s).is_empty() && most(taken.iter().filter(|c| self.side(c) == *s).count())
            })
            .map(|s| self.side_name(s))
    }

    /// Labels written along the edges by themselves.
    pub fn side_labels(&self) -> Vec<Label> {
        if !self.auto_labels {
            return Vec::new();
        }
        let sides = borders::sides(&self.drawing.lines);
        let label = |(cells, (x, y, rotate)): (&Vec<u16>, (f64, f64, f64))| {
            let text = self.owner(cells)?;
            let size = (440.0 / (text.chars().count().max(1) as f64 * 0.62)).min(DEFAULT_LABEL_SIZE);
            Some(Label { id: 0, text, x, y, size, rotate })
        };
        sides.iter().zip(EDGES).filter_map(label).collect()
    }

    /// Paint one whole side of the map, or clear it.
    pub fn fill_side(&mut self, side: usize, color: Option<&str>) {
        for n in borders::sides(&self.drawing.lines).get(side).into_iter().flatten() {
            match color {
                Some(color) => self.drawing.cells.insert(*n, color.into()),
                None => self.drawing.cells.remove(n),
            };
        }
    }

    /// The colour of each side, if the whole side has the same one.
    pub fn side_colors(&self) -> [Option<&String>; 4] {
        borders::sides(&self.drawing.lines).map(|cells| {
            let first = self.drawing.cells.get(cells.first()?)?;
            cells.iter().all(|n| self.drawing.cells.get(n) == Some(first)).then_some(first)
        })
    }

    /// Add a pasted list. Lines with a cell number go to that cell. The other
    /// names take our free cells in order, closest to the castle first, on
    /// `color` only if one is given. Returns how many had a number, how many
    /// were placed, and the lines that are left over.
    pub fn add_names(&mut self, text: &str, color: Option<&str>) -> (usize, usize, Vec<String>) {
        let (used, lines) = self.paste_names(text);
        let svs = self.kind() == Battle::Svs;
        let ours = |c: &String| color.map_or(!svs || self.side(c) == Side::Us, |only| c == only);
        let mut free: Vec<(Option<(u32, u32)>, u16)> = self
            .drawing
            .cells
            .iter()
            .filter(|(n, c)| !self.drawing.names.contains_key(n) && ours(c))
            .map(|(n, _)| (grid::march_seconds(*n), *n))
            .collect();
        free.sort_unstable();
        let mut free = free.into_iter().map(|f| f.1);
        let mut known: Vec<String> = self.drawing.names.values().map(|n| n.to_lowercase()).collect();
        let (mut placed, mut left) = (0, Vec::new());
        for line in lines {
            let name: String = line.chars().take(MAX_NAME).collect();
            if line.starts_with(|c: char| c.is_ascii_digit()) {
                left.push(line);
            } else if !known.contains(&name.to_lowercase()) {
                match free.next() {
                    Some(n) => {
                        known.push(name.to_lowercase());
                        self.set_name(n, &name);
                        placed += 1;
                    }
                    None => left.push(line),
                }
            }
        }
        (used, placed, left)
    }

    /// Make `color` the active one, adding it to the palette if it is new.
    pub fn use_color(&mut self, color: &str) {
        if let Some(color) = parse_color(color) {
            if !self.palette.contains(&color) {
                self.palette.push(color.clone());
            }
            self.active = color;
        }
    }

    /// Remove a colour. The active colour moves on, so painting never uses a
    /// colour that is no longer in the palette. The last colour stays.
    pub fn remove_color(&mut self, color: &str) -> bool {
        if self.palette.len() < 2 || !self.palette.iter().any(|c| c == color) {
            return false;
        }
        self.palette.retain(|c| c != color);
        self.legend.remove(color);
        self.sides.remove(color);
        if self.active == color {
            self.active = self.palette[0].clone();
        }
        true
    }

    /// Paint or erase one cell. Returns whether anything changed.
    pub fn paint(&mut self, cell: u16, erase: bool) -> bool {
        let cells = &mut self.drawing.cells;
        if erase {
            cells.remove(&cell).is_some()
        } else if cells.get(&cell) != Some(&self.active) {
            cells.insert(cell, self.active.clone());
            true
        } else {
            false
        }
    }

    /// Name of a colour. On the SvS map, painted colours without a name of
    /// their own go by their state, or as cells to keep empty.
    fn color_name(&self, color: &str) -> Option<String> {
        if let Some(text) = self.legend.get(color).map(|t| t.trim()).filter(|t| !t.is_empty()) {
            return Some(text.into());
        }
        let side = self.side(color);
        let known = self.kind() == Battle::Svs
            && (side == Side::Empty || !self.number_of(side).is_empty())
            && self.drawing.cells.values().any(|c| c == color);
        known.then(|| self.side_name(side))
    }

    /// Named colours in palette order.
    pub fn key_entries(&self) -> Vec<(&str, String)> {
        self.palette.iter().filter_map(|c| Some((c.as_str(), self.color_name(c)?))).collect()
    }

    /// Colours that are on the map but would be missing from the key.
    pub fn unlabeled_in_use(&self) -> Vec<&str> {
        let named = self.key_entries();
        let mut missing = Vec::new();
        for color in self.drawing.cells.values() {
            if !missing.contains(&color.as_str()) && !named.iter().any(|e| e.0 == color) {
                missing.push(color.as_str());
            }
        }
        missing
    }

    /// A copy that is safe to give away. It never holds player names. On the
    /// SvS map the reader is the enemy, so it holds only the state numbers and
    /// which side each state takes. It is built from scratch, so anything added
    /// to the map later stays private unless it is copied here on purpose.
    pub fn public(&self) -> Self {
        if self.kind() == Battle::Internal {
            let mut copy = self.clone();
            copy.drawing.names.clear();
            return copy;
        }
        let mut copy = Self::new(&self.date);
        copy.drawing.lines = self.drawing.lines.clone();
        copy.drawing
            .cells
            .extend(self.drawing.cells.iter().map(|(n, color)| (*n, self.side(color).color().to_string())));
        copy.border_color = self.border_color.clone();
        copy.our_state = self.our_state.clone();
        copy.enemy_state = self.enemy_state.clone();
        copy.palette = Side::ALL.iter().map(|s| s.0.color().to_string()).collect();
        for side in [Side::Us, Side::Enemy] {
            copy.legend.insert(side.color().into(), self.side_name(side));
        }
        copy
    }

    /// Give a cell to a player. An empty name frees the cell.
    pub fn set_name(&mut self, cell: u16, name: &str) {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if name.is_empty() {
            self.drawing.names.remove(&cell);
        } else if (1..=CELL_COUNT).contains(&cell) {
            self.drawing.names.insert(cell, name);
        }
    }

    /// Read lines such as `12 Frosty`, `12, Frosty` or two spreadsheet columns.
    /// Returns how many were used and the lines that made no sense.
    pub fn paste_names(&mut self, text: &str) -> (usize, Vec<String>) {
        let (mut used, mut bad) = (0, Vec::new());
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            let (cell, rest) = line.split_at(digits);
            let name = rest.trim_start_matches(|c: char| c.is_whitespace() || ",;:.=-".contains(c)).trim();
            match cell.parse::<u16>() {
                Ok(n) if (1..=CELL_COUNT).contains(&n) && !name.is_empty() && name.len() < rest.len() => {
                    self.set_name(n, name);
                    used += 1;
                }
                _ => bad.push(line.to_string()),
            }
        }
        (used, bad)
    }

    /// Cells matching a player name, a cell number or `X:Y` coordinates.
    /// An empty search lists every named cell.
    pub fn find(&self, search: &str) -> Vec<u16> {
        let search = search.trim().to_lowercase();
        let mut found: Vec<u16> = Vec::new();
        if let Ok(n) = search.parse::<u16>() {
            if (1..=CELL_COUNT).contains(&n) {
                found.push(n);
            }
        }
        let numbers: Vec<i32> = search.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect();
        if let [x, y] = numbers[..] {
            found.extend(grid::cells().map(|c| c.0).filter(|n| grid::game_coords(*n) == Some((x, y))));
        }
        // Names that start with the search come first.
        for whole in [true, false] {
            for (n, name) in &self.drawing.names {
                let name = name.to_lowercase();
                let hit = if whole { name.starts_with(&search) } else { name.contains(&search) };
                if hit && !found.contains(n) {
                    found.push(*n);
                }
            }
        }
        found
    }

    pub fn add_label(&mut self, now_ms: u64) -> u64 {
        let labels = &mut self.drawing.labels;
        let id = labels.iter().map(|l| l.id + 1).max().unwrap_or(0).max(now_ms);
        let offset = (labels.len() % 10) as f64 * 20.0;
        labels.push(Label {
            id,
            text: "New label".into(),
            x: offset,
            y: 400.0 + offset,
            size: DEFAULT_LABEL_SIZE,
            rotate: 0.0,
        });
        id
    }

    /// Put four labels along the four sides, each on the side it is closest to.
    pub fn align_labels(&mut self) {
        if self.drawing.labels.len() != 4 {
            return;
        }
        let mut sides = EDGES.to_vec();
        for label in &mut self.drawing.labels {
            let distance = |s: &(f64, f64, f64)| (label.x - s.0).hypot(label.y - s.1);
            let nearest =
                (0..sides.len()).min_by(|&a, &b| distance(&sides[a]).total_cmp(&distance(&sides[b]))).unwrap_or(0);
            let (x, y, rotate) = sides.remove(nearest);
            (label.x, label.y, label.rotate) = (x.round(), y.round(), rotate);
        }
    }

    pub fn to_json(&self) -> String {
        // Maps are filled with `extend`; `collect` would pull in sorting code.
        let mut cells = Map::new();
        cells.extend(self.drawing.cells.iter().map(|(n, c)| (n.to_string(), json!(c))));
        let mut names = Map::new();
        names.extend(self.drawing.names.iter().map(|(n, name)| (n.to_string(), json!(name))));
        let labels: Vec<Value> = self
            .drawing
            .labels
            .iter()
            .map(|l| {
                json!({"id": l.id, "text": l.text, "x": num(l.x), "y": num(l.y),
                       "size": num(l.size), "rotate": num(l.rotate)})
            })
            .collect();
        let mut lines = Map::new();
        lines.extend(borders::KEYS.iter().zip(&self.drawing.lines).map(|(key, line)| {
            let nodes = line.iter().map(|p| json!({"u": num(p.u), "v": num(p.v)})).collect();
            (key.to_string(), Value::Array(nodes))
        }));
        let mut saved = json!({
            "cellColors": cells,
            "paletteColors": self.palette,
            "activeColor": self.active,
            "legendMap": self.legend,
            "zigzagColor": self.border_color,
            "floatingTexts": labels,
            "mapTitle": self.title,
            "mapSubtitle": self.subtitle,
            "exportDate": self.date,
            "lines": lines,
            "autoLabels": self.auto_labels,
        });
        if !names.is_empty() {
            saved["names"] = Value::Object(names);
        }
        if !self.sides.is_empty() {
            let mut sides = Map::new();
            sides.extend(self.sides.iter().map(|(color, side)| (color.clone(), json!(side.key()))));
            saved["sides"] = Value::Object(sides);
        }
        for (key, number) in [("ourState", &self.our_state), ("enemyState", &self.enemy_state)] {
            if !number.is_empty() {
                saved[key] = json!(number);
            }
        }
        saved.to_string()
    }

    pub fn from_json(text: &str, today: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let saved = value.as_object()?;
        let mut state = Self::new(today);

        let text_field = |key: &str| saved.get(key).and_then(Value::as_str).map(String::from);
        let color_field = |key: &str| saved.get(key).and_then(Value::as_str).and_then(parse_color);

        if let Some(cells) = saved.get("cellColors").and_then(Value::as_object) {
            state.drawing.cells.extend(cells.iter().filter_map(|(n, c)| {
                let n = n.parse().ok().filter(|n| (1..=CELL_COUNT).contains(n))?;
                Some((n, parse_color(c.as_str()?)?))
            }));
        }
        if let Some(names) = saved.get("names").and_then(Value::as_object) {
            for (n, name) in names {
                if let (Ok(n), Some(name)) = (n.parse(), name.as_str()) {
                    state.set_name(n, name);
                }
            }
        }
        if let Some(colors) = saved.get("paletteColors").and_then(Value::as_array) {
            let mut palette: Vec<String> = Vec::new();
            for color in colors.iter().filter_map(|c| parse_color(c.as_str()?)) {
                if !palette.contains(&color) {
                    palette.push(color);
                }
            }
            if !palette.is_empty() {
                state.palette = palette;
            }
        }
        if let Some(legend) = saved.get("legendMap").and_then(Value::as_object) {
            state.legend.extend(legend.iter().filter_map(|(c, t)| Some((parse_color(c)?, t.as_str()?.to_string()))));
        }
        if let Some(sides) = saved.get("sides").and_then(Value::as_object) {
            for (color, side) in sides {
                if let (Some(color), Some(side)) = (parse_color(color), side.as_str().and_then(Side::from_key)) {
                    state.set_side(&color, side);
                }
            }
        }
        state.our_state = state_number(&text_field("ourState").unwrap_or_default());
        state.enemy_state = state_number(&text_field("enemyState").unwrap_or_default());
        if let Some(labels) = saved.get("floatingTexts").and_then(Value::as_array) {
            for item in labels {
                let number = |key: &str| item.get(key).and_then(Value::as_f64);
                let Some(text) = item.get("text").and_then(Value::as_str) else { continue };
                let mut id = number("id").unwrap_or(0.0).max(0.0) as u64;
                while state.drawing.labels.iter().any(|l| l.id == id) {
                    id += 1;
                }
                state.drawing.labels.push(Label {
                    id,
                    text: text.into(),
                    x: number("x").unwrap_or(0.0).clamp(-2000.0, 2000.0),
                    y: number("y").unwrap_or(400.0).clamp(-2000.0, 2000.0),
                    size: number("size").filter(|s| *s > 0.0).unwrap_or(DEFAULT_LABEL_SIZE).clamp(4.0, 400.0),
                    rotate: number("rotate").unwrap_or(0.0),
                });
            }
        }
        // Maps from before this option may already have labels placed by hand.
        state.auto_labels = saved.get("autoLabels").and_then(Value::as_bool).unwrap_or(state.drawing.labels.is_empty());
        if let Some(lines) = saved.get("lines") {
            for (key, line) in borders::KEYS.iter().zip(&mut state.drawing.lines) {
                let Some(nodes) = lines.get(key).and_then(Value::as_array) else { continue };
                let mut parsed: Vec<Node> = nodes
                    .iter()
                    .filter_map(|p| Some(Node { u: p.get("u")?.as_f64()?, v: p.get("v")?.as_f64()? }))
                    .collect();
                borders::simplify(&mut parsed);
                if !parsed.is_empty() {
                    *line = parsed;
                }
            }
        }
        if let Some(color) = color_field("zigzagColor") {
            state.border_color = color;
        }
        state.title = text_field("mapTitle").unwrap_or(state.title);
        // Older maps could hold any date; move those to the battle that follows.
        if let Some(date) = text_field("exportDate").and_then(|d| schedule::next_battle(&d)) {
            state.date = date;
        }
        state.subtitle = text_field("mapSubtitle")
            .filter(|s| s != OLD_SUBTITLE)
            .unwrap_or_else(|| default_subtitle(state.kind()).into());
        state.active = color_field("activeColor")
            .filter(|c| state.palette.contains(c))
            .unwrap_or_else(|| state.palette[0].clone());
        Some(state)
    }

    /// Compressed form used after `#` in a share link.
    pub fn to_hash(&self) -> String {
        lz_str::compress_to_encoded_uri_component(self.to_json().as_str())
    }

    pub fn from_hash(hash: &str, today: &str) -> Option<Self> {
        // Chat apps sometimes re-encode the two symbols the format uses.
        let hash = hash.replace("%2B", "+").replace("%2b", "+").replace("%24", "$").replace([' '], "+");
        let wide = lz_str::decompress_from_encoded_uri_component(hash.as_str())?;
        Self::from_json(&String::from_utf16(&wide).ok()?, today)
    }
}

const OUT: f64 = 70.0 * std::f64::consts::FRAC_1_SQRT_2;
/// Where labels sit along the edges: x, y and angle, in the order of
/// `borders::sides`.
const EDGES: [(f64, f64, f64); 4] = [
    (-156.0 - OUT, 156.0 - OUT, -45.0),
    (156.0 + OUT, 156.0 - OUT, 45.0),
    (156.0 + OUT, 468.0 + OUT, -45.0),
    (-156.0 - OUT, 468.0 + OUT, 45.0),
];

fn kind_of(date: &str) -> Battle {
    schedule::battle_on(date).unwrap_or(Battle::Svs)
}

fn default_subtitle(kind: Battle) -> &'static str {
    match kind {
        Battle::Svs => "State vs State",
        Battle::Internal => "Internal battle",
    }
}

/// Digits only, at most six.
pub fn state_number(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).take(6).collect()
}

/// Accept `#rrggbb` in any case; reject everything else.
pub fn parse_color(text: &str) -> Option<String> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.to_ascii_lowercase())
}

/// Write whole numbers without a trailing `.0`, which keeps links short.
fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        Number::from_f64((x * 1000.0).round() / 1000.0).map_or(json!(0), Value::Number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn sample() -> MapState {
        let mut s = MapState::new("2026-12-24");
        s.paint(1, false);
        s.use_color("#123ABC");
        s.paint(160, false);
        s.legend.insert("#123abc".into(), "Équipe 🔥 \"A\"".into());
        s.add_label(1_752_768_000_000);
        s.drawing.labels[0].x = 12.345;
        s.set_name(12, " Frosty \"❄\" ");
        s.set_name(160, "Ünal");
        s
    }

    #[test]
    fn json_and_link_round_trip() {
        let s = sample();
        assert_eq!(MapState::from_json(&s.to_json(), "x").unwrap(), s);
        assert_eq!(MapState::from_hash(&s.to_hash(), "x").unwrap(), s);
        let mangled = s.to_hash().replace('+', "%2B").replace('$', "%24");
        assert_eq!(MapState::from_hash(&mangled, "x").unwrap(), s);
    }

    /// Made with the lz-string npm package from the original app's own state.
    #[test]
    fn opens_links_from_the_javascript_version() {
        let s = MapState::from_hash(include_str!("../tests/legacy_link.txt").trim(), "x").unwrap();
        assert_eq!(s.drawing.cells.len(), 160);
        assert_eq!(s.drawing.cells[&1], "#60a5fa");
        assert_eq!(s.title, "Giant Map ❄");
        assert_eq!(s.key_entries(), [("#f472b6", "Red Base".to_string()), ("#000000", "Keep empty".to_string())]);
        assert_eq!(s.drawing.labels[0].text, "Équipe 🔥");
        assert_eq!(s.drawing.lines, default_lines());
        assert_eq!(s.date, "2026-07-18");
        assert!(s.drawing.names.is_empty());
    }

    #[test]
    fn public_copy_holds_no_names() {
        let mut s = sample();
        s.set_name(77, "SecretPlayer");
        let public = s.public();
        assert!(!public.to_json().contains("SecretPlayer") && !public.to_json().contains("Frosty"));
        assert!(MapState::from_hash(&public.to_hash(), "x").unwrap().drawing.names.is_empty());
        assert!(public.drawing.cells.keys().eq(s.drawing.cells.keys()));
        assert!(MapState::from_hash(&s.to_hash(), "x").unwrap().drawing.names.contains_key(&77));
    }

    #[test]
    fn enemy_sees_only_states_and_sides() {
        let mut s = sample();
        assert_eq!(s.kind(), Battle::Svs);
        s.title = "SecretTitle".into();
        s.subtitle = "SecretSubtitle".into();
        s.drawing.labels[0].text = "SecretLabel".into();
        for (n, color, name) in [(2, "#fb923c", "SecretOne"), (3, "#60a5fa", "SecretTwo"), (4, "#000000", "SecretGap")]
        {
            s.use_color(color);
            s.paint(n, false);
            s.legend.insert(color.into(), name.into());
        }
        s.set_side("#123abc", Side::Enemy);
        (s.our_state, s.enemy_state) = ("123".into(), "456".into());
        assert_eq!(s.shown_subtitle(), "State 123 vs State 456");

        let text = s.public().to_json();
        for secret in ["Secret", "Frosty", "quipe", "#fb923c", "#123abc"] {
            assert!(!text.contains(secret), "{secret} is in {text}");
        }
        let seen = MapState::from_hash(&s.public().to_hash(), "x").unwrap();
        let colors: Vec<&str> = seen.drawing.cells.values().map(String::as_str).collect();
        assert_eq!(colors, ["#f472b6", "#f472b6", "#60a5fa", "#000000", "#60a5fa"]);
        assert_eq!(
            seen.key_entries(),
            [("#f472b6", "State 123".into()), ("#60a5fa", "State 456".into()), ("#000000", "Keep empty".into())]
        );
        assert_eq!(seen.drawing.lines, s.drawing.lines);
        assert_eq!(MapState::from_hash(&s.to_hash(), "x").unwrap(), s);
    }

    #[test]
    fn labels_write_themselves() {
        let mut s = MapState::new("2026-12-24");
        assert!(s.side_labels().is_empty());
        (s.our_state, s.enemy_state) = ("123".into(), "456".into());
        s.fill_side(0, Some("#f472b6"));
        s.fill_side(1, Some("#60a5fa"));
        s.fill_side(2, Some("#000000"));
        let texts = |s: &MapState| s.side_labels().into_iter().map(|l| (l.text, l.x < 0.0)).collect::<Vec<_>>();
        assert_eq!(texts(&s), [("State 123".to_string(), true), ("State 456".to_string(), false)]);
        s.legend.insert("#f472b6".into(), "FRZ".into());
        assert_eq!(texts(&s)[0].0, "FRZ");
        assert_eq!(texts(&s.public())[0].0, "State 123");
        assert_eq!(s.side_colors()[1].unwrap(), "#60a5fa");
        assert_eq!(s.side_colors()[3], None);
        s.auto_labels = false;
        assert!(MapState::from_json(&s.to_json(), "x").unwrap().side_labels().is_empty());
    }

    #[test]
    fn names_find_their_own_cells() {
        let mut s = MapState::new("2026-12-24");
        assert_eq!(s.add_names("Ann\n12 Bob", None), (1, 0, vec!["Ann".to_string()]));
        s.fill_side(0, Some("#fb923c"));
        s.fill_side(1, Some("#60a5fa"));
        assert_eq!(s.add_names("Ann\nbob\nCid\n999 X", None), (0, 2, vec!["999 X".to_string()]));
        let spot = |name: &str| *s.drawing.names.iter().find(|n| n.1 == name).unwrap().0;
        assert_eq!(s.drawing.cells[&spot("Ann")], "#fb923c");
        assert!(grid::march_seconds(spot("Ann")) <= grid::march_seconds(spot("Cid")));
        assert_eq!(grid::march_seconds(spot("Ann")).unwrap().0, 36);
        s.add_names("Dee", Some("#60a5fa"));
        assert!(s.drawing.names.iter().any(|(n, name)| name == "Dee" && s.drawing.cells[n] == "#60a5fa"));
    }

    #[test]
    fn internal_public_keeps_alliance_colors() {
        let mut s = sample();
        s.date = "2027-01-16".into();
        let public = s.public();
        assert!(public.drawing.names.is_empty());
        assert_eq!((public.drawing.cells, public.legend), (s.drawing.cells, s.legend));
    }

    #[test]
    fn copied_design_leaves_players_behind() {
        let from = sample();
        let mut to = MapState::new("2027-01-10");
        assert_eq!((to.kind(), to.subtitle.as_str()), (Battle::Internal, "Internal battle"));
        to.set_name(5, "Ann");
        to.copy_design(&from);
        assert_eq!(to.drawing.cells, from.drawing.cells);
        assert_eq!(to.drawing.names.len(), 1);
        assert_eq!(to.kind(), Battle::Internal);
    }

    #[test]
    fn pasted_lists() {
        let mut s = MapState::new("d");
        let (used, bad) =
            s.paste_names("12 Frosty\n13,  Ice Queen\r\n\n14\t007Bond\n15: x-y\n0 No\n161 No\nJust a name\n16\n17abc");
        assert_eq!(used, 4);
        assert_eq!(bad.len(), 5);
        assert_eq!(s.drawing.names[&13], "Ice Queen");
        assert_eq!(s.drawing.names[&14], "007Bond");
        assert_eq!(s.drawing.names[&15], "x-y");
    }

    #[test]
    fn searching() {
        let mut s = MapState::new("d");
        s.paste_names("5 Big Frosty\n9 frosty\n30 Ann 9");
        assert_eq!(s.find("FROST"), vec![9, 5]);
        assert_eq!(s.find("9"), vec![9, 30]);
        assert_eq!(s.find("612:612"), vec![160]);
        assert_eq!(s.find("X 612, Y 586"), vec![121]);
        assert_eq!(s.find(" "), vec![5, 9, 30]);
        assert!(s.find("nobody").is_empty());
    }

    #[test]
    fn damaged_saves_fall_back_instead_of_failing() {
        for bad in ["", "null", "[]", "{", "42"] {
            assert!(MapState::from_json(bad, "d").is_none());
        }
        let odd = r##"{"cellColors":{"0":"#ffffff","161":"#ffffff","5":"red","6":"#FFFFFF","x":1},
            "paletteColors":["javascript:1",null],"activeColor":7,"floatingTexts":[{"id":1},{"id":1,"text":"a"},{"id":1,"text":"b"}],
            "lines":{"n":[{"u":1}],"s":null},"mapTitle":null}"##;
        let s = MapState::from_json(odd, "d").unwrap();
        assert_eq!(s.drawing.cells.len(), 1);
        assert_eq!(s.palette.len(), 6);
        assert_eq!(s.active, s.palette[0]);
        assert_eq!(s.drawing.lines, default_lines());
        assert_ne!(s.drawing.labels[0].id, s.drawing.labels[1].id);
        assert!(MapState::from_hash("not a link", "d").is_none());
    }

    #[test]
    fn removing_the_active_color_selects_another() {
        let mut s = MapState::new("d");
        let active = s.active.clone();
        assert!(s.remove_color(&active));
        assert!(s.palette.contains(&s.active));
        while s.palette.len() > 1 {
            let c = s.palette[0].clone();
            assert!(s.remove_color(&c));
        }
        let last = s.palette[0].clone();
        assert!(!s.remove_color(&last));
    }

    #[test]
    fn only_painted_colors_need_a_label() {
        let mut s = MapState::new("d");
        assert!(s.unlabeled_in_use().is_empty());
        s.paint(3, false);
        assert_eq!(s.unlabeled_in_use(), vec!["#f472b6"]);
        s.legend.insert("#f472b6".into(), "  ".into());
        assert_eq!(s.unlabeled_in_use().len(), 1);
        s.legend.insert("#f472b6".into(), "Us".into());
        assert!(s.unlabeled_in_use().is_empty());
    }

    #[test]
    fn four_labels_take_four_different_sides() {
        let mut s = MapState::new("d");
        for _ in 0..4 {
            s.add_label(5);
        }
        s.align_labels();
        let spots: BTreeSet<(i64, i64)> = s.drawing.labels.iter().map(|l| (l.x as i64, l.y as i64)).collect();
        assert_eq!(spots.len(), 4);
    }
}
