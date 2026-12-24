//! Connects the map state to the page.
//!
//! `index.html` holds all fixed markup. This module owns one `App` value,
//! listens for events, and updates only the parts of the page that changed.

use crate::borders;
use crate::dom::*;
use crate::export;
use crate::grid::{self, SIZE};
use crate::history::History;
use crate::schedule::{self, Battle};
use crate::state::{state_number, Drawing, Label, MapState, Side};
use crate::view::View;
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    Element, Event, FormData, Headers, HtmlAnchorElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
    HtmlTextAreaElement, KeyboardEvent, MouseEvent, PointerEvent, RequestInit, Response, SvgGraphicsElement,
    SvgsvgElement, Url, WheelEvent,
};

/// The map on screen, and the one for the other kind of battle.
const SAVE: &str = "sunfireMapState";
const OTHER: &str = "sunfireMapOther";
const BACKUP: &str = "sunfireMapBackup";

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Paint,
    Erase,
    Name,
    Edit,
    Pan,
}

const TOOLS: [(&str, Tool); 5] =
    [("paint", Tool::Paint), ("erase", Tool::Erase), ("name", Tool::Name), ("edit", Tool::Edit), ("pan", Tool::Pan)];

/// What the current press is doing.
#[derive(Clone, Copy)]
enum Gesture {
    None,
    Paint {
        erase: bool,
        last: (f64, f64),
    },
    Pan {
        last: (f64, f64),
    },
    /// A press that picks a cell, unless it turns into a drag.
    Pick {
        start: (f64, f64),
    },
    Pinch {
        mid: (f64, f64),
        spread: f64,
    },
    Label {
        id: u64,
        grab: (f64, f64),
    },
    LineEnd {
        line: usize,
        start: bool,
    },
    Segment {
        line: usize,
        index: usize,
        moves_u: bool,
    },
}

struct App {
    state: MapState,
    /// The map for the other kind of battle, if it was ever opened.
    other: Option<MapState>,
    history: History<Drawing>,
    /// Drawing as it was when the current gesture or edit began.
    before: Option<Drawing>,
    tool: Tool,
    /// The tool to return to when the Players panel closes.
    tool_before: Option<Tool>,
    gesture: Gesture,
    pointers: Vec<(i32, (f64, f64))>,
    selected: Option<u64>,
    /// Cell shown in the Players panel and outlined on the map.
    cell: Option<u16>,
    view: View,
    last_right_click: f64,
    toast_token: u32,
    toast_action: Option<fn()>,
    storage_warned: bool,
    /// Shape, number and player name of each cell; index is the cell number.
    cells: Vec<Option<[Element; 3]>>,
    lines: Vec<Element>,
    svg: SvgsvgElement,
    world: SvgGraphicsElement,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app. Ignored if the app is already busy, which can only
/// happen when changing the page makes the browser fire an event on the spot.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(f))
}

/// `with` for when the result does not matter.
fn act<R>(f: impl FnOnce(&mut App) -> R) {
    with(f);
}

fn diamond_points(x: f64, y: f64) -> String {
    let (left, right, top, bottom) = (px(x - SIZE), px(x + SIZE), px(y - SIZE), px(y + SIZE));
    let (x, y) = (px(x), px(y));
    format!("{x},{top} {right},{y} {x},{bottom} {left},{y}")
}

impl App {
    fn new(state: MapState, other: Option<MapState>) -> Self {
        let layer = id("cells");
        let mut cells = vec![None; grid::CELL_COUNT as usize + 1];
        for (n, u, v) in grid::cells() {
            let (x, y) = grid::to_xy(u as f64, v as f64);
            let shape = svg("polygon", &[("points", &diamond_points(x, y)), ("data-n", &n.to_string())]);
            let text = svg("text", &[("x", &px(x)), ("y", &px(y + 4.0))]);
            text.set_text_content(Some(&n.to_string()));
            add(&layer, &shape);
            add(&layer, &text);
            let who = svg("text", &[("x", &px(x)), ("y", &px(y + 7.0))]);
            add(&layer, &who);
            cells[n as usize] = Some([shape, text, who]);
        }
        for (name, u, v) in grid::TURRETS {
            let (x, y) = grid::to_xy(u as f64, v as f64);
            add(&layer, &svg("polygon", &[("points", &diamond_points(x, y)), ("class", "turret")]));
            let text = svg("text", &[("x", &px(x)), ("y", &px(y + 5.0))]);
            text.set_text_content(Some(name));
            add(&layer, &text);
        }
        let lines = borders::KEYS
            .iter()
            .map(|_| {
                let path = svg("path", &[]);
                add(&id("lines"), &path);
                path
            })
            .collect();
        Self {
            state,
            other,
            history: History::default(),
            before: None,
            tool: Tool::Paint,
            tool_before: None,
            gesture: Gesture::None,
            pointers: Vec::new(),
            selected: None,
            cell: None,
            view: View::default(),
            last_right_click: 0.0,
            toast_token: 0,
            toast_action: None,
            storage_warned: false,
            cells,
            lines,
            svg: id("map").unchecked_into(),
            world: id("world").unchecked_into(),
        }
    }

    // ---- Drawing ----

    fn draw_cell(&self, n: u16) {
        let Some([shape, text, who]) = &self.cells[n as usize] else { return };
        let fill = self.state.drawing.cells.get(&n).map_or("#ffffff", String::as_str);
        let (ink, border) = grid::cell_ink(fill);
        set(shape, &[("fill", fill), ("stroke", border)]);
        set(text, &[("fill", ink)]);
        let name = self.state.drawing.names.get(&n).map_or("", String::as_str);
        // Moving the number up is only needed when a name sits below it.
        let (short, size) = export::fit_name(name);
        let shift = if name.is_empty() { "" } else { "translate(0 -7)" };
        set(text, &[("transform", shift), ("class", if name.is_empty() { "" } else { "named" })]);
        set(who, &[("fill", ink), ("font-size", &px(size)), ("style", &format!("font-size:{}px", px(size)))]);
        who.set_text_content(Some(&short));
    }

    /// Outline of the chosen cell, and its card in the Players panel.
    fn draw_cell_card(&self) {
        let spot =
            self.cell.and_then(|n| Some((n, grid::position(n)?, grid::game_coords(n)?, grid::march_seconds(n)?)));
        show(&id("cell-card"), spot.is_some());
        show(&id("cell-hint"), spot.is_none());
        let Some((n, (u, v), (gx, gy), (plain, pet))) = spot else {
            set(&id("mark"), &[("points", "")]);
            return;
        };
        let (x, y) = grid::to_xy(u as f64, v as f64);
        set(&id("mark"), &[("points", &diamond_points(x, y))]);
        id("cell-title").set_text_content(Some(&format!("Cell {n}")));
        id("cell-coords").set_text_content(Some(&format!("X:{gx} Y:{gy}")));
        id("march-plain").set_text_content(Some(&format!("{plain}s")));
        id("march-pet").set_text_content(Some(&format!("{pet}s")));
        input("cell-name").set_value(self.state.drawing.names.get(&n).map_or("", String::as_str));
    }

    /// Search results, or every named cell when the search is empty.
    fn fill_results(&self) {
        let list = id("results");
        clear(&list);
        let search = input("find").value();
        let found = self.state.find(&search);
        for n in &found {
            let Some((x, y)) = grid::game_coords(*n) else { continue };
            let row = html("button", &[("data-cell", &n.to_string())]);
            let name = html("b", &[]);
            name.set_text_content(Some(self.state.drawing.names.get(n).map_or("No name", String::as_str)));
            let place = html("span", &[]);
            place.set_text_content(Some(&format!("Cell {n}, X:{x} Y:{y}")));
            add(&row, &name);
            add(&row, &place);
            add(&list, &row);
        }
        let note = match (search.trim().is_empty(), found.len()) {
            (true, 0) => "No names on this map yet.".into(),
            (true, count) => format!("{count} named"),
            (false, 0) => "Nobody found with that name.".into(),
            (false, count) => format!("{count} found"),
        };
        id("results-note").set_text_content(Some(&note));
        self.draw_audience();
    }

    /// Say exactly what the chosen share version does with names.
    fn draw_audience(&self) {
        let names = self.state.drawing.names.len();
        let svs = self.state.kind() == Battle::Svs;
        let note = match (for_members(), names) {
            (false, _) if svs => {
                format!("Your colours, labels and {names} player name(s) will be left out.")
            }
            (_, 0) => "There are no player names on this map.".to_string(),
            (true, _) => format!("{names} player name(s) will be included."),
            (false, _) => format!("{names} player name(s) will be left out."),
        };
        id("public-note").set_text_content(Some(if svs {
            "For the enemy. Only the state numbers and which side each one takes."
        } else {
            "For your own state. Player names are removed."
        }));
        id("audience-note").set_text_content(Some(&note));
    }

    fn draw_battle(&self) {
        let date = &self.state.date;
        let badge = id("battle");
        badge.set_text_content(Some(&export::battle_text(date)));
        show(&badge, !date.is_empty());

        // What only makes sense on one of the two maps.
        let kind = self.state.kind();
        for button in all("[data-map]") {
            let on = button.get_attribute("data-map").as_deref() == Some(kind.short());
            set(&button, &[("aria-pressed", if on { "true" } else { "false" })]);
        }
        for part in all("[data-only]") {
            show(&part, part.get_attribute("data-only").as_deref() == Some(kind.short()));
        }
        let copy = id("copy-design");
        show(&copy, self.other.as_ref().is_some_and(|o| o.drawing != Drawing::default()));
        copy.set_text_content(Some(&format!("Copy the design of my {} map", other_kind(kind).short())));

        let select = id("date");
        clear(&select);
        let mut dates = schedule::choices(&today(), 8);
        if !date.is_empty() && !dates.contains(date) {
            dates.insert(0, date.clone());
        }
        for d in dates {
            let option = html("option", &[("value", &d)]);
            option.set_text_content(Some(&export::battle_text(&d)));
            add(&select, &option);
        }
        select.unchecked_ref::<HtmlSelectElement>().set_value(date);
    }

    fn pick_cell(&mut self, cell: Option<u16>) {
        self.commit();
        self.cell = cell;
        self.draw_cell_card();
    }

    /// Bring a map point to the middle of the part of the map that is not
    /// behind the panel. With no `zoom`, only move if it would be hidden.
    fn reveal(&mut self, world: (f64, f64), zoom: Option<f64>) {
        let (stage, panel) = (id("stage").get_bounding_client_rect(), id("panel").get_bounding_client_rect());
        let covered = panel.height() > 0.0 && panel.left() < stage.right() && panel.top() > stage.top();
        let bottom = if covered { panel.top().min(stage.bottom()) } else { stage.bottom() };
        let (x, y) = self.to_view((stage.left() + stage.right()) / 2.0, (stage.top() + bottom) / 2.0);
        if zoom.is_none() {
            let (left, top) = self.to_world(self.to_view(stage.left() + 20.0, stage.top() + 20.0));
            let (right, low) = self.to_world(self.to_view(stage.right() - 20.0, bottom - 20.0));
            if (left..right).contains(&world.0) && (top..low).contains(&world.1) {
                return;
            }
        }
        self.view.center_on(world, (x, y), zoom.unwrap_or(0.0));
        self.draw_view();
    }

    fn go_to(&mut self, cell: u16) {
        self.pick_cell(Some(cell));
        if let Some((u, v)) = grid::position(cell) {
            self.reveal(grid::to_xy(u as f64, v as f64), Some(2.0));
        }
    }

    fn draw_titles(&self) {
        let layer = id("titles");
        clear(&layer);
        let subtitle = self.state.shown_subtitle();
        let (title, subtitle) = (self.state.title.trim(), subtitle.as_str());
        if title.is_empty() && subtitle.is_empty() {
            return;
        }
        add(
            &layer,
            &svg(
                "rect",
                &[
                    ("x", "-80"),
                    ("y", "287"),
                    ("width", "160"),
                    ("height", "50"),
                    ("rx", "4"),
                    ("fill", "#ffffff"),
                    ("stroke", "#cbd5e1"),
                    ("stroke-width", "2"),
                ],
            ),
        );
        let rows = export::title_rows(title, subtitle);
        for (text, y, size, weight, color) in
            [(title, rows.0, 18.0, "700", "#0f172a"), (subtitle, rows.1, 12.0, "500", "#64748b")]
        {
            let size = export::title_size(text, size);
            let el = svg(
                "text",
                &[
                    ("x", "0"),
                    ("y", &px(y + size * 0.36)),
                    ("font-size", &px(size)),
                    ("font-weight", weight),
                    ("fill", color),
                ],
            );
            el.set_text_content(Some(text));
            add(&layer, &el);
        }
    }

    fn draw_lines(&self) {
        let handles = id("handles");
        clear(&handles);
        for (i, (line, path)) in self.state.drawing.lines.iter().zip(&self.lines).enumerate() {
            let at: Vec<(String, String)> = line
                .iter()
                .map(|p| {
                    let (x, y) = grid::to_xy(p.u, p.v);
                    (px(x), px(y))
                })
                .collect();
            let d: String =
                at.iter().enumerate().map(|(j, (x, y))| format!("{}{x} {y}", if j == 0 { 'M' } else { 'L' })).collect();
            set(path, &[("d", &d), ("stroke", &self.state.border_color)]);

            for j in 1..line.len() {
                if line[j - 1] == line[j] {
                    continue;
                }
                let moves_u = line[j - 1].u == line[j].u;
                let cursor = if moves_u { "cursor:nwse-resize" } else { "cursor:nesw-resize" };
                add(
                    &handles,
                    &svg(
                        "line",
                        &[
                            ("x1", &at[j - 1].0),
                            ("y1", &at[j - 1].1),
                            ("x2", &at[j].0),
                            ("y2", &at[j].1),
                            ("style", cursor),
                            ("data-line", &i.to_string()),
                            ("data-seg", &(j - 1).to_string()),
                        ],
                    ),
                );
            }
            for (start, p) in [(true, at.first()), (false, at.last())] {
                if let Some((x, y)) = p {
                    add(
                        &handles,
                        &svg(
                            "circle",
                            &[
                                ("cx", x),
                                ("cy", y),
                                ("r", "10"),
                                ("data-line", &i.to_string()),
                                ("data-end", if start { "start" } else { "end" }),
                            ],
                        ),
                    );
                }
            }
        }
    }

    /// Everything the map works out for itself: the labels along the edges,
    /// and the choices that depend on what is painted.
    fn draw_automatic(&self) {
        let layer = id("auto");
        clear(&layer);
        for label in self.state.side_labels() {
            let transform = format!("translate({} {}) rotate({})", px(label.x), px(label.y), px(label.rotate));
            let text = svg(
                "text",
                &[("transform", &transform), ("y", &px(label.size * export::MIDDLE)), ("font-size", &px(label.size))],
            );
            text.set_text_content(Some(&label.text));
            add(&layer, &text);
        }
        input("auto-labels").set_checked(self.state.auto_labels);

        let option = |value: &str, text: &str| {
            let el = html("option", &[("value", value)]);
            el.set_text_content(Some(text));
            el
        };
        let svs = self.state.kind() == Battle::Svs;
        let name_of = |i: usize, color: &str| {
            let own = self.state.legend.get(color).map_or("", |t| t.trim());
            match Side::ALL.iter().find(|s| s.0 == self.state.side(color)) {
                _ if !own.is_empty() => own.to_string(),
                Some(side) if svs => format!("{} {}", side.2, i + 1),
                _ => format!("Colour {}", i + 1),
            }
        };
        let colors = self.state.side_colors();
        for pick in all("[data-fill]") {
            let side = pick.get_attribute("data-fill").and_then(|s| s.parse::<usize>().ok());
            let color = side.and_then(|s| colors.get(s).copied().flatten());
            clear(&pick);
            // Shown when a side is mixed or empty; choosing it does nothing.
            add(&pick, &option("", "Choose"));
            for (i, c) in self.state.palette.iter().enumerate() {
                add(&pick, &option(c, &name_of(i, c)));
            }
            add(&pick, &option("none", "Clear"));
            pick.unchecked_ref::<HtmlSelectElement>().set_value(color.map_or("", String::as_str));
        }
        let pick = id("place-on");
        let chosen = pick.unchecked_ref::<HtmlSelectElement>().value();
        clear(&pick);
        add(&pick, &option("", if svs { "All our cells" } else { "All painted cells" }));
        for (i, c) in self.state.palette.iter().enumerate() {
            let ours = !svs || self.state.side(c) == Side::Us;
            if ours && self.state.drawing.cells.values().any(|cell| cell == c) {
                add(&pick, &option(c, &name_of(i, c)));
            }
        }
        let select: &HtmlSelectElement = pick.unchecked_ref();
        select.set_value(&chosen);
        if select.selected_index() < 0 {
            select.set_value("");
        }
    }

    fn draw_labels(&self) {
        let layer = id("labels");
        clear(&layer);
        for label in &self.state.drawing.labels {
            let selected = self.selected == Some(label.id);
            let transform = format!("translate({} {}) rotate({})", px(label.x), px(label.y), px(label.rotate));
            let group = svg(
                "g",
                &[
                    ("transform", &transform),
                    ("data-label", &label.id.to_string()),
                    ("class", if selected { "selected" } else { "" }),
                ],
            );
            let text = svg("text", &[("y", &px(label.size * export::MIDDLE)), ("font-size", &px(label.size))]);
            text.set_text_content(Some(&label.text));
            add(&group, &text);
            add(&layer, &group);
            // Measured, so the grab area fits any script or emoji.
            let width = text.unchecked_ref::<SvgGraphicsElement>().get_b_box().map_or(0.0, |b| b.width() as f64);
            let (w, h) = (width.max(label.size) + 12.0, label.size * 1.25);
            add(
                &group,
                &svg(
                    "rect",
                    &[("x", &px(-w / 2.0)), ("y", &px(-h / 2.0)), ("width", &px(w)), ("height", &px(h)), ("rx", "4")],
                ),
            );
        }
    }

    fn draw_view(&self) {
        let View { scale, dx, dy } = self.view;
        set(
            &self.world,
            &[("transform", &format!("translate({} {}) scale({})", px(dx), px(dy), fixed(scale, 10_000)))],
        );
        id("zoom").set_text_content(Some(&format!("{}%", (scale * 100.0).round() as i32)));
    }

    fn draw_history(&self) {
        for (name, enabled) in [("undo", self.history.can_undo()), ("redo", self.history.can_redo())] {
            let _ = id(name).toggle_attribute_with_force("disabled", !enabled);
        }
    }

    fn draw_drawing(&self) {
        (1..=grid::CELL_COUNT).for_each(|n| self.draw_cell(n));
        self.draw_lines();
        self.draw_labels();
        self.fill_label_list();
        self.draw_cell_card();
        self.fill_results();
        self.draw_history();
    }

    fn draw_everything(&self) {
        self.draw_drawing();
        self.draw_titles();
        self.draw_battle();
        self.draw_automatic();
        self.draw_view();
        self.fill_palette();
        for (name, value) in [
            ("title", &self.state.title),
            ("subtitle", &self.state.subtitle),
            ("our-state", &self.state.our_state),
            ("enemy-state", &self.state.enemy_state),
            ("border-color", &self.state.border_color),
        ] {
            input(name).set_value(value);
        }
    }

    /// Swatches and the map key form.
    fn fill_palette(&self) {
        let (swatches, legend) = (id("swatches"), id("legend"));
        clear(&swatches);
        clear(&legend);
        for color in &self.state.palette {
            let name = self.state.legend.get(color).map_or("", String::as_str);
            let title = if name.is_empty() { color.clone() } else { format!("{name} ({color})") };
            let style = format!("background:{color}");
            let active = if *color == self.state.active { "true" } else { "false" };
            add(
                &swatches,
                &html(
                    "button",
                    &[
                        ("style", &style),
                        ("data-color", color),
                        ("aria-pressed", active),
                        ("title", &title),
                        ("aria-label", &title),
                    ],
                ),
            );

            let row = html("div", &[("class", "row")]);
            add(&row, &html("i", &[("style", &style)]));
            let field = html(
                "input",
                &[
                    ("type", "text"),
                    ("placeholder", "Alliance name"),
                    ("maxlength", "60"),
                    ("data-legend", color),
                    ("aria-label", &format!("Name for {color}")),
                ],
            );
            field.unchecked_ref::<HtmlInputElement>().set_value(name);
            add(&row, &field);
            if self.state.kind() == Battle::Svs {
                let pick = html("select", &[("data-side", color), ("aria-label", &format!("Side of {color}"))]);
                for (_, key, text) in Side::ALL {
                    let option = html("option", &[("value", key)]);
                    option.set_text_content(Some(text));
                    add(&pick, &option);
                }
                pick.unchecked_ref::<HtmlSelectElement>().set_value(self.state.side(color).key());
                add(&row, &pick);
            }
            let remove = html(
                "button",
                &[
                    ("class", "icon"),
                    ("data-remove", color),
                    ("title", "Remove colour"),
                    ("aria-label", &format!("Remove {color}")),
                ],
            );
            remove.set_text_content(Some("×"));
            let _ = remove.toggle_attribute_with_force("disabled", self.state.palette.len() < 2);
            add(&row, &remove);
            add(&legend, &row);
        }
    }

    fn mark_active_color(&self) {
        for swatch in all("#swatches button") {
            let active = swatch.get_attribute("data-color").as_deref() == Some(&self.state.active);
            set(&swatch, &[("aria-pressed", if active { "true" } else { "false" })]);
        }
    }

    fn fill_label_list(&self) {
        let list = id("label-list");
        clear(&list);
        for label in &self.state.drawing.labels {
            let key = label.id.to_string();
            let item = html("div", &[("class", "label-item"), ("data-item", &key)]);
            let row = html("div", &[("class", "row")]);
            let text = html(
                "input",
                &[("type", "text"), ("data-label-text", &key), ("maxlength", "80"), ("aria-label", "Label text")],
            );
            text.unchecked_ref::<HtmlInputElement>().set_value(&label.text);
            add(&row, &text);
            let remove = html(
                "button",
                &[
                    ("class", "icon"),
                    ("data-label-remove", &key),
                    ("aria-label", "Delete label"),
                    ("title", "Delete label"),
                ],
            );
            remove.set_text_content(Some("×"));
            add(&row, &remove);
            add(&item, &row);
            for (name, attr, value, min, max, unit) in [
                ("Size", "data-label-size", label.size, "12", "150", ""),
                ("Angle", "data-label-rotate", label.rotate, "-180", "180", "°"),
            ] {
                let line = html("label", &[("class", "slider")]);
                let caption = html("span", &[]);
                caption.set_text_content(Some(name));
                add(&line, &caption);
                let slider =
                    html("input", &[("type", "range"), ("min", min), ("max", max), ("step", "1"), (attr, &key)]);
                slider.unchecked_ref::<HtmlInputElement>().set_value(&px(value));
                add(&line, &slider);
                let out = html("output", &[]);
                out.set_text_content(Some(&format!("{}{unit}", value.round() as i32)));
                add(&line, &out);
                add(&item, &line);
            }
            add(&list, &item);
        }
        show(&id("align"), self.state.drawing.labels.len() == 4);
        self.mark_selected();
    }

    fn mark_selected(&self) {
        let key = self.selected.map(|id| id.to_string());
        for (selector, attr) in [("#labels g", "data-label"), (".label-item", "data-item")] {
            for el in all(selector) {
                let on = key.is_some() && el.get_attribute(attr) == key;
                let _ = el.class_list().toggle_with_force("selected", on);
            }
        }
    }

    // ---- Changes ----

    fn save(&mut self) {
        if !store(SAVE, &self.state.to_json()) && !self.storage_warned {
            self.storage_warned = true;
            self.toast("This browser is not letting the map save. Use Share to keep a copy.", None);
        }
        self.draw_automatic();
        queue_preview();
    }

    /// Change the drawing as one undoable step.
    fn edit(&mut self, change: impl FnOnce(&mut MapState)) {
        self.commit();
        let before = self.state.drawing.clone();
        change(&mut self.state);
        self.record(before);
        self.draw_drawing();
        self.save();
    }

    fn record(&mut self, before: Drawing) {
        if before != self.state.drawing {
            self.history.record(before);
        }
    }

    /// Start a change made of many small steps, such as a drag.
    fn begin(&mut self) {
        if self.before.is_none() {
            self.before = Some(self.state.drawing.clone());
        }
    }

    /// Finish it as a single undo step.
    fn commit(&mut self) {
        if let Some(before) = self.before.take() {
            self.record(before);
            self.draw_history();
            self.save();
        }
    }

    fn step_history(&mut self, undo: bool) {
        self.commit();
        self.gesture = Gesture::None;
        let current = self.state.drawing.clone();
        let next = if undo { self.history.undo(current) } else { self.history.redo(current) };
        if let Some(drawing) = next {
            self.state.drawing = drawing;
            if !self.state.drawing.labels.iter().any(|l| Some(l.id) == self.selected) {
                self.selected = None;
            }
            self.draw_drawing();
            self.save();
        }
    }

    /// While Players is open a click on a cell opens that cell, so switch to the
    /// Name tool, and give the earlier tool back when the panel goes.
    fn follow_panel(&mut self) {
        if panel_is("players") {
            if self.tool != Tool::Name {
                let before = self.tool;
                self.set_tool(Tool::Name);
                self.tool_before = Some(before);
            }
        } else if let Some(tool) = self.tool_before.take() {
            self.set_tool(tool);
        }
    }

    fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.tool_before = None;
        for (name, t) in TOOLS {
            if t == tool {
                let _ = doc().body().expect("body").set_attribute("data-tool", name);
            }
            for button in all(&format!("button[data-tool={name}]")) {
                set(&button, &[("aria-pressed", if t == tool { "true" } else { "false" })]);
            }
        }
        if tool != Tool::Edit {
            self.select(None);
        }
    }

    fn select(&mut self, label: Option<u64>) {
        self.selected = label;
        self.mark_selected();
    }

    fn use_color(&mut self, color: &str) {
        let known = self.state.palette.len();
        self.state.use_color(color);
        if self.state.palette.len() == known {
            self.mark_active_color();
        } else {
            self.fill_palette();
            id("swatches").set_scroll_left(100_000);
        }
        if self.tool != Tool::Paint {
            self.set_tool(Tool::Paint);
        }
        self.save();
    }

    fn remove_label(&mut self, label: u64) {
        self.selected = self.selected.filter(|s| *s != label);
        self.edit(|s| s.drawing.labels.retain(|l| l.id != label));
    }

    /// Open the SvS or the internal map, keeping the one on screen for later.
    fn open_map(&mut self, kind: Battle, date: Option<String>) {
        self.commit();
        if self.state.kind() == kind {
            if let Some(date) = date {
                self.state.date = date;
                self.draw_battle();
                self.save();
            }
            return;
        }
        let today = today();
        let next = || schedule::next_of(&today, kind).unwrap_or_default();
        let mut map = self.other.take().unwrap_or_else(|| MapState::new(&next()));
        // A map from last month is reused for the coming battle.
        map.date = date.unwrap_or_else(|| if map.date < today { next() } else { map.date.clone() });
        store(OTHER, &self.state.to_json());
        self.other = Some(self.state.clone());
        self.replace(map);
    }

    fn replace(&mut self, state: MapState) {
        id("result").set_attribute("hidden", "").ok();
        self.state = state;
        self.history = History::default();
        self.before = None;
        self.gesture = Gesture::None;
        self.selected = None;
        self.cell = None;
        input("find").set_value("");
        self.view = View::default();
        self.draw_everything();
        self.save();
    }

    // ---- Pointer ----

    /// Screen position in view-box units, before pan and zoom.
    fn to_view(&self, x: f64, y: f64) -> (f64, f64) {
        let Some(m) = self.svg.get_screen_ctm() else { return (0.0, 0.0) };
        ((x - m.e() as f64) / m.a() as f64, (y - m.f() as f64) / m.d() as f64)
    }

    fn to_world(&self, at: (f64, f64)) -> (f64, f64) {
        ((at.0 - self.view.dx) / self.view.scale, (at.1 - self.view.dy) / self.view.scale)
    }

    fn pinch(&self) -> Gesture {
        let (a, b) = (self.pointers[0].1, self.pointers[1].1);
        Gesture::Pinch { mid: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), spread: (a.0 - b.0).hypot(a.1 - b.1).max(1.0) }
    }

    fn paint_stroke(&mut self, from: (f64, f64), to: (f64, f64), erase: bool) {
        for n in grid::cells_between(from, to) {
            if self.state.paint(n, erase) {
                self.draw_cell(n);
            }
        }
    }

    fn pointer_down(&mut self, e: &PointerEvent) {
        let at = self.to_view(e.client_x() as f64, e.client_y() as f64);
        // A fresh first finger means any older pointer was lost.
        if e.is_primary() {
            self.pointers.clear();
            self.commit();
        }
        let _ = self.svg.set_pointer_capture(e.pointer_id());
        self.pointers.push((e.pointer_id(), at));

        if self.pointers.len() == 2 {
            // The first finger was the start of a pinch, not a stroke.
            if let Some(before) = self.before.take() {
                self.state.drawing = before;
                self.draw_drawing();
            }
            self.gesture = self.pinch();
            return;
        }
        if self.pointers.len() > 2 {
            return;
        }

        if e.button() != 0 {
            self.gesture = Gesture::Pan { last: at };
            return;
        }
        if matches!(self.tool, Tool::Pan | Tool::Name) {
            self.gesture = Gesture::Pick { start: at };
            return;
        }
        let world = self.to_world(at);
        self.gesture = match self.tool {
            Tool::Paint | Tool::Erase => {
                self.begin();
                let cell = grid::cell_at(world.0, world.1);
                let same = cell.and_then(|n| self.state.drawing.cells.get(&n)) == Some(&self.state.active);
                let erase = self.tool == Tool::Erase || same;
                self.paint_stroke(world, world, erase);
                Gesture::Paint { erase, last: world }
            }
            _ => self.grab(e, world),
        };
    }

    /// Pick up the label or line handle under the pointer.
    fn grab(&mut self, e: &PointerEvent, world: (f64, f64)) -> Gesture {
        let number = |el: &Element, name: &str| el.get_attribute(name).and_then(|v| v.parse::<u64>().ok());
        if let Some(label) = closest(e, "[data-label]").and_then(|el| number(&el, "data-label")) {
            self.select(Some(label));
            let Some(l) = self.state.drawing.labels.iter().find(|l| l.id == label) else { return Gesture::None };
            let grab = (l.x - world.0, l.y - world.1);
            self.begin();
            return Gesture::Label { id: label, grab };
        }
        self.select(None);
        let Some(handle) = closest(e, "[data-line]") else { return Gesture::Pan { last: self.pointers[0].1 } };
        let line = number(&handle, "data-line").unwrap_or(0) as usize;
        self.begin();
        match number(&handle, "data-seg") {
            Some(index) => {
                let index = index as usize;
                let points = &self.state.drawing.lines[line];
                Gesture::Segment { line, index, moves_u: points[index].u == points[index + 1].u }
            }
            None => Gesture::LineEnd { line, start: handle.get_attribute("data-end").as_deref() == Some("start") },
        }
    }

    fn pointer_move(&mut self, e: &PointerEvent) {
        let at = self.to_view(e.client_x() as f64, e.client_y() as f64);
        let Some(pointer) = self.pointers.iter_mut().find(|p| p.0 == e.pointer_id()) else { return };
        pointer.1 = at;
        let world = self.to_world(at);
        let (u, v) = grid::to_uv(world.0, world.1);

        match self.gesture {
            Gesture::None => {}
            Gesture::Paint { erase, last } => {
                self.paint_stroke(last, world, erase);
                self.gesture = Gesture::Paint { erase, last: world };
            }
            Gesture::Pick { start } => {
                if (at.0 - start.0).hypot(at.1 - start.1) > 8.0 {
                    self.gesture = Gesture::Pan { last: start };
                }
            }
            Gesture::Pan { last } => {
                self.view.pan(at.0 - last.0, at.1 - last.1);
                self.gesture = Gesture::Pan { last: at };
                self.draw_view();
            }
            Gesture::Pinch { mid, spread } => {
                let next = self.pinch();
                if let Gesture::Pinch { mid: m, spread: s } = next {
                    self.view.pan(m.0 - mid.0, m.1 - mid.1);
                    self.view.zoom_at(s / spread, m);
                }
                self.gesture = next;
                self.draw_view();
            }
            Gesture::Label { id, grab } => {
                if let Some(label) = self.state.drawing.labels.iter_mut().find(|l| l.id == id) {
                    // Keep labels inside the area that gets exported.
                    label.x = (world.0 + grab.0).round().clamp(-395.0, 395.0);
                    label.y = (world.1 + grab.1).round().clamp(-45.0, 705.0);
                    self.draw_labels();
                }
            }
            Gesture::LineEnd { line, start } => {
                borders::drag_end(&mut self.state.drawing.lines[line], start, borders::snap(u, v));
                self.draw_lines();
            }
            Gesture::Segment { line, index, moves_u } => {
                borders::drag_segment(&mut self.state.drawing.lines[line], index, moves_u, borders::snap(u, v));
                self.draw_lines();
            }
        }
    }

    fn pointer_up(&mut self, e: &PointerEvent) {
        self.pointers.retain(|p| p.0 != e.pointer_id());
        match self.pointers.len() {
            0 => {
                if let Gesture::LineEnd { line, .. } | Gesture::Segment { line, .. } = self.gesture {
                    borders::simplify(&mut self.state.drawing.lines[line]);
                    self.draw_lines();
                }
                if let Gesture::Pick { start } = self.gesture {
                    if e.type_() == "pointerup" {
                        self.tap(self.to_world(start));
                    }
                }
                self.gesture = Gesture::None;
                self.commit();
            }
            // One finger left after a pinch keeps panning.
            1 => self.gesture = Gesture::Pan { last: self.pointers[0].1 },
            _ => self.gesture = self.pinch(),
        }
    }

    /// A click on the map with the Name or Pan tool.
    fn tap(&mut self, world: (f64, f64)) {
        let cell = grid::cell_at(world.0, world.1);
        self.pick_cell(cell);
        let Some(n) = cell else { return };
        if self.tool == Tool::Name {
            if !panel_is("players") {
                open_panel(Some("players"));
            }
            if let Some((u, v)) = grid::position(n) {
                self.reveal(grid::to_xy(u as f64, v as f64), None);
            }
            let field = input("cell-name");
            let _ = field.focus();
            field.select();
        } else if !panel_is("players") {
            if let Some((x, y)) = grid::game_coords(n) {
                let name = self.state.drawing.names.get(&n).map_or(String::new(), |name| format!("{name}, "));
                self.toast(&format!("{name}cell {n}, X:{x} Y:{y}"), None);
            }
        }
    }

    fn zoom_center(&mut self, factor: f64) {
        self.view.zoom_at(factor, grid::CENTER);
        self.draw_view();
    }

    fn fit(&mut self) {
        self.view = View::default();
        self.draw_view();
    }

    // ---- Messages ----

    fn toast(&mut self, message: &str, action: Option<(&str, fn())>) {
        let toast = id("toast");
        let (text, button) = (toast.first_element_child().expect("span"), toast.last_element_child().expect("button"));
        text.set_text_content(Some(message));
        button.set_text_content(action.map(|a| a.0));
        show(&button, action.is_some());
        show(&toast, true);
        self.toast_action = action.map(|a| a.1);
        self.toast_token += 1;
        let token = self.toast_token;
        let delay = if action.is_some() { 12_000 } else { 4_000 };
        let hide = Closure::once_into_js(move || {
            with(|a| {
                if a.toast_token == token {
                    show(&id("toast"), false);
                }
            });
        });
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(hide.unchecked_ref(), delay);
    }
}

fn toast(message: &str) {
    with(|a| a.toast(message, None));
}

// ---- Panel ----

fn panel_is(name: &str) -> bool {
    doc().query_selector(&format!("[data-open={name}][aria-expanded=true]")).ok().flatten().is_some()
}

fn open_panel(name: Option<&str>) {
    let was_open = !id("panel").unchecked_ref::<HtmlElement>().hidden();
    show(&id("panel"), name.is_some());
    for section in all("[data-panel]") {
        show(&section, section.get_attribute("data-panel").as_deref() == name);
    }
    let mut opener = None;
    for tab in all("[data-open]") {
        let on = tab.get_attribute("data-open").as_deref() == name;
        if on {
            id("panel-title").set_text_content(tab.text_content().as_deref());
        }
        if tab.get_attribute("aria-expanded").as_deref() == Some("true") {
            opener = Some(tab.clone());
        }
        set(&tab, &[("aria-expanded", if on { "true" } else { "false" })]);
    }
    id("panel").set_scroll_top(0);
    // Keyboard focus follows the panel, and returns to its button on close.
    if name.is_some() {
        let _ = id("panel-title").unchecked_ref::<HtmlElement>().focus();
    } else if let Some(tab) = opener.filter(|_| was_open) {
        let _ = tab.unchecked_ref::<HtmlElement>().focus();
    }
}

// ---- Sharing ----

thread_local! {
    static PREVIEW: Cell<u32> = const { Cell::new(0) };
}

/// Redraw the picture in the Share panel once changes pause for a moment.
fn queue_preview() {
    if !panel_is("share") {
        return;
    }
    let turn = PREVIEW.get().wrapping_add(1);
    PREVIEW.set(turn);
    let run = Closure::once_into_js(move || {
        if PREVIEW.get() != turn {
            return;
        }
        spawn_local(async move {
            let Some(state) = shared_state() else { return };
            let Ok(blob) = export::png(&state, 1.0).await else { return };
            // Another change may have come in while this one was drawn.
            if PREVIEW.get() != turn {
                return;
            }
            let picture = id("preview");
            if let Some(old) = picture.get_attribute("src") {
                let _ = Url::revoke_object_url(&old);
            }
            if let Ok(url) = Url::create_object_url_with_blob(&blob) {
                set(&picture, &[("src", &url)]);
                show(&picture, true);
            }
        });
    });
    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(run.unchecked_ref(), 120);
}

fn other_kind(kind: Battle) -> Battle {
    match kind {
        Battle::Svs => Battle::Internal,
        Battle::Internal => Battle::Svs,
    }
}

/// The enemy's version is about the two states, so it needs their numbers.
fn states_are_ready() -> bool {
    let missing = with(|a| {
        let s = &a.state;
        match s.kind() {
            Battle::Svs if s.our_state.is_empty() => Some("our-state"),
            Battle::Svs if s.enemy_state.is_empty() => Some("enemy-state"),
            _ => None,
        }
    });
    let Some(field) = missing.flatten().filter(|_| !for_members()) else { return true };
    open_panel(Some("details"));
    let _ = input(field).focus();
    toast("Add both state numbers first. The public map shows them.");
    false
}

fn show_result(caption: &str, value: &str) {
    let result = id("result");
    result.first_element_child().expect("caption").set_text_content(Some(caption));
    result.last_element_child().expect("field").unchecked_into::<HtmlInputElement>().set_value(value);
    show(&result, true);
}

async fn copy_text(text: &str) -> bool {
    // Missing on pages that are not served over https.
    let clipboard = js_sys::Reflect::get(&window().navigator(), &"clipboard".into()).unwrap_or(JsValue::UNDEFINED);
    !clipboard.is_undefined() && JsFuture::from(window().navigator().clipboard().write_text(text)).await.is_ok()
}

/// Copy, and always leave the text on screen in case copying is blocked.
async fn copy(caption: &str, text: &str) {
    show_result(caption, text);
    let copied = copy_text(text).await;
    toast(if copied { "Copied to clipboard" } else { "Ready below. Select it and copy it by hand." });
}

fn for_members() -> bool {
    input("for-members").checked()
}

/// The map as it may leave this browser. Everything that is shared goes
/// through here, so names only get out when "Members only" is chosen.
fn shared_state() -> Option<MapState> {
    let members = for_members();
    with(|a| if members { a.state.clone() } else { a.state.public() })
}

fn audience_name() -> &'static str {
    if for_members() {
        "Members only"
    } else {
        "Public"
    }
}

fn map_link() -> Option<String> {
    let place = window().location();
    let base = format!("{}{}", place.origin().ok()?, place.pathname().ok()?);
    Some(format!("{base}#{}", shared_state()?.to_hash()))
}

async fn fetch_json(url: &str, init: &RequestInit) -> Option<serde_json::Value> {
    let response: Response = JsFuture::from(window().fetch_with_str_and_init(url, init)).await.ok()?.unchecked_into();
    let text = JsFuture::from(response.text().ok()?).await.ok()?.as_string()?;
    serde_json::from_str(&text).ok()
}

async fn shorten_with_key(api: &str, key: &str, body: serde_json::Value) -> Option<serde_json::Value> {
    let headers = Headers::new().ok()?;
    headers.set("Authorization", &format!("Bearer {key}")).ok()?;
    headers.set("Content-Type", "application/json").ok()?;
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_body(&body.to_string().into());
    fetch_json(api, &init).await
}

/// The user's own service first, then the free one.
async fn shorten(link: &str) -> Option<String> {
    let key = |name: &str| load(name).map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let text = |v: &serde_json::Value| v.as_str().map(String::from);
    if let Some(key) = key("tinyUrlKey") {
        let body = serde_json::json!({"url": link, "domain": "tinyurl.com"});
        let reply = shorten_with_key("https://api.tinyurl.com/create", &key, body).await;
        if let Some(url) = reply.and_then(|r| text(&r["data"]["tiny_url"])) {
            return Some(url);
        }
    }
    if let Some(key) = key("bitlyKey") {
        let body = serde_json::json!({"long_url": link, "domain": "bit.ly"});
        let reply = shorten_with_key("https://api-ssl.bitly.com/v4/shorten", &key, body).await;
        if let Some(url) = reply.and_then(|r| text(&r["link"])) {
            return Some(url);
        }
    }
    let encoded = String::from(js_sys::encode_uri_component(link));
    let api = format!("https://is.gd/create.php?format=json&url={encoded}");
    text(&fetch_json(&api, &RequestInit::new()).await?["shorturl"])
}

async fn short_link() {
    let who = audience_name();
    let Some(link) = map_link() else { return };
    match shorten(&link).await {
        Some(short) => copy(&format!("Short link ({who})"), &short).await,
        None => {
            show_result(&format!("Full map link ({who})"), &link);
            toast("No short link this time. The full link is below; a TinyURL or Bitly key in Settings may help.");
        }
    }
}

/// Ask before exporting a map whose key would be incomplete.
fn key_is_ready() -> bool {
    let missing = shared_state().map_or(0, |s| s.unlabeled_in_use().len());
    if missing == 0 {
        return true;
    }
    let question =
        format!("{missing} colour(s) on the map have no name, so the key will leave them out. Continue anyway?");
    if window().confirm_with_message(&question).unwrap_or(true) {
        return true;
    }
    open_panel(Some("details"));
    false
}

async fn download() -> Result<(), JsValue> {
    let members = for_members();
    let Some(state) = shared_state() else { return Ok(()) };
    let url = Url::create_object_url_with_blob(&export::png(&state, export::PIXELS).await?)?;
    let audience = if members { "members" } else { "public" };
    let file = format!("sunfire-{}-{audience}.png", state.kind().short().to_lowercase());
    let link: HtmlAnchorElement = html("a", &[("href", &url), ("download", &file)]).unchecked_into();
    link.click();
    // Give the browser time to start the download before releasing the data.
    let release = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url);
    });
    window().set_timeout_with_callback_and_timeout_and_arguments_0(release.unchecked_ref(), 60_000)?;
    toast(if members { "Members only image downloaded" } else { "Public image downloaded" });
    Ok(())
}

async fn upload(key: String) -> Result<(), JsValue> {
    let who = audience_name();
    let Some(state) = shared_state() else { return Ok(()) };
    let form = FormData::new()?;
    form.append_with_blob_and_filename("image", &export::png(&state, export::PIXELS).await?, "sunfire-map.png")?;
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_body(&form);
    let api = format!("https://api.imgbb.com/1/upload?key={}", String::from(js_sys::encode_uri_component(&key)));
    let reply = fetch_json(&api, &init).await.ok_or("Could not reach ImgBB")?;
    match reply["data"]["url"].as_str() {
        Some(url) => copy(&format!("Image link ({who})"), url).await,
        None => toast(&format!(
            "ImgBB refused the upload: {}",
            reply["error"]["message"].as_str().unwrap_or("unknown error")
        )),
    }
    Ok(())
}

/// Run a share action with its button disabled so it cannot start twice.
fn run(button: Element, task: impl std::future::Future<Output = Result<(), JsValue>> + 'static) {
    let _ = button.set_attribute("disabled", "");
    spawn_local(async move {
        if let Err(error) = task.await {
            web_sys::console::error_1(&error);
            toast(&error.as_string().unwrap_or_else(|| "That did not work. Please try again.".into()));
        }
        let _ = button.remove_attribute("disabled");
    });
}

// ---- Events ----

fn on_click(e: Event) {
    let Some(button) = closest(&e, "button") else { return };
    let attr = |name: &str| button.get_attribute(name);

    if let Some(name) = attr("data-tool") {
        if let Some((_, tool)) = TOOLS.iter().find(|t| t.0 == name) {
            with(|a| a.set_tool(*tool));
        }
    } else if let Some(name) = attr("data-open") {
        let open = attr("aria-expanded").as_deref() == Some("true");
        open_panel((!open).then_some(name.as_str()));
        with(|a| a.follow_panel());
        queue_preview();
    } else if let Some(name) = attr("data-map") {
        let kind = if name == Battle::Svs.short() { Battle::Svs } else { Battle::Internal };
        with(|a| a.open_map(kind, None));
    } else if let Some(color) = attr("data-color") {
        with(|a| a.use_color(&color));
    } else if let Some(cell) = attr("data-cell").and_then(|v| v.parse().ok()) {
        with(|a| a.go_to(cell));
    } else if let Some(color) = attr("data-remove") {
        with(|a| {
            a.state.remove_color(&color);
            a.fill_palette();
            a.save();
        });
    } else if let Some(label) = attr("data-label-remove").and_then(|v| v.parse().ok()) {
        with(|a| a.remove_label(label));
    } else if button.parent_element().is_some_and(|p| p.id() == "toast") {
        show(&id("toast"), false);
        if let Some(action) = with(|a| a.toast_action.take()).flatten() {
            action();
        }
    } else {
        on_button(button);
    }
}

fn on_button(button: Element) {
    let sharing = matches!(button.id().as_str(), "download" | "copy-link" | "short-link" | "upload");
    if sharing && !states_are_ready() {
        return;
    }
    match button.id().as_str() {
        "undo" => act(|a| a.step_history(true)),
        "redo" => act(|a| a.step_history(false)),
        "zoom-in" => act(|a| a.zoom_center(1.25)),
        "zoom-out" => act(|a| a.zoom_center(0.8)),
        "fit" => act(App::fit),
        "close" => {
            open_panel(None);
            with(|a| a.follow_panel());
        }
        "add-label" => act(|a| {
            let mut new = 0;
            a.edit(|s| new = s.add_label(js_sys::Date::now() as u64));
            a.set_tool(Tool::Edit);
            a.select(Some(new));
            if let Some((x, y)) = a.state.drawing.labels.last().map(|l| (l.x, l.y)) {
                a.reveal((x, y), None);
            }
        }),
        "copy-coords" => {
            let coords = with(|a| a.cell.and_then(grid::game_coords)).flatten();
            if let Some((x, y)) = coords {
                run(button, async move {
                    let text = format!("X:{x} Y:{y}");
                    let copied = copy_text(&text).await;
                    toast(&if copied { format!("Copied {text}") } else { text });
                    Ok(())
                });
            }
        }
        "apply-names" => act(|a| {
            let field: HtmlTextAreaElement = id("names-text").unchecked_into();
            let color = id("place-on").unchecked_into::<HtmlSelectElement>().value();
            let color = (!color.is_empty()).then_some(color);
            let mut result = (0, 0, Vec::new());
            a.edit(|s| result = s.add_names(&field.value(), color.as_deref()));
            // Lines that could not be used stay in the box to be fixed.
            let (used, placed, left) = result;
            field.set_value(&left.join("\n"));
            let mut message = format!("{} name(s) added.", used + placed);
            if left.iter().any(|l| !l.starts_with(|c: char| c.is_ascii_digit())) {
                message += " No free cells for the rest: paint more cells for your side.";
            } else if !left.is_empty() {
                message += " Some lines need a cell number from 1 to 160 and a name.";
            }
            a.toast(&message, (used + placed > 0).then_some(("Undo", undo as fn())));
        }),
        "clear-names" => act(|a| {
            a.edit(|s| s.drawing.names.clear());
            a.toast("All names removed", Some(("Undo", undo)));
        }),
        "copy-design" => {
            let busy = with(|a| !a.state.drawing.cells.is_empty()).unwrap_or(false);
            let question = "Replace the colours, labels and borders on this map? Player names stay.";
            if busy && !window().confirm_with_message(question).unwrap_or(true) {
                return;
            }
            with(|a| {
                let Some(from) = a.other.clone() else { return };
                a.selected = None;
                a.edit(|s| s.copy_design(&from));
                a.fill_palette();
                input("border-color").set_value(&a.state.border_color);
                a.toast("Design copied. Player names were not.", None);
            });
        }
        "align" => act(|a| a.edit(MapState::align_labels)),
        "reset-lines" => act(|a| {
            a.edit(|s| s.drawing.lines = borders::default_lines());
            a.toast("Border lines reset", Some(("Undo", undo)));
        }),
        "reset-map" => act(|a| {
            a.selected = None;
            a.edit(|s| s.drawing = Drawing::default());
            a.toast("Map cleared", Some(("Undo", undo)));
        }),
        "download" => {
            if key_is_ready() {
                run(button, download());
            }
        }
        "copy-link" => {
            if let Some(link) = map_link() {
                let caption = format!("Map link ({})", audience_name());
                run(button, async move {
                    copy(&caption, &link).await;
                    Ok(())
                });
            }
        }
        "short-link" => run(button, async {
            short_link().await;
            Ok(())
        }),
        "upload" => match load("imgbbKey").map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
            None => {
                open_panel(Some("settings"));
                toast("Add your ImgBB API key first");
            }
            Some(key) => {
                if key_is_ready() {
                    run(button, upload(key));
                }
            }
        },
        _ => {}
    }
}

fn undo() {
    with(|a| a.step_history(true));
}

fn on_input(e: Event) {
    let Some(field) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
    let value = field.value();
    let attr = |name: &str| field.get_attribute(name);

    if let Some(key) = attr("data-key") {
        store(&key, value.trim());
        return;
    }
    with(|a| {
        if let Some(color) = attr("data-legend") {
            if value.trim().is_empty() {
                a.state.legend.remove(&color);
            } else {
                a.state.legend.insert(color, value);
            }
            a.save();
            return;
        }
        type Apply = fn(&mut Label, &str);
        let edits: [(&str, Apply); 3] = [
            ("data-label-text", |l, v| l.text = v.into()),
            ("data-label-size", |l, v| l.size = number(v).unwrap_or(l.size)),
            ("data-label-rotate", |l, v| l.rotate = number(v).unwrap_or(l.rotate)),
        ];
        for (name, apply) in edits {
            let Some(label) = attr(name).and_then(|v| v.parse::<u64>().ok()) else { continue };
            a.begin();
            if let Some(l) = a.state.drawing.labels.iter_mut().find(|l| l.id == label) {
                apply(l, &value);
            }
            if let Some(out) = field.next_element_sibling().filter(|o| o.tag_name() == "OUTPUT") {
                out.set_text_content(Some(&format!("{value}{}", if name.ends_with("rotate") { "°" } else { "" })));
            }
            a.draw_labels();
            a.save();
            return;
        }
        match field.id().as_str() {
            "title" => a.state.title = value,
            "subtitle" => a.state.subtitle = value,
            "auto-labels" => a.state.auto_labels = field.checked(),
            "our-state" | "enemy-state" => {
                let number = state_number(&value);
                if number != value {
                    field.set_value(&number);
                }
                if field.id() == "our-state" {
                    a.state.our_state = number;
                } else {
                    a.state.enemy_state = number;
                }
            }
            "find" => {
                a.fill_results();
                return;
            }
            "cell-name" => {
                if let Some(n) = a.cell {
                    a.begin();
                    a.state.set_name(n, &value);
                    a.draw_cell(n);
                    a.fill_results();
                }
            }
            "for-public" | "for-members" => {
                a.draw_audience();
                id("result").set_attribute("hidden", "").ok();
                queue_preview();
                return;
            }
            "border-color" => {
                a.state.border_color = value;
                a.draw_lines();
            }
            _ => return,
        }
        a.draw_titles();
        a.save();
    });
}

/// Fires when a field is finished with, so typing or sliding is one undo step.
fn on_change(e: Event) {
    if let Some(select) = e.target().and_then(|t| t.dyn_into::<HtmlSelectElement>().ok()) {
        let value = select.value();
        with(|a| {
            if let Some(color) = select.get_attribute("data-side") {
                if let Some(side) = Side::from_key(&value) {
                    a.state.set_side(&color, side);
                    a.save();
                }
            } else if let Some(side) = select.get_attribute("data-fill").and_then(|s| s.parse().ok()) {
                if !value.is_empty() {
                    a.edit(|s| s.fill_side(side, (value != "none").then_some(value.as_str())));
                }
            } else if select.id() == "place-on" {
                // Read when the list is added.
            } else if let Some(kind) = schedule::battle_on(&value) {
                a.open_map(kind, Some(value));
            }
        });
        return;
    }
    let Some(field) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
    if field.id() == "add-color" {
        with(|a| a.use_color(&field.value()));
    } else if field.has_attribute("data-legend") {
        with(|a| {
            for swatch in all("#swatches button") {
                let color = swatch.get_attribute("data-color").unwrap_or_default();
                let title = a.state.legend.get(&color).map_or(color.clone(), |n| format!("{n} ({color})"));
                set(&swatch, &[("title", &title), ("aria-label", &title)]);
            }
        });
    } else {
        with(App::commit);
    }
}

fn on_key(e: KeyboardEvent) {
    let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
    let typing = target.as_ref().is_some_and(|t| {
        matches!(t.tag_name().as_str(), "TEXTAREA" | "SELECT")
            || t.tag_name() == "INPUT" && !matches!(t.get_attribute("type").as_deref(), Some("range" | "color"))
    });
    let key = e.key();
    if key == "Escape" {
        open_panel(None);
        with(|a| a.follow_panel());
        return;
    }
    if typing || e.alt_key() || e.is_composing() {
        return;
    }
    let key = key.to_lowercase();
    if e.ctrl_key() || e.meta_key() {
        match (key.as_str(), e.shift_key()) {
            ("z", false) => act(|a| a.step_history(true)),
            ("z", true) | ("y", _) => act(|a| a.step_history(false)),
            _ => return,
        }
        e.prevent_default();
        return;
    }
    with(|a| match key.as_str() {
        "b" => a.set_tool(Tool::Paint),
        "e" => a.set_tool(Tool::Erase),
        "n" => a.set_tool(Tool::Name),
        "v" => a.set_tool(Tool::Edit),
        "h" => a.set_tool(Tool::Pan),
        "+" | "=" => a.zoom_center(1.25),
        "-" => a.zoom_center(0.8),
        "0" => a.fit(),
        "delete" | "backspace" => {
            if let Some(label) = a.selected {
                a.remove_label(label);
            }
        }
        _ => {}
    });
}

fn listen() {
    let document = doc();
    on(&document, "click", on_click);
    on(&document, "input", on_input);
    on(&document, "change", on_change);
    on(&document, "keydown", on_key);

    let map = id("map");
    on(&map, "pointerdown", |e: PointerEvent| {
        // Leave text fields, so shortcuts work and edits are committed.
        if let Some(active) = doc().active_element() {
            let _ = active.unchecked_ref::<HtmlElement>().blur();
        }
        with(|a| a.pointer_down(&e));
    });
    on(&map, "pointermove", |e: PointerEvent| act(|a| a.pointer_move(&e)));
    on(&map, "pointerup", |e: PointerEvent| act(|a| a.pointer_up(&e)));
    on(&map, "pointercancel", |e: PointerEvent| act(|a| a.pointer_up(&e)));
    on(&map, "wheel", |e: WheelEvent| {
        e.prevent_default();
        with(|a| {
            // Mice report lines or big steps, trackpads small ones.
            let pixels = e.delta_y() * if e.delta_mode() == 1 { 33.0 } else { 1.0 };
            let at = a.to_view(e.client_x() as f64, e.client_y() as f64);
            a.view.zoom_at((-pixels.clamp(-120.0, 120.0) * 0.002).exp(), at);
            a.draw_view();
        });
    });
    on(&map, "contextmenu", |e: MouseEvent| {
        e.prevent_default();
        with(|a| {
            let now = e.time_stamp();
            if now - a.last_right_click < 400.0 {
                a.fit();
            }
            a.last_right_click = now;
        });
    });
    on(&map, "dblclick", |_: MouseEvent| {
        with(|a| {
            if a.tool == Tool::Pan {
                a.fit();
            }
        });
    });
    on(&window(), "hashchange", |_: Event| open_shared());
}

/// Take a map out of the address bar. The link is then removed from the
/// address, otherwise reloading would throw away edits made since.
fn take_shared() -> Option<Result<MapState, ()>> {
    let hash = window().location().hash().ok()?;
    let hash = hash.strip_prefix('#').filter(|h| !h.is_empty())?;
    let shared = MapState::from_hash(hash, &today()).ok_or(());
    let clean = format!("{}{}", window().location().pathname().ok()?, window().location().search().ok()?);
    if let Ok(history) = window().history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&clean));
    }
    Some(shared)
}

fn open_shared() {
    match take_shared() {
        None => {}
        Some(Err(())) => toast("That map link is incomplete or damaged. Your own map is unchanged."),
        Some(Ok(shared)) => {
            with(|a| {
                // Only the map for the same kind of battle is replaced.
                a.open_map(shared.kind(), None);
                let mine = a.state.clone();
                if mine == shared {
                    return;
                }
                let worth_keeping = mine != MapState::new(&mine.date);
                // Someone opening a member map is looking for their place, so
                // start with the search, and with a tool that cannot repaint it.
                let has_names = !shared.drawing.names.is_empty();
                a.replace(shared);
                a.set_tool(Tool::Pan);
                if has_names {
                    open_panel(Some("players"));
                    let _ = input("find").focus();
                }
                if worth_keeping && store(BACKUP, &mine.to_json()) {
                    a.toast("Opened the shared map", Some(("Back to my map", restore)));
                } else {
                    a.toast("Opened the shared map", None);
                }
            });
        }
    }
}

fn restore() {
    if let Some(mine) = load(BACKUP).and_then(|t| MapState::from_json(&t, &today())) {
        with(|a| {
            a.open_map(mine.kind(), None);
            a.replace(mine);
        });
    }
}

pub fn start() {
    let mut state =
        load(SAVE).and_then(|t| MapState::from_json(&t, &today())).unwrap_or_else(|| MapState::new(&today()));
    // Once a battle is over, the same map is for the next one of its kind.
    if state.date < today() {
        state.date = schedule::next_of(&today(), state.kind()).unwrap_or(state.date);
    }
    for field in all("[data-key]") {
        let key = field.get_attribute("data-key").unwrap_or_default();
        field.unchecked_into::<HtmlInputElement>().set_value(&load(&key).unwrap_or_default());
    }
    let other = load(OTHER).and_then(|t| MapState::from_json(&t, &today())).filter(|o| o.kind() != state.kind());
    let app = App::new(state, other);
    app.draw_everything();
    APP.with(|slot| *slot.borrow_mut() = Some(app));
    show(&id("loading"), false);
    listen();
    open_shared();
}
